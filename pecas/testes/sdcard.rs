use crate::comum::MestreSpi;
use pecas::{Banco, SdCard};

const BLOCO: usize = 512;

/// Imagem de 128 blocos: o byte `i` do bloco `n` vale `(n * 7 + i) mod 256`.
fn imagem() -> Vec<u8> {
    (0..128usize)
        .flat_map(|n| (0..BLOCO).map(move |i| (n * 7 + i) as u8))
        .collect()
}

struct Cartao {
    b: Banco,
    spi: MestreSpi,
    sd: usize,
}

impl Cartao {
    fn novo() -> Self {
        let mut b = Banco::novo();
        let sd = b.adicionar_peca(Box::new(SdCard::com_imagem(imagem())));
        let (cs, sck, di, d_o) = (
            b.criar_rede(true),
            b.criar_rede(false),
            b.criar_rede(false),
            b.criar_rede(false),
        );
        for (r, p) in [(cs, "CS"), (sck, "SCK"), (di, "DI"), (d_o, "DO")] {
            b.ligar(r, sd, p);
        }
        let spi = MestreSpi::novo(&mut b, cs, sck, di, d_o);
        Cartao { b, spi, sd }
    }

    fn byte(&mut self, v: u8) -> u8 {
        self.spi.trocar(&mut self.b, v)
    }

    /// Envia um comando e espera o R1 (até 8 bytes de espera, como na especificação).
    fn comando(&mut self, n: u8, arg: u32) -> u8 {
        let a = arg.to_be_bytes();
        for v in [0x40 | n, a[0], a[1], a[2], a[3], 0x95] {
            self.byte(v);
        }
        for _ in 0..8 {
            let r = self.byte(0xFF);
            if r & 0x80 == 0 {
                return r;
            }
        }
        panic!("o cartão não respondeu ao CMD{n}");
    }

    /// Sequência de inicialização de um cartão SDHC no modo SPI.
    fn iniciar(&mut self) {
        // 74+ pulsos de relógio com CS alto
        for _ in 0..10 {
            self.byte(0xFF);
        }
        self.spi.selecionar(&mut self.b);
        assert_eq!(self.comando(0, 0), 0x01, "CMD0: ocioso");
        assert_eq!(self.comando(8, 0x1AA), 0x01, "CMD8");
        let eco: Vec<u8> = (0..4).map(|_| self.byte(0xFF)).collect();
        assert_eq!(
            eco,
            vec![0x00, 0x00, 0x01, 0xAA],
            "eco da tensão e do padrão"
        );
        let mut tentativas = 0;
        loop {
            self.comando(55, 0);
            if self.comando(41, 0x4000_0000) == 0x00 {
                break;
            }
            tentativas += 1;
            assert!(tentativas < 10, "ACMD41 não saiu do ocioso");
        }
        assert_eq!(self.comando(58, 0), 0x00);
        let ocr: Vec<u8> = (0..4).map(|_| self.byte(0xFF)).collect();
        assert_eq!(ocr[0] & 0xC0, 0xC0, "pronto + SDHC (CCS)");
    }

    /// Lê o token + 512 bytes + CRC depois de um comando de leitura.
    fn bloco(&mut self) -> Vec<u8> {
        let mut token = 0xFF;
        for _ in 0..100 {
            token = self.byte(0xFF);
            if token != 0xFF {
                break;
            }
        }
        assert_eq!(token, 0xFE, "token de dados");
        let dados: Vec<u8> = (0..BLOCO).map(|_| self.byte(0xFF)).collect();
        let crc = u16::from_be_bytes([self.byte(0xFF), self.byte(0xFF)]);
        assert_eq!(crc, crc16_xmodem(&dados), "CRC16 do bloco");
        dados
    }

    fn sd(&self) -> &SdCard {
        self.b.peca_como::<SdCard>(self.sd).unwrap()
    }
}

fn crc16_xmodem(d: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in d {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn esperado(n: usize) -> Vec<u8> {
    imagem()[n * BLOCO..(n + 1) * BLOCO].to_vec()
}

#[test]
fn inicializa_e_le_um_bloco_da_imagem() {
    let mut c = Cartao::novo();
    c.iniciar();
    assert!(c.sd().inicializado());
    assert_eq!(c.comando(16, 512), 0x00);
    assert_eq!(c.comando(17, 5), 0x00);
    assert_eq!(c.bloco(), esperado(5));
    assert_eq!(c.sd().leituras(), 1);
}

#[test]
fn le_varios_blocos_em_sequencia_e_para_com_cmd12() {
    let mut c = Cartao::novo();
    c.iniciar();
    assert_eq!(c.comando(18, 10), 0x00);
    for n in 10..13 {
        assert_eq!(c.bloco(), esperado(n), "bloco {n}");
    }
    c.comando(12, 0);
    assert!(c.sd().leituras() >= 3);
}

#[test]
fn escreve_um_bloco_e_le_de_volta() {
    let mut c = Cartao::novo();
    c.iniciar();
    let novo: Vec<u8> = (0..BLOCO).map(|i| (255 - i % 256) as u8).collect();
    assert_eq!(c.comando(24, 20), 0x00);
    c.byte(0xFF);
    c.byte(0xFE); // token de início
    for &v in &novo {
        c.byte(v);
    }
    c.byte(0xFF);
    c.byte(0xFF); // CRC (ignorado no modo SPI)
    let mut resposta = 0xFF;
    for _ in 0..8 {
        resposta = c.byte(0xFF);
        if resposta != 0xFF {
            break;
        }
    }
    assert_eq!(resposta & 0x1F, 0x05, "dado aceito");
    assert_eq!(c.sd().escritas(), 1);
    assert_eq!(&c.sd().imagem()[20 * BLOCO..21 * BLOCO], &novo[..]);
    c.spi.liberar(&mut c.b);
    c.spi.selecionar(&mut c.b);
    assert_eq!(c.comando(17, 20), 0x00);
    assert_eq!(c.bloco(), novo);
    assert_eq!(c.comando(17, 21), 0x00);
    assert_eq!(c.bloco(), esperado(21), "o bloco vizinho não mudou");
}

#[test]
fn bloco_fora_da_imagem_e_erro_de_parametro() {
    let mut c = Cartao::novo();
    c.iniciar();
    assert_eq!(c.comando(17, 128), 0x40);
    assert_eq!(c.comando(17, 127), 0x00);
    assert_eq!(c.bloco(), esperado(127));
}

#[test]
fn comando_desconhecido_e_ilegal_e_cs_alto_aborta_a_leitura() {
    let mut c = Cartao::novo();
    c.iniciar();
    assert_eq!(c.comando(50, 0), 0x04);
    assert_eq!(c.comando(17, 1), 0x00);
    c.byte(0xFF);
    c.spi.liberar(&mut c.b); // CS sobe no meio da leitura
    c.spi.selecionar(&mut c.b);
    assert_eq!(c.byte(0xFF), 0xFF, "nada sobrou na fila");
    assert_eq!(c.comando(17, 2), 0x00);
    assert_eq!(c.bloco(), esperado(2));
}

#[test]
fn csd_informa_o_tamanho() {
    let mut c = Cartao::novo();
    c.iniciar();
    assert_eq!(c.comando(9, 0), 0x00);
    let mut token = 0xFF;
    for _ in 0..20 {
        token = c.byte(0xFF);
        if token != 0xFF {
            break;
        }
    }
    assert_eq!(token, 0xFE);
    let csd: Vec<u8> = (0..16).map(|_| c.byte(0xFF)).collect();
    assert_eq!(csd[0] >> 6, 1, "CSD versão 2 (SDHC)");
}
