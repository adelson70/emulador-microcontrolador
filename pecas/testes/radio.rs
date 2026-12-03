//! Rádios no mesmo ar: nRF24L01+ com auto-ack e LoRa (SX1276), com o "MCU" falando SPI como as
//! bibliotecas RF24 (TMRh20) e LoRa (sandeepmistry) falam. O ar decide alcance, colisão e perda.

use ::radio::ConfigAr;
use pecas::radio::{BancadaRadio, Nrf24, Sx1276};
use pecas::{Nivel, Ns, MS, US};

/// SPI modo 0 por bit-banging a 500 kHz, direto nos pinos do chip `i`.
fn spi(b: &mut BancadaRadio, i: usize, cs: &str, bytes: &[u8]) -> Vec<u8> {
    b.dirigir(i, cs, Nivel::Baixo);
    b.avancar(US);
    let mut r = vec![];
    for &v in bytes {
        let mut x = 0u8;
        for bit in (0..8).rev() {
            b.dirigir(i, "MOSI", Nivel::from(v & (1 << bit) != 0));
            b.avancar(US);
            b.dirigir(i, "SCK", Nivel::Alto);
            x = (x << 1) | u8::from(b.nivel(i, "MISO").alto());
            b.avancar(US);
            b.dirigir(i, "SCK", Nivel::Baixo);
        }
        r.push(x);
    }
    b.avancar(US);
    b.dirigir(i, cs, Nivel::Alto);
    b.avancar(US);
    r
}

// ---------------------------------------------------------------------------------------------
// nRF24L01+

const CONFIG: u8 = 0x00;
const EN_AA: u8 = 0x01;
const EN_RXADDR: u8 = 0x02;
const SETUP_RETR: u8 = 0x04;
const RF_CH: u8 = 0x05;
const RF_SETUP: u8 = 0x06;
const STATUS: u8 = 0x07;
const OBSERVE_TX: u8 = 0x08;
const RX_ADDR_P0: u8 = 0x0A;
const RX_ADDR_P1: u8 = 0x0B;
const TX_ADDR: u8 = 0x10;
const RX_PW_P1: u8 = 0x12;
const FIFO_STATUS: u8 = 0x17;
const DYNPD: u8 = 0x1C;
const FEATURE: u8 = 0x1D;

const ENDERECO: &[u8; 5] = b"1Node";

struct N24<'a> {
    b: &'a mut BancadaRadio,
    i: usize,
}

impl N24<'_> {
    fn cmd(&mut self, bytes: &[u8]) -> Vec<u8> {
        spi(self.b, self.i, "CSN", bytes)
    }
    fn escrever(&mut self, r: u8, v: &[u8]) {
        let mut p = vec![0x20 | r];
        p.extend_from_slice(v);
        self.cmd(&p);
    }
    fn ler(&mut self, r: u8) -> u8 {
        self.cmd(&[r, 0xFF])[1]
    }
    fn status(&mut self) -> u8 {
        self.cmd(&[0xFF])[0]
    }
    fn ce(&mut self, alto: bool) {
        self.b.dirigir(self.i, "CE", Nivel::from(alto));
    }
    /// Como `RF24::begin` + `setChannel(76)` + `setDataRate(1MBPS)` + `setRetries(5, 15)`.
    fn iniciar(&mut self, carga: u8, dinamica: bool) {
        self.ce(false);
        self.escrever(SETUP_RETR, &[0x5F]);
        self.escrever(RF_SETUP, &[0x06]); // 1 Mbps, 0 dBm
        self.escrever(RF_CH, &[76]);
        if dinamica {
            self.escrever(FEATURE, &[0x06]); // EN_DPL + EN_ACK_PAY
            self.escrever(DYNPD, &[0x3F]);
        }
        self.escrever(0x11, &[carga]);
        self.escrever(RX_PW_P1, &[carga]);
        self.cmd(&[0xE1]);
        self.cmd(&[0xE2]);
        self.escrever(STATUS, &[0x70]);
        self.escrever(CONFIG, &[0x0E]); // CRC de 2 bytes, PWR_UP, PTX
    }
    /// `openWritingPipe` (TX_ADDR e RX_ADDR_P0 iguais, para receber o ACK).
    fn abrir_escrita(&mut self, end: &[u8]) {
        self.escrever(RX_ADDR_P0, end);
        self.escrever(TX_ADDR, end);
    }
    /// `openReadingPipe(1, end)` + `startListening`.
    fn escutar(&mut self, end: &[u8]) {
        self.escrever(RX_ADDR_P1, end);
        self.escrever(EN_RXADDR, &[0x03]);
        self.escrever(CONFIG, &[0x0F]);
        self.escrever(STATUS, &[0x70]);
        self.ce(true);
    }
    /// `write`: carga no FIFO e pulso de CE de 15 µs.
    fn enviar(&mut self, carga: &[u8]) {
        let mut p = vec![0xA0];
        p.extend_from_slice(carga);
        self.cmd(&p);
        self.ce(true);
        self.b.avancar(15 * US);
        self.ce(false);
    }
    fn ler_carga(&mut self, n: usize) -> Vec<u8> {
        let mut p = vec![0x61];
        p.extend(std::iter::repeat_n(0xFF, n));
        self.cmd(&p)[1..].to_vec()
    }
    fn irq(&self) -> Nivel {
        self.b.nivel(self.i, "IRQ")
    }
}

fn n24(b: &mut BancadaRadio, i: usize) -> N24<'_> {
    N24 { b, i }
}

/// Dois nRF24 a `distancia` unidades do Mapa (10 unidades = 1 m), ligados e configurados.
fn par_nrf24(distancia: f64, config: ConfigAr, carga: u8, dinamica: bool) -> BancadaRadio {
    let mut b = BancadaRadio::nova(config);
    b.adicionar("tx", 0.0, 0.0, Box::new(Nrf24::novo()));
    b.adicionar("rx", distancia, 0.0, Box::new(Nrf24::novo()));
    for i in 0..2 {
        b.dirigir(i, "CSN", Nivel::Alto);
        n24(&mut b, i).iniciar(carga, dinamica);
    }
    n24(&mut b, 0).abrir_escrita(ENDERECO);
    n24(&mut b, 1).escutar(ENDERECO);
    b.avancar(5 * MS); // Tpd2stby + acomodação do PLL
    b
}

#[test]
fn dois_nrf24_trocam_pacote_com_ack() {
    let mut b = par_nrf24(100.0, ConfigAr::default(), 8, false); // 10 m
    assert!(b.peca::<Nrf24>(1).unwrap().escutando());
    let t0 = b.agora();
    n24(&mut b, 0).enviar(b"temp=25C");
    b.avancar(2 * MS);

    // transmissor: TX_DS, IRQ em baixo, FIFO de TX vazia, sem retransmissão
    let mut a = n24(&mut b, 0);
    assert_eq!(a.irq(), Nivel::Baixo);
    assert_eq!(a.status() & 0x70, 0x20, "só TX_DS");
    assert_eq!(a.ler(OBSERVE_TX), 0x00);
    assert_eq!(a.ler(FIFO_STATUS) & 0x10, 0x10, "TX vazia");
    a.escrever(STATUS, &[0x20]);
    assert_eq!(a.irq(), Nivel::Alto, "escrever 1 em TX_DS limpa a IRQ");

    // receptor: RX_DR no pipe 1, a carga certa
    let mut r = n24(&mut b, 1);
    assert_eq!(r.irq(), Nivel::Baixo);
    let st = r.status();
    assert_eq!(st & 0x40, 0x40);
    assert_eq!((st >> 1) & 7, 1, "pipe 1");
    assert_eq!(r.ler_carga(8), b"temp=25C");
    assert_eq!(r.ler(FIFO_STATUS) & 0x01, 0x01, "RX vazia depois de ler");
    assert_eq!(b.peca::<Nrf24>(0).unwrap().contadores(), (1, 0));
    assert_eq!(b.peca::<Nrf24>(1).unwrap().contadores(), (0, 1));

    // no ar: o dado e o ACK, e ninguém perdeu nada
    let est = b.ar.estatistica();
    assert_eq!((est.transmissoes, est.entregas), (2, 2));
    // CE (15 µs de pulso começa depois do SPI) + 130 µs + 329 µs... cabe em 2 ms
    assert!(b.agora() - t0 < 3 * MS);
}

#[test]
fn ack_com_carga_e_carga_dinamica() {
    let mut b = par_nrf24(100.0, ConfigAr::default(), 0, true);
    // o receptor deixa a resposta pronta no pipe 1 (W_ACK_PAYLOAD)
    n24(&mut b, 1).cmd(&[0xA9, b'p', b'o', b'n', b'g']);
    n24(&mut b, 0).enviar(b"ping");
    b.avancar(2 * MS);

    let mut a = n24(&mut b, 0);
    assert_eq!(a.status() & 0x70, 0x60, "TX_DS + RX_DR (carga no ACK)");
    assert_eq!(a.cmd(&[0x60, 0xFF])[1], 4, "R_RX_PL_WID");
    assert_eq!(a.ler_carga(4), b"pong");
    let mut r = n24(&mut b, 1);
    assert_eq!(
        r.status() & 0x60,
        0x60,
        "RX_DR + TX_DS (a carga do ACK saiu)"
    );
    assert_eq!(r.cmd(&[0x60, 0xFF])[1], 4);
    assert_eq!(r.ler_carga(4), b"ping");
}

#[test]
fn nrf24_fora_de_alcance_esgota_as_retransmissoes() {
    // 500 m: muito além dos ~30 m do nRF24 a 0 dBm dentro de casa
    let mut b = par_nrf24(5_000.0, ConfigAr::default(), 4, false);
    n24(&mut b, 0).escrever(SETUP_RETR, &[0x13]); // 500 µs, 3 retransmissões
    n24(&mut b, 0).enviar(b"oi?!");
    b.avancar(5 * MS);
    let mut a = n24(&mut b, 0);
    assert_eq!(a.irq(), Nivel::Baixo);
    assert_eq!(a.status() & 0x70, 0x10, "MAX_RT");
    assert_eq!(a.ler(OBSERVE_TX), 0x13, "PLOS_CNT = 1, ARC_CNT = 3");
    assert_eq!(a.ler(FIFO_STATUS) & 0x10, 0, "a carga continua na FIFO");
    assert_eq!(
        b.peca::<Nrf24>(0).unwrap().contadores().0,
        4,
        "1 + 3 tentativas"
    );
    assert_eq!(b.peca::<Nrf24>(1).unwrap().contadores().1, 0);
    let est = b.ar.estatistica();
    assert_eq!(est.fora_de_alcance, 4);

    // aproxima no Mapa, limpa MAX_RT e pulsa CE de novo: agora vai
    let rx = b.id_radio(1);
    b.ar.mover(rx, 100.0, 0.0);
    n24(&mut b, 0).escrever(STATUS, &[0x10]);
    n24(&mut b, 0).ce(true);
    b.avancar(15 * US);
    n24(&mut b, 0).ce(false);
    b.avancar(2 * MS);
    assert_eq!(n24(&mut b, 0).status() & 0x70, 0x20);
    assert_eq!(n24(&mut b, 1).ler_carga(4), b"oi?!");
}

#[test]
fn nrf24_com_perda_retransmite_sem_duplicar() {
    let config = ConfigAr {
        perda: 0.3,
        semente: 42,
        ..ConfigAr::default()
    };
    let mut b = par_nrf24(100.0, config, 4, false);
    let mut recebidos = vec![];
    for k in 0..20u32 {
        n24(&mut b, 0).enviar(&k.to_le_bytes());
        b.avancar(30 * MS); // 15 tentativas × 1,5 ms cabem
        let mut a = n24(&mut b, 0);
        assert_eq!(a.status() & 0x70, 0x20, "pacote {k}: TX_DS");
        a.escrever(STATUS, &[0x70]);
        let mut r = n24(&mut b, 1);
        while r.ler(FIFO_STATUS) & 1 == 0 {
            recebidos.push(u32::from_le_bytes(r.ler_carga(4).try_into().unwrap()));
        }
        r.escrever(STATUS, &[0x70]);
    }
    assert_eq!(
        recebidos,
        (0..20).collect::<Vec<_>>(),
        "cada um uma vez, em ordem"
    );
    let (enviados, _) = b.peca::<Nrf24>(0).unwrap().contadores();
    assert!(enviados > 20, "houve retransmissões: {enviados}");
    assert!(b.ar.estatistica().perdas > 0);
}

#[test]
fn nrf24_em_canais_diferentes_nao_se_ouvem() {
    let mut b = par_nrf24(100.0, ConfigAr::default(), 4, false);
    n24(&mut b, 1).escrever(RF_CH, &[90]);
    n24(&mut b, 0).escrever(SETUP_RETR, &[0x10]); // sem retransmissão
    n24(&mut b, 0).enviar(b"nada");
    b.avancar(3 * MS);
    assert_eq!(n24(&mut b, 0).status() & 0x70, 0x10);
    assert_eq!(n24(&mut b, 1).status() & 0x40, 0);
}

#[test]
fn nrf24_sem_auto_ack() {
    let mut b = par_nrf24(100.0, ConfigAr::default(), 4, false);
    n24(&mut b, 0).escrever(EN_AA, &[0]);
    n24(&mut b, 1).escrever(EN_AA, &[0]);
    n24(&mut b, 0).enviar(b"solo");
    b.avancar(2 * MS);
    assert_eq!(
        n24(&mut b, 0).status() & 0x70,
        0x20,
        "TX_DS logo no fim do quadro"
    );
    assert_eq!(n24(&mut b, 1).ler_carga(4), b"solo");
    assert_eq!(b.ar.estatistica().transmissoes, 1, "nenhum ACK no ar");
}

// ---------------------------------------------------------------------------------------------
// SX1276 (LoRa)

const OP_MODE: u8 = 0x01;
const FIFO_ADDR_PTR: u8 = 0x0D;
const FIFO_TX_BASE: u8 = 0x0E;
const FIFO_RX_BASE: u8 = 0x0F;
const FIFO_RX_CURRENT: u8 = 0x10;
const IRQ_FLAGS: u8 = 0x12;
const RX_NB_BYTES: u8 = 0x13;
const PKT_SNR: u8 = 0x19;
const PKT_RSSI: u8 = 0x1A;
const MODEM_CONFIG2: u8 = 0x1E;
const PAYLOAD_LENGTH: u8 = 0x22;
const DIO_MAPPING1: u8 = 0x40;

struct Lora<'a> {
    b: &'a mut BancadaRadio,
    i: usize,
}

impl Lora<'_> {
    fn escrever(&mut self, r: u8, v: u8) {
        spi(self.b, self.i, "NSS", &[0x80 | r, v]);
    }
    fn ler(&mut self, r: u8) -> u8 {
        spi(self.b, self.i, "NSS", &[r & 0x7F, 0])[1]
    }
    /// Como `LoRa.begin(915E6)` + `setTxPower(17)`.
    fn iniciar(&mut self, frequencia: u64) {
        self.b.dirigir(self.i, "RESET", Nivel::Baixo);
        self.b.avancar(100 * US);
        self.b.dirigir(self.i, "RESET", Nivel::Alto);
        self.b.avancar(10 * MS);
        assert_eq!(self.ler(0x42), 0x12, "RegVersion");
        self.escrever(OP_MODE, 0x80); // sleep + LoRa
        let frf = (frequencia << 19) / 32_000_000;
        self.escrever(0x06, (frf >> 16) as u8);
        self.escrever(0x07, (frf >> 8) as u8);
        self.escrever(0x08, frf as u8);
        self.escrever(FIFO_TX_BASE, 0);
        self.escrever(FIFO_RX_BASE, 0);
        let lna = self.ler(0x0C);
        self.escrever(0x0C, lna | 0x03);
        self.escrever(0x26, 0x04);
        self.escrever(0x09, 0x80 | (17 - 2)); // PA_BOOST, 17 dBm
        self.escrever(OP_MODE, 0x81); // standby
    }
    fn sf(&mut self, sf: u8) {
        let v = self.ler(MODEM_CONFIG2);
        self.escrever(MODEM_CONFIG2, (v & 0x0F) | (sf << 4));
    }
    /// `beginPacket` + `print` + `endPacket(true)`; devolve a hora em que entrou em TX.
    fn enviar(&mut self, dados: &[u8]) -> Ns {
        self.escrever(OP_MODE, 0x81);
        self.escrever(FIFO_ADDR_PTR, 0);
        self.escrever(PAYLOAD_LENGTH, 0);
        for &d in dados {
            self.escrever(0x00, d);
        }
        self.escrever(PAYLOAD_LENGTH, dados.len() as u8);
        self.escrever(DIO_MAPPING1, 0x40); // DIO0 = TxDone
        self.escrever(OP_MODE, 0x83);
        // o TX começa na subida do 8º bit do byte de dado; depois dela o `spi` anda 3 µs
        self.b.agora() - 3 * US
    }
    /// `receive()`: RX contínuo com DIO0 = RxDone.
    fn receber(&mut self) {
        self.escrever(DIO_MAPPING1, 0x00);
        self.escrever(OP_MODE, 0x85);
    }
    /// `parsePacket` + `read` byte a byte + `packetRssi`.
    fn ler_pacote(&mut self) -> Option<(Vec<u8>, i32, f64)> {
        let f = self.ler(IRQ_FLAGS);
        self.escrever(IRQ_FLAGS, f);
        if f & 0x40 == 0 || f & 0x20 != 0 {
            return None;
        }
        let n = self.ler(RX_NB_BYTES);
        let ini = self.ler(FIFO_RX_CURRENT);
        self.escrever(FIFO_ADDR_PTR, ini);
        let dados = (0..n).map(|_| self.ler(0x00)).collect();
        let rssi = self.ler(PKT_RSSI) as i32 - 157;
        let snr = self.ler(PKT_SNR) as i8 as f64 * 0.25;
        Some((dados, rssi, snr))
    }
    fn dio0(&self) -> Nivel {
        self.b.nivel(self.i, "DIO0")
    }
}

fn lora(b: &mut BancadaRadio, i: usize) -> Lora<'_> {
    Lora { b, i }
}

fn bancada_lora(xs: &[f64], config: ConfigAr) -> BancadaRadio {
    let mut b = BancadaRadio::nova(config);
    for (k, x) in xs.iter().enumerate() {
        let i = b.adicionar(&format!("lora{k}"), *x, 0.0, Box::new(Sx1276::novo()));
        b.dirigir(i, "NSS", Nivel::Alto);
        lora(&mut b, i).iniciar(915_000_000);
    }
    b
}

#[test]
fn dois_lora_trocam_pacote() {
    // 1 km: 10.000 unidades do Mapa
    let mut b = bancada_lora(&[0.0, 10_000.0], ConfigAr::default());
    assert_eq!(b.peca::<Sx1276>(0).unwrap().frequencia_hz(), 915_000_000);
    assert_eq!(b.peca::<Sx1276>(0).unwrap().potencia_dbm(), 17.0);
    lora(&mut b, 1).receber();
    let t_tx = lora(&mut b, 0).enviar(b"ola, LoRa!");
    assert_eq!(lora(&mut b, 0).dio0(), Nivel::Baixo);

    // SF7/125 kHz/4/5, preâmbulo 8, cabeçalho explícito, CRC desligado (padrão da biblioteca),
    // 10 bytes: 12,25 + 23 símbolos de 1,024 ms = 36,096 ms
    b.rodar_ate(t_tx + 36_096 * US - US);
    assert_eq!(lora(&mut b, 0).dio0(), Nivel::Baixo, "ainda no ar");
    b.rodar_ate(t_tx + 36_096 * US);
    assert_eq!(lora(&mut b, 0).dio0(), Nivel::Alto, "TxDone no DIO0");
    assert_eq!(lora(&mut b, 1).dio0(), Nivel::Alto, "RxDone no DIO0");
    assert_eq!(lora(&mut b, 0).ler(OP_MODE), 0x81, "volta para standby");
    assert_eq!(lora(&mut b, 0).ler(IRQ_FLAGS), 0x08, "TxDone");

    let (dados, rssi, snr) = lora(&mut b, 1).ler_pacote().expect("pacote");
    assert_eq!(dados, b"ola, LoRa!");
    // 17 dBm − (31,7 + 30·log10(1000) = 121,7 dB) ≈ −104,7 dBm
    assert_eq!(rssi, -105);
    assert!(snr > 0.0 && snr < 20.0, "{snr}");
    assert_eq!(
        lora(&mut b, 1).dio0(),
        Nivel::Baixo,
        "limpar a IRQ baixa o DIO0"
    );
    assert_eq!(
        lora(&mut b, 1).ler(OP_MODE),
        0x85,
        "RX contínuo segue escutando"
    );

    // e de volta: o receptor responde
    lora(&mut b, 0).receber();
    lora(&mut b, 1).enviar(b"recebido");
    b.avancar(100 * MS);
    let (dados, _, _) = lora(&mut b, 0).ler_pacote().expect("resposta");
    assert_eq!(dados, b"recebido");
}

#[test]
fn lora_alcance_e_sf() {
    // 10 km: fora do alcance a 17 dBm (n = 3); 1 km com SF diferente: não entende
    let mut b = bancada_lora(&[0.0, 100_000.0, 10_000.0], ConfigAr::default());
    lora(&mut b, 1).receber();
    lora(&mut b, 2).sf(9);
    lora(&mut b, 2).receber();
    lora(&mut b, 0).enviar(b"longe");
    b.avancar(200 * MS);
    assert!(lora(&mut b, 1).ler_pacote().is_none());
    assert!(lora(&mut b, 2).ler_pacote().is_none());
    assert_eq!(b.ar.estatistica().fora_de_alcance, 1);

    // o mesmo SF9 dos dois lados: chega
    lora(&mut b, 0).sf(9);
    lora(&mut b, 0).enviar(b"sf9");
    b.avancar(300 * MS);
    assert_eq!(lora(&mut b, 2).ler_pacote().unwrap().0, b"sf9");
}

#[test]
fn lora_colisao_entre_dois_emissores() {
    let mut b = bancada_lora(&[0.0, 1_000.0, 2_000.0], ConfigAr::default());
    lora(&mut b, 1).receber();
    lora(&mut b, 0).enviar(b"primeiro");
    lora(&mut b, 2).enviar(b"segundo"); // começa ~0,5 ms depois: sobrepõe
    b.avancar(100 * MS);
    assert!(lora(&mut b, 1).ler_pacote().is_none());
    assert_eq!(b.ar.estatistica().colisoes, 2);
    // os dois emissores terminaram normalmente (não sabem da colisão)
    assert_eq!(lora(&mut b, 0).ler(IRQ_FLAGS) & 0x08, 0x08);
    assert_eq!(lora(&mut b, 2).ler(IRQ_FLAGS) & 0x08, 0x08);
}

#[test]
fn lora_perda_configuravel() {
    let config = ConfigAr {
        perda: 1.0,
        ..ConfigAr::default()
    };
    let mut b = bancada_lora(&[0.0, 1_000.0], config);
    lora(&mut b, 1).receber();
    lora(&mut b, 0).enviar(b"x");
    b.avancar(100 * MS);
    assert!(lora(&mut b, 1).ler_pacote().is_none());
    assert_eq!(b.ar.estatistica().perdas, 1);

    // sem perda, o mesmo enlace funciona
    let c = ConfigAr {
        perda: 0.0,
        ..b.ar.config().clone()
    };
    b.ar.configurar(c);
    lora(&mut b, 0).enviar(b"y");
    b.avancar(100 * MS);
    assert_eq!(lora(&mut b, 1).ler_pacote().unwrap().0, b"y");
}

#[test]
fn lora_rx_single_expira() {
    let mut b = bancada_lora(&[0.0], ConfigAr::default());
    let mut l = lora(&mut b, 0);
    l.escrever(OP_MODE, 0x86); // RXSINGLE; timeout = 0x64 = 100 símbolos de 1,024 ms
    l.b.avancar(100 * MS);
    assert_eq!(l.ler(IRQ_FLAGS) & 0x80, 0, "ainda não");
    l.b.avancar(3 * MS);
    assert_eq!(l.ler(IRQ_FLAGS) & 0x80, 0x80, "RxTimeout");
    assert_eq!(l.ler(OP_MODE), 0x81);
}
