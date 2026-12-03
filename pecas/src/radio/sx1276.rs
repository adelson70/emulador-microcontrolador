//! SX1276 / RFM95W (Semtech) no modo LoRa, pelo datasheet rev. 7: SPI (bit 7 = escrita,
//! endereço com autoincremento; o FIFO usa `RegFifoAddrPtr`), FIFO de 256 bytes com bases de
//! TX e RX, modos SLEEP/STDBY/TX/RXCONTINUOUS/RXSINGLE/CAD, sinalizadores de IRQ com máscara,
//! DIO0 (RxDone/TxDone/CadDone), RSSI e SNR do pacote, tempo no ar pela fórmula do datasheet.
//!
//! Não modela: o modo FSK/OOK (com LongRangeMode = 0 nada vai ao ar), salto de frequência,
//! DIO1–DIO5, CAD de verdade (o CadDone sai sem CadDetected), erro de CRC (o ar não corrompe
//! bits: o quadro chega inteiro ou não chega).

use super::{Agenda, DispositivoSpiRadio, EscravoSpi, LinhaSpi, PecaRadio};
use crate::tipos::*;
use ::radio::propagacao::ruido_dbm;
use ::radio::tempo::{simbolo_lora, tempo_no_ar_lora, PacoteLora};
use ::radio::{Canal, Entrega, EventoAr};

pub const INFO: InfoTipo = InfoTipo {
    id: "sx1276",
    nome: "Rádio LoRa SX1276 / RFM95W (SPI)",
    pinos: &["VCC", "GND", "NSS", "SCK", "MOSI", "MISO", "RESET", "DIO0"],
    propriedades: &[],
    criar: || Box::new(Sx1276::novo()),
};

const PINO_NSS: usize = 2;
const PINO_SCK: usize = 3;
const PINO_MOSI: usize = 4;
const PINO_MISO: usize = 5;
const PINO_RESET: usize = 6;
const PINO_DIO0: usize = 7;

const FIFO: usize = 0x00;
const OP_MODE: usize = 0x01;
const FRF_MSB: usize = 0x06;
const PA_CONFIG: usize = 0x09;
const FIFO_ADDR_PTR: usize = 0x0D;
const FIFO_TX_BASE: usize = 0x0E;
const FIFO_RX_BASE: usize = 0x0F;
const FIFO_RX_CURRENT: usize = 0x10;
const IRQ_MASK: usize = 0x11;
const IRQ_FLAGS: usize = 0x12;
const RX_NB_BYTES: usize = 0x13;
const PKT_SNR: usize = 0x19;
const PKT_RSSI: usize = 0x1A;
const RSSI_VALUE: usize = 0x1B;
const MODEM_CONFIG1: usize = 0x1D;
const MODEM_CONFIG2: usize = 0x1E;
const SYMB_TIMEOUT_LSB: usize = 0x1F;
const PREAMBLE_MSB: usize = 0x20;
const PAYLOAD_LENGTH: usize = 0x22;
const MODEM_CONFIG3: usize = 0x26;
const SYNC_WORD: usize = 0x39;
const DIO_MAPPING1: usize = 0x40;
const VERSION: usize = 0x42;
const PA_DAC: usize = 0x4D;

const RX_TIMEOUT: u8 = 0x80;
const RX_DONE: u8 = 0x40;
const VALID_HEADER: u8 = 0x10;
const TX_DONE: u8 = 0x08;
const CAD_DONE: u8 = 0x04;

const SLEEP: u8 = 0;
const STDBY: u8 = 1;
const TX: u8 = 3;
const RXCONT: u8 = 5;
const RXSINGLE: u8 = 6;
const CAD: u8 = 7;

const LARGURAS: [u32; 10] = [
    7_800, 10_400, 15_600, 20_800, 31_250, 41_700, 62_500, 125_000, 250_000, 500_000,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tarefa {
    FimTx,
    FimRxSingle,
    FimCad,
}

struct Nucleo {
    regs: [u8; 0x80],
    fifo: [u8; 256],
    /// Próxima posição de escrita da recepção no FIFO.
    rx_ptr: u8,
    /// Comando SPI em curso: endereço atual e se é escrita.
    end: Option<(usize, bool)>,
    /// O último byte preparado para sair veio do FIFO: o ponteiro só anda quando ele sai de
    /// fato (no byte seguinte), senão uma leitura de 1 byte andaria 2.
    fifo_lido: bool,
    agenda: Agenda<Tarefa>,
    escutando: bool,
    ar: Vec<EventoAr>,
    enviados: u32,
    recebidos: u32,
}

impl Nucleo {
    fn novo() -> Self {
        let mut n = Nucleo {
            regs: [0; 0x80],
            fifo: [0; 256],
            rx_ptr: 0,
            end: None,
            fifo_lido: false,
            agenda: Agenda::default(),
            escutando: false,
            ar: vec![],
            enviados: 0,
            recebidos: 0,
        };
        n.reset_regs();
        n
    }

    fn reset_regs(&mut self) {
        self.regs = [0; 0x80];
        self.fifo = [0; 256];
        for (a, v) in [
            (OP_MODE, 0x09),
            (FRF_MSB, 0x6C),
            (FRF_MSB + 1, 0x80),
            (PA_CONFIG, 0x4F),
            (0x0A, 0x09),
            (0x0B, 0x2B),
            (0x0C, 0x20),
            (FIFO_TX_BASE, 0x80),
            (MODEM_CONFIG1, 0x72),
            (MODEM_CONFIG2, 0x70),
            (SYMB_TIMEOUT_LSB, 0x64),
            (PREAMBLE_MSB + 1, 0x08),
            (PAYLOAD_LENGTH, 0x01),
            (0x23, 0xFF),
            (SYNC_WORD, 0x12),
            (VERSION, 0x12),
            (PA_DAC, 0x84),
        ] {
            self.regs[a] = v;
        }
    }

    // ----- configuração derivada -----

    fn lora(&self) -> bool {
        self.regs[OP_MODE] & 0x80 != 0
    }
    fn modo(&self) -> u8 {
        self.regs[OP_MODE] & 7
    }
    fn frequencia_hz(&self) -> u64 {
        let frf = ((self.regs[FRF_MSB] as u64) << 16)
            | ((self.regs[FRF_MSB + 1] as u64) << 8)
            | self.regs[FRF_MSB + 2] as u64;
        (frf * 32_000_000) >> 19
    }
    fn sf(&self) -> u8 {
        (self.regs[MODEM_CONFIG2] >> 4).clamp(6, 12)
    }
    fn largura_hz(&self) -> u32 {
        LARGURAS[((self.regs[MODEM_CONFIG1] >> 4) as usize).min(9)]
    }
    fn canal(&self) -> Canal {
        Canal::lora(
            self.frequencia_hz(),
            self.sf(),
            self.largura_hz(),
            self.regs[SYNC_WORD],
        )
    }
    fn implicito(&self) -> bool {
        self.regs[MODEM_CONFIG1] & 1 != 0
    }
    fn pacote(&self, tamanho: usize) -> PacoteLora {
        PacoteLora {
            sf: self.sf(),
            largura_hz: self.largura_hz(),
            taxa_codigo: ((self.regs[MODEM_CONFIG1] >> 1) & 7).clamp(1, 4),
            preambulo: u16::from_be_bytes([self.regs[PREAMBLE_MSB], self.regs[PREAMBLE_MSB + 1]]),
            cabecalho_implicito: self.implicito(),
            crc: self.regs[MODEM_CONFIG2] & 0x04 != 0,
            otimizar_taxa_baixa: self.regs[MODEM_CONFIG3] & 0x08 != 0,
            tamanho,
        }
    }
    fn potencia_dbm(&self) -> f64 {
        let pa = self.regs[PA_CONFIG];
        let op = (pa & 0x0F) as f64;
        if pa & 0x80 != 0 {
            if self.regs[PA_DAC] & 7 == 7 {
                (5.0 + op).min(20.0)
            } else {
                2.0 + op
            }
        } else {
            let max = 10.8 + 0.6 * ((pa >> 4) & 7) as f64;
            max - (15.0 - op)
        }
    }
    /// Deslocamento do RSSI: 157 na porta HF (≥ 779 MHz), 164 na LF.
    fn deslocamento_rssi(&self) -> f64 {
        if self.frequencia_hz() >= 779_000_000 {
            157.0
        } else {
            164.0
        }
    }

    fn sinalizar(&mut self, bits: u8) {
        self.regs[IRQ_FLAGS] |= bits & !self.regs[IRQ_MASK];
    }

    fn dio0(&self) -> bool {
        let f = self.regs[IRQ_FLAGS];
        match self.regs[DIO_MAPPING1] >> 6 {
            0 => f & RX_DONE != 0,
            1 => f & TX_DONE != 0,
            2 => f & CAD_DONE != 0,
            _ => false,
        }
    }

    // ----- ar -----

    fn escutar(&mut self, t: Ns, sim: bool) {
        if sim {
            self.escutando = true;
            let canal = self.canal();
            self.ar.push(EventoAr::Escutar {
                t,
                canal: Some(canal),
            });
        } else if self.escutando {
            self.escutando = false;
            self.ar.push(EventoAr::Escutar { t, canal: None });
        }
    }

    fn para_stdby(&mut self) {
        self.regs[OP_MODE] = (self.regs[OP_MODE] & !7) | STDBY;
    }

    // ----- registradores -----

    fn ler(&mut self, a: usize) -> u8 {
        match a {
            FIFO => {
                self.fifo_lido = true;
                self.fifo[self.regs[FIFO_ADDR_PTR] as usize]
            }
            RSSI_VALUE => {
                let r = ruido_dbm(self.largura_hz() as f64) + self.deslocamento_rssi();
                r.clamp(0.0, 255.0) as u8
            }
            _ => self.regs[a & 0x7F],
        }
    }

    fn escrever(&mut self, t: Ns, a: usize, v: u8) {
        match a {
            FIFO => {
                if self.modo() != SLEEP {
                    let p = self.regs[FIFO_ADDR_PTR];
                    self.fifo[p as usize] = v;
                    self.regs[FIFO_ADDR_PTR] = p.wrapping_add(1);
                }
            }
            OP_MODE => self.mudar_modo(t, v),
            IRQ_FLAGS => self.regs[IRQ_FLAGS] &= !v,
            VERSION | FIFO_RX_CURRENT | RX_NB_BYTES | 0x14..=0x1B => {}
            _ => {
                self.regs[a & 0x7F] = v;
                let muda_canal = (FRF_MSB..=FRF_MSB + 2).contains(&a)
                    || matches!(a, MODEM_CONFIG1 | MODEM_CONFIG2 | SYNC_WORD);
                if self.escutando && muda_canal {
                    self.escutar(t, true);
                }
            }
        }
    }

    fn mudar_modo(&mut self, t: Ns, v: u8) {
        let antes = self.modo();
        // LongRangeMode só muda em SLEEP (ou na mesma escrita que vai para SLEEP, como a
        // biblioteca LoRa faz logo depois do reset: 0x80 a partir do standby FSK)
        let lora = if antes == SLEEP || v & 7 == SLEEP {
            v & 0x80
        } else {
            self.regs[OP_MODE] & 0x80
        };
        self.regs[OP_MODE] = lora | (v & 0x7F);
        let modo = self.modo();
        // sai do que estava fazendo
        self.agenda.limpar();
        self.escutar(t, false);
        if modo == SLEEP {
            self.fifo = [0; 256];
        }
        if !self.lora() {
            return;
        }
        match modo {
            TX => {
                let n = self.regs[PAYLOAD_LENGTH] as usize;
                let base = self.regs[FIFO_TX_BASE] as usize;
                let carga: Vec<u8> = (0..n).map(|i| self.fifo[(base + i) & 0xFF]).collect();
                let p = self.pacote(n);
                let dur = tempo_no_ar_lora(&p);
                let mut dados = vec![u8::from(p.cabecalho_implicito), u8::from(p.crc)];
                dados.extend_from_slice(&carga);
                self.ar.push(EventoAr::Transmitir {
                    t,
                    canal: self.canal(),
                    potencia_dbm: self.potencia_dbm(),
                    duracao: dur,
                    dados,
                });
                self.enviados += 1;
                self.agenda.agendar(t + dur, Tarefa::FimTx);
            }
            RXCONT | RXSINGLE => {
                if antes != RXCONT && antes != RXSINGLE {
                    self.rx_ptr = self.regs[FIFO_RX_BASE];
                }
                self.escutar(t, true);
                if modo == RXSINGLE {
                    let simbolos = (((self.regs[MODEM_CONFIG2] & 3) as u64) << 8)
                        | self.regs[SYMB_TIMEOUT_LSB] as u64;
                    let dur = simbolos.max(4) * simbolo_lora(self.sf(), self.largura_hz());
                    self.agenda.agendar(t + dur, Tarefa::FimRxSingle);
                }
            }
            CAD => {
                let dur = 2 * simbolo_lora(self.sf(), self.largura_hz());
                self.agenda.agendar(t + dur, Tarefa::FimCad);
            }
            _ => {}
        }
    }

    fn executar(&mut self, t: Ns, tarefa: Tarefa) {
        match tarefa {
            Tarefa::FimTx => {
                self.sinalizar(TX_DONE);
                self.para_stdby();
            }
            Tarefa::FimRxSingle => {
                self.escutar(t, false);
                self.sinalizar(RX_TIMEOUT);
                self.para_stdby();
            }
            Tarefa::FimCad => {
                self.sinalizar(CAD_DONE);
                self.para_stdby();
            }
        }
    }

    fn receber(&mut self, e: &Entrega) {
        let modo = self.modo();
        if !self.lora() || (modo != RXCONT && modo != RXSINGLE) || e.canal != self.canal() {
            return;
        }
        if e.dados.len() < 2 {
            return;
        }
        let implicito = e.dados[0] != 0;
        let carga = &e.dados[2..];
        if implicito != self.implicito()
            || (implicito && carga.len() != self.regs[PAYLOAD_LENGTH] as usize)
        {
            return; // o receptor não entenderia o cabeçalho
        }
        let ini = self.rx_ptr;
        for (i, b) in carga.iter().enumerate() {
            self.fifo[ini.wrapping_add(i as u8) as usize] = *b;
        }
        self.rx_ptr = ini.wrapping_add(carga.len() as u8);
        self.regs[FIFO_RX_CURRENT] = ini;
        self.regs[RX_NB_BYTES] = carga.len() as u8;
        self.regs[PKT_SNR] = (e.snr_db * 4.0).round().clamp(-128.0, 127.0) as i8 as u8;
        self.regs[PKT_RSSI] = (e.rssi_dbm + self.deslocamento_rssi())
            .round()
            .clamp(0.0, 255.0) as u8;
        // contadores de cabeçalho e de pacote válidos (16 bits cada)
        for a in [0x14, 0x16] {
            let n = u16::from_be_bytes([self.regs[a], self.regs[a + 1]]).wrapping_add(1);
            [self.regs[a], self.regs[a + 1]] = n.to_be_bytes();
        }
        self.sinalizar(RX_DONE | if implicito { 0 } else { VALID_HEADER });
        self.recebidos += 1;
        if modo == RXSINGLE {
            self.agenda.limpar();
            self.escutar(e.t, false);
            self.para_stdby();
        }
    }
}

impl DispositivoSpiRadio for Nucleo {
    fn selecionar(&mut self, _t: Ns) -> u8 {
        self.end = None;
        self.fifo_lido = false;
        0
    }

    fn desselecionar(&mut self, _t: Ns) {
        self.end = None;
        self.fifo_lido = false;
    }

    fn trocar(&mut self, t: Ns, mosi: u8) -> u8 {
        if std::mem::take(&mut self.fifo_lido) {
            self.regs[FIFO_ADDR_PTR] = self.regs[FIFO_ADDR_PTR].wrapping_add(1);
        }
        match self.end {
            None => {
                let a = (mosi & 0x7F) as usize;
                let escrita = mosi & 0x80 != 0;
                self.end = Some((a, escrita));
                if escrita {
                    0
                } else {
                    self.ler(a)
                }
            }
            Some((a, escrita)) => {
                let prox = if a == FIFO { FIFO } else { (a + 1) & 0x7F };
                if escrita {
                    self.escrever(t, a, mosi);
                    self.end = Some((prox, true));
                    0
                } else {
                    self.end = Some((prox, false));
                    self.ler(prox)
                }
            }
        }
    }
}

/// SX1276 como peça: SPI no NSS/SCK/MOSI/MISO, RESET (ativo em baixo) e DIO0.
pub struct Sx1276 {
    spi: EscravoSpi,
    n: Nucleo,
    dio0: Saida,
    reset: bool,
}

impl Default for Sx1276 {
    fn default() -> Self {
        Self::novo()
    }
}

impl Sx1276 {
    pub fn novo() -> Self {
        Sx1276 {
            spi: EscravoSpi::novo(PINO_MISO),
            n: Nucleo::novo(),
            dio0: Saida::Solto,
            reset: false,
        }
    }

    pub fn registrador(&self, a: u8) -> u8 {
        self.n.regs[(a & 0x7F) as usize]
    }
    pub fn frequencia_hz(&self) -> u64 {
        self.n.frequencia_hz()
    }
    pub fn canal(&self) -> Canal {
        self.n.canal()
    }
    pub fn potencia_dbm(&self) -> f64 {
        self.n.potencia_dbm()
    }
    pub fn escutando(&self) -> bool {
        self.n.escutando
    }
    /// Pacotes transmitidos e recebidos.
    pub fn contadores(&self) -> (u32, u32) {
        (self.n.enviados, self.n.recebidos)
    }

    fn atualizar_dio0(&mut self, t: Ns, saidas: &mut Vec<EventoPeca>) {
        let s = Saida::de_bit(self.n.dio0());
        if s != self.dio0 {
            self.dio0 = s;
            saidas.push(EventoPeca::Pino {
                t,
                pino: PINO_DIO0,
                saida: s,
            });
        }
    }
}

impl Peca for Sx1276 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        if pino == PINO_RESET {
            let em_reset = !nivel.alto();
            if em_reset && !self.reset {
                self.n.agenda.limpar();
                self.n.escutar(t, false);
                self.n.reset_regs();
            }
            self.reset = em_reset;
            self.atualizar_dio0(t, saidas);
            return;
        }
        if self.reset {
            return;
        }
        let linha = match pino {
            PINO_NSS => LinhaSpi::Cs,
            PINO_SCK => LinhaSpi::Sck,
            PINO_MOSI => LinhaSpi::Mosi,
            _ => return,
        };
        self.spi.ao_mudar(t, linha, nivel, &mut self.n, saidas);
        self.atualizar_dio0(t, saidas);
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        while let Some((t, tarefa)) = self.n.agenda.tirar_ate(ate) {
            self.n.executar(t, tarefa);
            self.atualizar_dio0(t, saidas);
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.n.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Ligado(matches!(self.n.modo(), TX | RXCONT | RXSINGLE))
    }
}

impl PecaRadio for Sx1276 {
    fn tirar_eventos_ar(&mut self) -> Vec<EventoAr> {
        std::mem::take(&mut self.n.ar)
    }

    fn receber(&mut self, entrega: &Entrega, saidas: &mut Vec<EventoPeca>) {
        self.n.receber(entrega);
        self.atualizar_dio0(entrega.t, saidas);
    }
}
