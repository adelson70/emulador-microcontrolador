//! Cartão SD (SDHC) no modo SPI, com uma imagem na memória.
//!
//! Comandos: CMD0 (reset), CMD8 (tensão), CMD55+ACMD41 (inicialização), CMD58 (OCR), CMD9 (CSD),
//! CMD16 (tamanho do bloco), CMD17 (ler 1 bloco), CMD18/CMD12 (ler vários), CMD24 (escrever
//! 1 bloco). Endereçamento por bloco de 512 bytes (SDHC). CRC dos comandos não é verificado; o
//! CRC16 dos dados é calculado. A resposta sai um byte depois do comando (latência do SPI).
//! Modo SPI 0 ou 3, MSB primeiro. Não modela velocidade, setores defeituosos nem SD de 1 bit.

use crate::spi::{DispositivoSpi, LinhaSpi, PortaSpi};
use crate::tipos::*;
use std::collections::VecDeque;

pub const INFO: InfoTipo = InfoTipo {
    id: "sdcard",
    nome: "Cartão microSD (SPI)",
    pinos: &["CS", "SCK", "DI", "DO", "VCC", "GND"],
    propriedades: &[InfoPropriedade { nome: "blocos", padrao: 2048.0, min: 64.0, max: 4_194_304.0, unidade: "blocos de 512 B", descricao: "Tamanho do cartão em branco (2048 = 1 MiB). Para uma imagem real use `SdCard::com_imagem`." }],
    criar: || Box::new(SdCard::novo(2048)),
};

const PINO_CS: usize = 0;
const PINO_SCK: usize = 1;
const PINO_DI: usize = 2;
const PINO_DO: usize = 3;
pub const BLOCO: usize = 512;

fn crc16(dados: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in dados {
        crc ^= (b as u16) << 8;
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

#[derive(PartialEq, Clone, Copy)]
enum Modo {
    /// Esperando o byte de comando (0x40 | n).
    Comando,
    /// Recebendo o resto do comando.
    Argumentos,
    /// CMD24: esperando o token 0xFE.
    EsperaToken,
    /// CMD24: recebendo 512 + 2 bytes.
    RecebeBloco,
}

pub struct Cartao {
    imagem: Vec<u8>,
    modo: Modo,
    cmd: [u8; 6],
    n: usize,
    app_cmd: bool,
    inicializado: bool,
    primeiro_acmd41: bool,
    fila: VecDeque<u8>,
    leitura_continua: Option<u32>,
    escrita_bloco: u32,
    dados_escrita: Vec<u8>,
    pub leituras: u32,
    pub escritas: u32,
}

impl Cartao {
    fn novo(imagem: Vec<u8>) -> Self {
        Cartao {
            imagem,
            modo: Modo::Comando,
            cmd: [0; 6],
            n: 0,
            app_cmd: false,
            inicializado: false,
            primeiro_acmd41: true,
            fila: VecDeque::new(),
            leitura_continua: None,
            escrita_bloco: 0,
            dados_escrita: vec![],
            leituras: 0,
            escritas: 0,
        }
    }

    fn blocos(&self) -> u32 {
        (self.imagem.len() / BLOCO) as u32
    }

    fn r1(&mut self, v: u8) {
        self.fila.extend([0xFF, v]); // 1 byte de espera (Ncr) e a resposta
    }

    fn enfileirar_bloco(&mut self, bloco: u32) {
        let ini = bloco as usize * BLOCO;
        let dados = self.imagem[ini..ini + BLOCO].to_vec();
        self.fila.push_back(0xFE);
        self.fila.extend(dados.iter().copied());
        let crc = crc16(&dados);
        self.fila.extend([(crc >> 8) as u8, crc as u8]);
        self.leituras += 1;
    }

    fn csd(&self) -> [u8; 16] {
        let c_size = (self.blocos() / 1024).max(1) - 1;
        let mut c = [0u8; 16];
        c[0] = 0x40;
        c[1] = 0x0E;
        c[3] = 0x32;
        c[4] = 0x5B;
        c[5] = 0x59;
        c[6] = 0x00;
        c[7] = ((c_size >> 16) & 0x3F) as u8;
        c[8] = (c_size >> 8) as u8;
        c[9] = c_size as u8;
        c[10] = 0x7F;
        c[11] = 0x80;
        c[12] = 0x0A;
        c[13] = 0x40;
        c[15] = 0x01;
        c
    }

    fn executar(&mut self) {
        let n = self.cmd[0] & 0x3F;
        let arg = u32::from_be_bytes([self.cmd[1], self.cmd[2], self.cmd[3], self.cmd[4]]);
        let app = std::mem::take(&mut self.app_cmd);
        let ocioso = if self.inicializado { 0x00 } else { 0x01 };
        if n != 12 {
            self.leitura_continua = None;
        }
        match (app, n) {
            (_, 0) => {
                self.inicializado = false;
                self.primeiro_acmd41 = true;
                self.r1(0x01);
            }
            (_, 8) => {
                self.r1(0x01);
                self.fila
                    .extend([0x00, 0x00, ((arg >> 8) & 0x0F) as u8, (arg & 0xFF) as u8]);
            }
            (_, 55) => {
                self.app_cmd = true;
                self.r1(ocioso);
            }
            (true, 41) => {
                if self.primeiro_acmd41 {
                    self.primeiro_acmd41 = false;
                    self.r1(0x01);
                } else {
                    self.inicializado = true;
                    self.r1(0x00);
                }
            }
            (_, 58) => {
                self.r1(ocioso);
                // OCR: pronto + CCS (SDHC), 3,2–3,4 V
                self.fila.extend([0xC0, 0xFF, 0x80, 0x00]);
            }
            (_, 9) => {
                self.r1(ocioso);
                let csd = self.csd();
                self.fila.push_back(0xFE);
                self.fila.extend(csd);
                let crc = crc16(&csd);
                self.fila.extend([(crc >> 8) as u8, crc as u8]);
            }
            (_, 16) => self.r1(if arg == BLOCO as u32 { 0x00 } else { 0x40 }),
            (_, 17) => {
                if arg < self.blocos() {
                    self.r1(0x00);
                    self.enfileirar_bloco(arg);
                } else {
                    self.r1(0x40); // erro de parâmetro
                }
            }
            (_, 18) => {
                if arg < self.blocos() {
                    self.r1(0x00);
                    self.enfileirar_bloco(arg);
                    self.leitura_continua = Some(arg + 1);
                } else {
                    self.r1(0x40);
                }
            }
            (_, 12) => {
                self.fila.clear();
                self.leitura_continua = None;
                self.fila.extend([0xFF, 0x00, 0x00, 0xFF]); // R1 + um byte de "ocupado" liberado
            }
            (_, 24) => {
                if arg < self.blocos() {
                    self.r1(0x00);
                    self.escrita_bloco = arg;
                    self.modo = Modo::EsperaToken;
                    return;
                }
                self.r1(0x40);
            }
            _ => self.r1(0x04), // comando ilegal
        }
        self.modo = Modo::Comando;
    }
}

impl DispositivoSpi for Cartao {
    fn selecionar(&mut self) {}

    fn desselecionar(&mut self) {
        // CS alto corta o que estava sendo enviado e qualquer comando pela metade
        if self.modo != Modo::EsperaToken {
            self.modo = Modo::Comando;
        }
        self.fila.clear();
        self.leitura_continua = None;
        self.n = 0;
    }

    fn trocar(&mut self, mosi: u8) -> u8 {
        match self.modo {
            Modo::Comando => {
                if mosi & 0xC0 == 0x40 {
                    self.cmd[0] = mosi;
                    self.n = 1;
                    self.modo = Modo::Argumentos;
                }
            }
            Modo::Argumentos => {
                self.cmd[self.n] = mosi;
                self.n += 1;
                if self.n == 6 {
                    self.executar();
                }
            }
            Modo::EsperaToken => {
                if mosi == 0xFE {
                    self.dados_escrita.clear();
                    self.modo = Modo::RecebeBloco;
                }
            }
            Modo::RecebeBloco => {
                self.dados_escrita.push(mosi);
                if self.dados_escrita.len() == BLOCO + 2 {
                    let ini = self.escrita_bloco as usize * BLOCO;
                    // modo SPI: o cartão real ignora o CRC dos dados até CMD59; aceitamos sempre
                    self.imagem[ini..ini + BLOCO].copy_from_slice(&self.dados_escrita[..BLOCO]);
                    self.escritas += 1;
                    self.fila.extend([0x05, 0x00, 0x00, 0xFF]); // aceito, ocupado, livre
                    self.modo = Modo::Comando;
                }
            }
        }
        if self.fila.is_empty() {
            if let Some(b) = self.leitura_continua {
                if b < self.blocos() {
                    self.enfileirar_bloco(b);
                    self.leitura_continua = Some(b + 1);
                } else {
                    self.leitura_continua = None;
                }
            }
        }
        self.fila.pop_front().unwrap_or(0xFF)
    }
}

pub struct SdCard {
    porta: PortaSpi,
    cartao: Cartao,
}

impl SdCard {
    /// Cartão em branco com `blocos` blocos de 512 bytes.
    pub fn novo(blocos: usize) -> Self {
        Self::com_imagem(vec![0; blocos.max(64) * BLOCO])
    }

    /// Cartão com o conteúdo de `imagem` (o tamanho é arredondado para blocos de 512 bytes).
    pub fn com_imagem(mut imagem: Vec<u8>) -> Self {
        let resto = imagem.len() % BLOCO;
        if resto != 0 || imagem.is_empty() {
            imagem.resize(imagem.len() + BLOCO - resto, 0);
        }
        SdCard {
            porta: PortaSpi::nova(PINO_DO),
            cartao: Cartao::novo(imagem),
        }
    }

    pub fn imagem(&self) -> &[u8] {
        &self.cartao.imagem
    }
    pub fn blocos(&self) -> u32 {
        self.cartao.blocos()
    }
    pub fn inicializado(&self) -> bool {
        self.cartao.inicializado
    }
    pub fn leituras(&self) -> u32 {
        self.cartao.leituras
    }
    pub fn escritas(&self) -> u32 {
        self.cartao.escritas
    }
}

impl Peca for SdCard {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "blocos").then_some(self.cartao.blocos() as f64)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let n = validar(&INFO, nome, valor)? as usize;
        self.cartao.imagem.resize(n * BLOCO, 0);
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        let linha = match pino {
            PINO_CS => LinhaSpi::Cs,
            PINO_SCK => LinhaSpi::Sck,
            PINO_DI => LinhaSpi::Mosi,
            _ => return,
        };
        self.porta
            .ao_mudar(t, linha, nivel, &mut self.cartao, saidas);
    }
}
