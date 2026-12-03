//! nRF24L01+ (Nordic), pelo datasheet v1.0: SPI (comandos e registradores), FIFOs de TX e RX
//! de 3 níveis, 6 pipes de recepção, Enhanced ShockBurst com auto-ack, retransmissão
//! (ARD/ARC), PID e detecção de duplicata, carga dinâmica (DPL) e carga no ACK.
//!
//! Tempos: 1,5 ms para sair do power-down (Tpd2stby), 130 µs de acomodação do PLL antes de TX
//! e de RX, ACK 130 µs depois do fim do quadro. Não modela: REUSE_TX_PL, onda contínua, o
//! limite de 4 ms em TX, nRF24L01 sem "+" (ACTIVATE é aceito e ignorado).
//!
//! No ar, o quadro leva tipo (dados/ACK), largura do endereço, tamanho do CRC, PID, NO_ACK,
//! endereço e carga; o receptor recusa se endereço, CRC ou tamanho não baterem (no chip real o
//! CRC falharia).

use super::{Agenda, DispositivoSpiRadio, EscravoSpi, LinhaSpi, PecaRadio};
use crate::tipos::*;
use ::radio::tempo::tempo_no_ar_nrf24;
use ::radio::{Canal, Entrega, EventoAr};
use std::collections::VecDeque;

pub const INFO: InfoTipo = InfoTipo {
    id: "nrf24l01",
    nome: "Rádio nRF24L01+ (2,4 GHz, SPI)",
    pinos: &["GND", "VCC", "CE", "CSN", "SCK", "MOSI", "MISO", "IRQ"],
    propriedades: &[],
    criar: || Box::new(Nrf24::novo()),
};

const PINO_CE: usize = 2;
const PINO_CSN: usize = 3;
const PINO_SCK: usize = 4;
const PINO_MOSI: usize = 5;
const PINO_MISO: usize = 6;
const PINO_IRQ: usize = 7;

const CONFIG: usize = 0x00;
const EN_AA: usize = 0x01;
const EN_RXADDR: usize = 0x02;
const SETUP_AW: usize = 0x03;
const SETUP_RETR: usize = 0x04;
const RF_CH: usize = 0x05;
const RF_SETUP: usize = 0x06;
const STATUS: usize = 0x07;
const OBSERVE_TX: usize = 0x08;
const RPD: usize = 0x09;
const RX_ADDR_P0: usize = 0x0A;
const RX_ADDR_P1: usize = 0x0B;
const TX_ADDR: usize = 0x10;
const RX_PW_P0: usize = 0x11;
const FIFO_STATUS: usize = 0x17;
const DYNPD: usize = 0x1C;
const FEATURE: usize = 0x1D;

const RX_DR: u8 = 0x40;
const TX_DS: u8 = 0x20;
const MAX_RT: u8 = 0x10;

const US: Ns = 1_000;
const T_ACOMODA: Ns = 130 * US;
const T_LIGAR: Ns = 1_500 * US;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modo {
    Desligado,
    Espera,
    Rx,
    Tx,
    EsperaAck,
    Ack,
}

#[derive(Clone, Debug, PartialEq)]
enum Tarefa {
    IniciarRx,
    IniciarTx,
    FimTx,
    FimEsperaAck,
    EnviarAck {
        endereco: Vec<u8>,
        pid: u8,
        carga: Vec<u8>,
    },
    FimAck {
        com_carga: bool,
    },
}

#[derive(Clone, Debug)]
struct PacoteTx {
    dados: Vec<u8>,
    sem_ack: bool,
}

/// Quadro no ar (codificação interna do emulador).
struct Quadro {
    ack: bool,
    largura: usize,
    crc: usize,
    pid: u8,
    sem_ack: bool,
    endereco: Vec<u8>,
    carga: Vec<u8>,
}

impl Quadro {
    fn codificar(&self) -> Vec<u8> {
        let mut v = vec![
            u8::from(self.ack),
            self.largura as u8,
            self.crc as u8,
            self.pid,
            u8::from(self.sem_ack),
        ];
        v.extend_from_slice(&self.endereco);
        v.extend_from_slice(&self.carga);
        v
    }

    fn decodificar(b: &[u8]) -> Option<Quadro> {
        let largura = *b.get(1)? as usize;
        if b.len() < 5 + largura {
            return None;
        }
        Some(Quadro {
            ack: b[0] != 0,
            largura,
            crc: b[2] as usize,
            pid: b[3],
            sem_ack: b[4] != 0,
            endereco: b[5..5 + largura].to_vec(),
            carga: b[5 + largura..].to_vec(),
        })
    }
}

struct Nucleo {
    regs: [u8; 0x20],
    p0: [u8; 5],
    p1: [u8; 5],
    tx_addr: [u8; 5],
    tx_fifo: VecDeque<PacoteTx>,
    rx_fifo: VecDeque<(u8, Vec<u8>)>,
    ack_fifo: [VecDeque<Vec<u8>>; 6],
    ce: bool,
    pulso_ce: bool,
    /// Comando SPI em curso: (byte de comando, bytes de dados já trocados).
    cmd: Option<u8>,
    n: usize,
    buf: Vec<u8>,
    lido: bool,
    modo: Modo,
    escutando: bool,
    pronto_em: Ns,
    agenda: Agenda<Tarefa>,
    pid: u8,
    tentativas: u8,
    ultimo_rx: [Option<(u8, Vec<u8>)>; 6],
    ar: Vec<EventoAr>,
    /// Contadores para a interface e os testes.
    enviados: u32,
    recebidos: u32,
}

impl Nucleo {
    fn novo() -> Self {
        let mut n = Nucleo {
            regs: [0; 0x20],
            p0: [0xE7; 5],
            p1: [0xC2; 5],
            tx_addr: [0xE7; 5],
            tx_fifo: VecDeque::new(),
            rx_fifo: VecDeque::new(),
            ack_fifo: Default::default(),
            ce: false,
            pulso_ce: false,
            cmd: None,
            n: 0,
            buf: vec![],
            lido: false,
            modo: Modo::Desligado,
            escutando: false,
            pronto_em: 0,
            agenda: Agenda::default(),
            pid: 0,
            tentativas: 0,
            ultimo_rx: Default::default(),
            ar: vec![],
            enviados: 0,
            recebidos: 0,
        };
        n.reset_regs();
        n
    }

    fn reset_regs(&mut self) {
        self.regs = [0; 0x20];
        self.regs[CONFIG] = 0x08;
        self.regs[EN_AA] = 0x3F;
        self.regs[EN_RXADDR] = 0x03;
        self.regs[SETUP_AW] = 0x03;
        self.regs[SETUP_RETR] = 0x03;
        self.regs[RF_CH] = 0x02;
        self.regs[RF_SETUP] = 0x0E;
        self.regs[STATUS] = 0x0E;
        self.regs[0x0C] = 0xC3;
        self.regs[0x0D] = 0xC4;
        self.regs[0x0E] = 0xC5;
        self.regs[0x0F] = 0xC6;
    }

    // ----- configuração derivada -----

    fn ligado(&self) -> bool {
        self.regs[CONFIG] & 0x02 != 0
    }
    fn prim_rx(&self) -> bool {
        self.regs[CONFIG] & 0x01 != 0
    }
    fn largura(&self) -> usize {
        match self.regs[SETUP_AW] & 3 {
            1 => 3,
            2 => 4,
            _ => 5,
        }
    }
    fn crc(&self) -> usize {
        if self.regs[CONFIG] & 0x08 != 0 || self.regs[EN_AA] & 0x3F != 0 {
            if self.regs[CONFIG] & 0x04 != 0 {
                2
            } else {
                1
            }
        } else {
            0
        }
    }
    fn taxa(&self) -> u32 {
        let s = self.regs[RF_SETUP];
        if s & 0x20 != 0 {
            250_000
        } else if s & 0x08 != 0 {
            2_000_000
        } else {
            1_000_000
        }
    }
    fn potencia_dbm(&self) -> f64 {
        [-18.0, -12.0, -6.0, 0.0][((self.regs[RF_SETUP] >> 1) & 3) as usize]
    }
    fn canal(&self) -> Canal {
        Canal::nrf24(self.regs[RF_CH] & 0x7F, self.taxa())
    }
    fn ard(&self) -> Ns {
        ((self.regs[SETUP_RETR] >> 4) as Ns + 1) * 250 * US
    }
    fn arc(&self) -> u8 {
        self.regs[SETUP_RETR] & 0x0F
    }
    fn dpl(&self, pipe: usize) -> bool {
        self.regs[FEATURE] & 0x04 != 0 && self.regs[DYNPD] & (1 << pipe) != 0
    }
    fn endereco_pipe(&self, pipe: usize) -> Vec<u8> {
        let w = self.largura();
        match pipe {
            0 => self.p0[..w].to_vec(),
            1 => self.p1[..w].to_vec(),
            _ => {
                let mut v = self.p1[..w].to_vec();
                v[0] = self.regs[0x0C + pipe - 2];
                v
            }
        }
    }

    fn status(&self) -> u8 {
        let p = self.rx_fifo.front().map(|x| x.0).unwrap_or(7);
        (self.regs[STATUS] & 0x70) | (p << 1) | u8::from(self.tx_fifo.len() >= 3)
    }

    fn irq_ativo(&self) -> bool {
        self.regs[STATUS] & 0x70 & !self.regs[CONFIG] != 0
    }

    fn ler_reg(&self, a: usize, i: usize) -> u8 {
        match a {
            RX_ADDR_P0 => self.p0.get(i).copied().unwrap_or(0),
            RX_ADDR_P1 => self.p1.get(i).copied().unwrap_or(0),
            TX_ADDR => self.tx_addr.get(i).copied().unwrap_or(0),
            _ if i > 0 => 0,
            STATUS => self.status(),
            FIFO_STATUS => {
                (u8::from(self.tx_fifo.len() >= 3) << 5)
                    | (u8::from(self.tx_fifo.is_empty()) << 4)
                    | (u8::from(self.rx_fifo.len() >= 3) << 1)
                    | u8::from(self.rx_fifo.is_empty())
            }
            _ => self.regs.get(a).copied().unwrap_or(0),
        }
    }

    fn escrever_reg(&mut self, t: Ns, a: usize, i: usize, v: u8) {
        match a {
            RX_ADDR_P0 if i < 5 => self.p0[i] = v,
            RX_ADDR_P1 if i < 5 => self.p1[i] = v,
            TX_ADDR if i < 5 => self.tx_addr[i] = v,
            _ if i > 0 => {}
            STATUS => self.regs[STATUS] &= !(v & 0x70),
            OBSERVE_TX | RPD | FIFO_STATUS => {}
            CONFIG => {
                let antes = self.ligado();
                self.regs[CONFIG] = v & 0x7F;
                if !antes && self.ligado() {
                    self.pronto_em = t + T_LIGAR;
                    self.modo = Modo::Espera;
                }
            }
            RF_CH => {
                self.regs[RF_CH] = v & 0x7F;
                self.regs[OBSERVE_TX] &= 0x0F; // PLOS_CNT zera ao escrever RF_CH
                self.reescutar(t);
            }
            RF_SETUP => {
                self.regs[RF_SETUP] = v;
                self.reescutar(t);
            }
            0x11..=0x16 => self.regs[a] = v & 0x3F,
            _ if a < 0x20 => self.regs[a] = v,
            _ => {}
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

    fn reescutar(&mut self, t: Ns) {
        if self.escutando {
            self.escutar(t, true);
        }
    }

    fn transmitir(&mut self, t: Ns, q: Quadro) -> Ns {
        let dur = tempo_no_ar_nrf24(self.taxa(), q.largura, q.carga.len(), q.crc);
        self.escutar(t, false);
        self.ar.push(EventoAr::Transmitir {
            t,
            canal: self.canal(),
            potencia_dbm: self.potencia_dbm(),
            duracao: dur,
            dados: q.codificar(),
        });
        dur
    }

    // ----- máquina de estados -----

    fn desligar(&mut self, t: Ns) {
        self.agenda.limpar();
        self.escutar(t, false);
        self.modo = Modo::Desligado;
        self.tentativas = 0;
    }

    /// Decide o próximo passo depois de qualquer mudança (CE, CONFIG, FIFO…).
    fn avaliar(&mut self, t: Ns) {
        if !self.ligado() {
            if self.modo != Modo::Desligado {
                self.desligar(t);
            }
            return;
        }
        match self.modo {
            Modo::Tx | Modo::EsperaAck | Modo::Ack => {}
            Modo::Rx => {
                if !(self.prim_rx() && self.ce) {
                    self.escutar(t, false);
                    self.modo = Modo::Espera;
                    self.avaliar(t);
                }
            }
            Modo::Espera | Modo::Desligado => {
                self.modo = Modo::Espera;
                let base = t.max(self.pronto_em);
                if self.prim_rx() && self.ce {
                    if !self.agenda.tem(|x| *x == Tarefa::IniciarRx) {
                        self.agenda.agendar(base + T_ACOMODA, Tarefa::IniciarRx);
                    }
                } else {
                    self.agenda.cancelar(|x| *x == Tarefa::IniciarRx);
                }
                if !self.prim_rx()
                    && (self.ce || self.pulso_ce)
                    && !self.tx_fifo.is_empty()
                    && self.regs[STATUS] & MAX_RT == 0
                    && !self.agenda.tem(|x| *x == Tarefa::IniciarTx)
                {
                    self.agenda.agendar(base + T_ACOMODA, Tarefa::IniciarTx);
                }
                self.pulso_ce = false;
            }
        }
    }

    fn executar(&mut self, t: Ns, tarefa: Tarefa) {
        match tarefa {
            Tarefa::IniciarRx => {
                if self.ligado() && self.prim_rx() && self.ce && self.modo == Modo::Espera {
                    self.modo = Modo::Rx;
                    self.escutar(t, true);
                }
            }
            Tarefa::IniciarTx => {
                let Some(p) = self.tx_fifo.front().cloned() else {
                    self.modo = Modo::Espera;
                    return;
                };
                if !self.ligado() || self.prim_rx() {
                    self.modo = Modo::Espera;
                    return;
                }
                if self.tentativas == 0 {
                    self.pid = (self.pid + 1) & 3;
                }
                let q = Quadro {
                    ack: false,
                    largura: self.largura(),
                    crc: self.crc(),
                    pid: self.pid,
                    sem_ack: p.sem_ack,
                    endereco: self.tx_addr[..self.largura()].to_vec(),
                    carga: p.dados,
                };
                let dur = self.transmitir(t, q);
                self.enviados += 1;
                self.modo = Modo::Tx;
                self.agenda.agendar(t + dur, Tarefa::FimTx);
            }
            Tarefa::FimTx => {
                let sem_ack = self.tx_fifo.front().is_none_or(|p| p.sem_ack);
                if sem_ack || self.regs[EN_AA] & 1 == 0 {
                    self.tx_ok(t, vec![]);
                } else {
                    self.modo = Modo::EsperaAck;
                    self.escutar(t, true);
                    self.agenda.agendar(t + self.ard(), Tarefa::FimEsperaAck);
                }
            }
            Tarefa::FimEsperaAck => {
                self.escutar(t, false);
                if self.tentativas < self.arc() {
                    self.tentativas += 1;
                    self.executar(t, Tarefa::IniciarTx);
                } else {
                    self.regs[STATUS] |= MAX_RT;
                    let plos = (self.regs[OBSERVE_TX] >> 4).saturating_add(1).min(15);
                    self.regs[OBSERVE_TX] = (plos << 4) | (self.tentativas & 0x0F);
                    self.tentativas = 0;
                    self.modo = Modo::Espera;
                    self.avaliar(t);
                }
            }
            Tarefa::EnviarAck {
                endereco,
                pid,
                carga,
            } => {
                let com_carga = !carga.is_empty();
                let q = Quadro {
                    ack: true,
                    largura: self.largura(),
                    crc: self.crc(),
                    pid,
                    sem_ack: false,
                    endereco,
                    carga,
                };
                let dur = self.transmitir(t, q);
                self.agenda.agendar(t + dur, Tarefa::FimAck { com_carga });
            }
            Tarefa::FimAck { com_carga } => {
                if com_carga {
                    self.regs[STATUS] |= TX_DS;
                }
                // volta a escutar direto (o PTX retransmite ARD depois; não dá para perder 130 µs)
                if self.ligado() && self.prim_rx() && self.ce {
                    self.modo = Modo::Rx;
                    self.escutar(t, true);
                } else {
                    self.modo = Modo::Espera;
                    self.avaliar(t);
                }
            }
        }
    }

    fn tx_ok(&mut self, t: Ns, carga_ack: Vec<u8>) {
        self.regs[STATUS] |= TX_DS;
        self.regs[OBSERVE_TX] = (self.regs[OBSERVE_TX] & 0xF0) | (self.tentativas & 0x0F);
        self.tx_fifo.pop_front();
        self.tentativas = 0;
        if !carga_ack.is_empty() && self.rx_fifo.len() < 3 {
            self.rx_fifo.push_back((0, carga_ack));
            self.regs[STATUS] |= RX_DR;
        }
        self.modo = Modo::Espera;
        self.avaliar(t);
    }

    fn receber(&mut self, e: &Entrega) {
        let t = e.t;
        if e.canal != self.canal() {
            return;
        }
        let Some(q) = Quadro::decodificar(&e.dados) else {
            return;
        };
        if q.largura != self.largura() || q.crc != self.crc() {
            return;
        }
        self.regs[RPD] = u8::from(e.rssi_dbm >= -64.0);
        match self.modo {
            Modo::EsperaAck => {
                if q.ack && q.endereco == self.p0[..q.largura] && q.pid == self.pid {
                    self.agenda.cancelar(|x| *x == Tarefa::FimEsperaAck);
                    self.escutar(t, false);
                    self.tx_ok(t, q.carga);
                }
            }
            Modo::Rx if !q.ack => {
                let Some(pipe) = (0..6).find(|&p| {
                    self.regs[EN_RXADDR] & (1 << p) != 0 && self.endereco_pipe(p) == q.endereco
                }) else {
                    return;
                };
                let tamanho_ok = if self.dpl(pipe) {
                    !q.carga.is_empty() && q.carga.len() <= 32
                } else {
                    let pw = self.regs[RX_PW_P0 + pipe] as usize;
                    pw != 0 && q.carga.len() == pw
                };
                if !tamanho_ok {
                    return;
                }
                let duplicata = self.ultimo_rx[pipe]
                    .as_ref()
                    .is_some_and(|(pid, c)| *pid == q.pid && *c == q.carga);
                if !duplicata {
                    if self.rx_fifo.len() >= 3 {
                        return; // FIFO cheia: descarta e não confirma
                    }
                    self.rx_fifo.push_back((pipe as u8, q.carga.clone()));
                    self.regs[STATUS] |= RX_DR;
                    self.ultimo_rx[pipe] = Some((q.pid, q.carga));
                    self.recebidos += 1;
                }
                if self.regs[EN_AA] & (1 << pipe) != 0 && !q.sem_ack {
                    let carga = if self.regs[FEATURE] & 0x02 != 0 {
                        self.ack_fifo[pipe].pop_front().unwrap_or_default()
                    } else {
                        vec![]
                    };
                    self.escutar(t, false);
                    self.modo = Modo::Ack;
                    self.agenda.agendar(
                        t + T_ACOMODA,
                        Tarefa::EnviarAck {
                            endereco: q.endereco,
                            pid: q.pid,
                            carga,
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

impl DispositivoSpiRadio for Nucleo {
    fn selecionar(&mut self, _t: Ns) -> u8 {
        self.cmd = None;
        self.n = 0;
        self.buf.clear();
        self.lido = false;
        self.status()
    }

    fn desselecionar(&mut self, t: Ns) {
        if let Some(c) = self.cmd.take() {
            match c {
                0xA0 | 0xB0 if !self.buf.is_empty() && self.tx_fifo.len() < 3 => {
                    self.buf.truncate(32);
                    self.tx_fifo.push_back(PacoteTx {
                        dados: std::mem::take(&mut self.buf),
                        sem_ack: c == 0xB0,
                    });
                }
                0xA8..=0xAD if !self.buf.is_empty() => {
                    self.buf.truncate(32);
                    let pipe = (c & 7) as usize;
                    if self.ack_fifo[pipe].len() < 3 {
                        self.ack_fifo[pipe].push_back(std::mem::take(&mut self.buf));
                    }
                }
                0x61 if self.lido => {
                    self.rx_fifo.pop_front();
                }
                _ => {}
            }
        }
        self.avaliar(t);
    }

    fn trocar(&mut self, t: Ns, mosi: u8) -> u8 {
        let Some(c) = self.cmd else {
            self.cmd = Some(mosi);
            self.n = 0;
            return match mosi {
                0x00..=0x1F => self.ler_reg((mosi & 0x1F) as usize, 0),
                0x61 => {
                    self.lido = true;
                    self.rx_fifo
                        .front()
                        .and_then(|p| p.1.first().copied())
                        .unwrap_or(0)
                }
                0x60 => self.rx_fifo.front().map(|p| p.1.len() as u8).unwrap_or(0),
                0xE1 => {
                    self.tx_fifo.clear();
                    0
                }
                0xE2 => {
                    self.rx_fifo.clear();
                    0
                }
                _ => 0,
            };
        };
        let i = self.n;
        self.n += 1;
        match c {
            0x00..=0x1F => self.ler_reg((c & 0x1F) as usize, i + 1),
            0x20..=0x3F => {
                self.escrever_reg(t, (c & 0x1F) as usize, i, mosi);
                0
            }
            0x61 => self
                .rx_fifo
                .front()
                .and_then(|p| p.1.get(i + 1).copied())
                .unwrap_or(0),
            0xA0 | 0xB0 | 0xA8..=0xAD => {
                if self.buf.len() < 32 {
                    self.buf.push(mosi);
                }
                0
            }
            _ => 0,
        }
    }
}

/// nRF24L01+ como peça: SPI no CSN/SCK/MOSI/MISO, CE e IRQ (ativo em baixo).
pub struct Nrf24 {
    spi: EscravoSpi,
    n: Nucleo,
    irq: Saida,
}

impl Default for Nrf24 {
    fn default() -> Self {
        Self::novo()
    }
}

impl Nrf24 {
    pub fn novo() -> Self {
        Nrf24 {
            spi: EscravoSpi::novo(PINO_MISO),
            n: Nucleo::novo(),
            irq: Saida::Solto,
        }
    }

    /// Valor de um registrador de 1 byte (para testes e a interface).
    pub fn registrador(&self, a: u8) -> u8 {
        self.n.ler_reg(a as usize & 0x1F, 0)
    }
    /// Endereço de TX configurado (na largura atual, LSB primeiro).
    pub fn endereco_tx(&self) -> Vec<u8> {
        self.n.tx_addr[..self.n.largura()].to_vec()
    }
    pub fn canal(&self) -> Canal {
        self.n.canal()
    }
    pub fn escutando(&self) -> bool {
        self.n.escutando
    }
    /// Quadros de dados transmitidos (inclui retransmissões) e recebidos (sem duplicatas).
    pub fn contadores(&self) -> (u32, u32) {
        (self.n.enviados, self.n.recebidos)
    }

    fn atualizar_irq(&mut self, t: Ns, saidas: &mut Vec<EventoPeca>) {
        let s = if self.n.irq_ativo() {
            Saida::Baixo
        } else {
            Saida::Alto
        };
        if s != self.irq {
            self.irq = s;
            saidas.push(EventoPeca::Pino {
                t,
                pino: PINO_IRQ,
                saida: s,
            });
        }
    }
}

impl Peca for Nrf24 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        let linha = match pino {
            PINO_CE => {
                let alto = nivel.alto();
                if alto && !self.n.ce {
                    self.n.pulso_ce = true;
                }
                self.n.ce = alto;
                self.n.avaliar(t);
                self.atualizar_irq(t, saidas);
                return;
            }
            PINO_CSN => LinhaSpi::Cs,
            PINO_SCK => LinhaSpi::Sck,
            PINO_MOSI => LinhaSpi::Mosi,
            _ => return,
        };
        self.spi.ao_mudar(t, linha, nivel, &mut self.n, saidas);
        self.atualizar_irq(t, saidas);
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        while let Some((t, tarefa)) = self.n.agenda.tirar_ate(ate) {
            self.n.executar(t, tarefa);
            self.atualizar_irq(t, saidas);
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.n.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Ligado(self.n.modo == Modo::Tx || self.n.modo == Modo::Rx)
    }
}

impl PecaRadio for Nrf24 {
    fn tirar_eventos_ar(&mut self) -> Vec<EventoAr> {
        std::mem::take(&mut self.n.ar)
    }

    fn receber(&mut self, entrega: &Entrega, saidas: &mut Vec<EventoPeca>) {
        self.n.receber(entrega);
        self.atualizar_irq(entrega.t, saidas);
    }
}
