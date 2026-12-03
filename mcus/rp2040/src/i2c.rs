//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/i2c.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! I2C (Synopsys DW_apb_i2c) em modo mestre, endereço de 7 bits, FIFOs de 16, comandos com
//! STOP e RESTART, abortos por NACK (`IC_TX_ABRT_SOURCE`), interrupções e DREQ.
//!
//! Diferenças em relação ao rp2040js: lá cada fase termina por callback; aqui cada fase
//! (START+endereço, byte, STOP) dura o tempo das contagens de SCL (`IC_xS_SCL_HCNT/LCNT`) e
//! gera a forma de onda em SCL/SDA (dreno aberto: nível baixo = dirigir; alto = soltar) para as
//! peças do circuito. Quem responde é um [`DispositivoI2c`] ligado pelo dono do emulador. Sem
//! dispositivo no endereço, vale `presumir_ack`: a peça do circuito só vê os pinos depois, então
//! o controlador não tem como ler o ACK dela a tempo (limitação documentada no README).

use std::collections::VecDeque;

pub const PAPEL_SDA: u8 = 0;
pub const PAPEL_SCL: u8 = 1;

/// Máscara dos GPIO com o papel `papel` (SDA par, SCL ímpar) no I2C `n`.
pub fn pinos(n: usize, papel: u8) -> u32 {
    (0..30u32)
        .filter(|p| (p / 2) as usize % 2 == n && (p % 2) as u8 == papel)
        .fold(0, |m, p| m | (1 << p))
}

/// Peça I2C ligada direto ao controlador.
pub trait DispositivoI2c: Send {
    /// Endereço de 7 bits.
    fn endereco(&self) -> u8;
    /// Endereço reconhecido; `leitura` = o mestre vai ler. Devolve o ACK.
    fn iniciar(&mut self, _leitura: bool) -> bool {
        true
    }
    /// Byte escrito pelo mestre. Devolve `true` para ACK.
    fn escrever(&mut self, byte: u8) -> bool;
    /// Próximo byte que o mestre lê.
    fn ler(&mut self) -> u8;
    /// STOP.
    fn parar(&mut self) {}
}

/// O que acontece no barramento, para o dono responder (dispositivos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pedido {
    Iniciar { endereco: u8, leitura: bool },
    Escrever(u8),
    Ler,
    Parar,
}

/// Mudança de linha agendada: `nivel = false` dirige em baixo; `true` solta (pull-up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Linha {
    pub tempo_ps: u64,
    pub papel: u8,
    pub nivel: bool,
}

const CMD_LER: u32 = 1 << 8;
const CMD_STOP: u32 = 1 << 9;
const CMD_RESTART: u32 = 1 << 10;

const R_RX_UNDER: u32 = 1;
const R_RX_OVER: u32 = 1 << 1;
const R_RX_FULL: u32 = 1 << 2;
const R_TX_OVER: u32 = 1 << 3;
const R_TX_EMPTY: u32 = 1 << 4;
const R_TX_ABRT: u32 = 1 << 6;
const R_ACTIVITY: u32 = 1 << 8;
const R_STOP_DET: u32 = 1 << 9;
const R_START_DET: u32 = 1 << 10;

const ABRT_7B_ADDR_NOACK: u32 = 1;
const ABRT_TXDATA_NOACK: u32 = 1 << 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fase {
    /// START (ou RESTART) + endereço + ACK.
    Endereco {
        leitura: bool,
        ack: bool,
    },
    /// Byte escrito; `stop` = o comando pedia STOP depois.
    Escrita {
        ack: bool,
        stop: bool,
    },
    Leitura {
        valor: u8,
        stop: bool,
    },
    Stop,
}

#[derive(Debug, Clone)]
pub struct I2c {
    con: u32,
    tar: u32,
    ss_hcnt: u32,
    ss_lcnt: u32,
    fs_hcnt: u32,
    fs_lcnt: u32,
    intr_mask: u32,
    rx_tl: u32,
    tx_tl: u32,
    enable: u32,
    abrt_source: u32,
    sda_hold: u32,
    dma_cr: u32,
    dma_tdlr: u32,
    dma_rdlr: u32,
    sda_setup: u32,
    spklen: u32,
    /// Bits de interrupção que ficam até serem limpos.
    pegajosos: u32,
    pub tx: VecDeque<u32>,
    pub rx: VecDeque<u8>,
    /// Fase em curso e quando termina.
    fase: Option<(u64, Fase)>,
    conectado: Option<bool>,
    /// Sem dispositivo no endereço: responde ACK mesmo assim (ver o topo do módulo).
    pub presumir_ack: bool,
}

impl Default for I2c {
    fn default() -> Self {
        Self::novo()
    }
}

impl I2c {
    pub fn novo() -> Self {
        I2c {
            con: 0x65,
            tar: 0x55,
            ss_hcnt: 0x28,
            ss_lcnt: 0x2f,
            fs_hcnt: 0x06,
            fs_lcnt: 0x0d,
            intr_mask: 0x8ff,
            rx_tl: 0,
            tx_tl: 0,
            enable: 0,
            abrt_source: 0,
            sda_hold: 1,
            dma_cr: 0,
            dma_tdlr: 0,
            dma_rdlr: 0,
            sda_setup: 0x64,
            spklen: 7,
            pegajosos: 0,
            tx: VecDeque::new(),
            rx: VecDeque::new(),
            fase: None,
            conectado: None,
            presumir_ack: true,
        }
    }

    fn em_byte(&self) -> bool {
        matches!(self.fase, Some((_, f)) if f != Fase::Stop)
    }

    fn raw(&self) -> u32 {
        let mut r = self.pegajosos;
        let tx_vazio_ctrl = self.con & (1 << 8) != 0;
        if self.tx.len() as u32 <= self.tx_tl && (!tx_vazio_ctrl || !self.em_byte()) {
            r |= R_TX_EMPTY;
        }
        if self.rx.len() as u32 > self.rx_tl {
            r |= R_RX_FULL;
        }
        if self.fase.is_some() || self.conectado.is_some() {
            r |= R_ACTIVITY;
        }
        r
    }

    pub fn irq(&self) -> bool {
        self.raw() & self.intr_mask != 0
    }

    pub fn dreq(&self, rx: bool) -> bool {
        if rx {
            self.dma_cr & 1 != 0 && !self.rx.is_empty()
        } else {
            self.dma_cr & 2 != 0 && self.tx.len() < 16
        }
    }

    pub fn proximo_ps(&self) -> Option<u64> {
        self.fase.map(|f| f.0)
    }

    /// Meio período de SCL em ps (fase alta, fase baixa).
    fn tempos_ps(&self, clk_sys: u32) -> (u64, u64) {
        let padrao = (self.con >> 1) & 3 == 1;
        let (h, l) = if padrao {
            (self.ss_hcnt, self.ss_lcnt)
        } else {
            (self.fs_hcnt, self.fs_lcnt)
        };
        let ps =
            |c: u32| (u64::from(c.max(1)) * 1_000_000_000_000 / u64::from(clk_sys.max(1))).max(1);
        (ps(h), ps(l))
    }

    /// Forma de onda de um byte (8 bits + ACK) a partir de `t` (SCL baixo). Devolve o fim.
    fn onda_byte(
        &self,
        t: u64,
        valor: u8,
        sda_ack: bool,
        clk_sys: u32,
        linhas: &mut Vec<Linha>,
    ) -> u64 {
        let (alto, baixo) = self.tempos_ps(clk_sys);
        let mut t = t;
        let mut l = |t: u64, papel: u8, nivel: bool| {
            linhas.push(Linha {
                tempo_ps: t,
                papel,
                nivel,
            })
        };
        for i in 0..9 {
            let nivel = if i < 8 {
                valor & (0x80 >> i) != 0
            } else {
                sda_ack
            };
            l(t, PAPEL_SDA, nivel);
            l(t + baixo, PAPEL_SCL, true);
            l(t + baixo + alto, PAPEL_SCL, false);
            t += baixo + alto;
        }
        t
    }

    /// Começa a próxima fase, se puder.
    fn proxima(
        &mut self,
        agora: u64,
        clk_sys: u32,
        dispositivo: &mut dyn FnMut(Pedido) -> Option<u8>,
        linhas: &mut Vec<Linha>,
    ) {
        if self.fase.is_some() || self.enable & 1 == 0 || self.enable & 4 != 0 {
            return;
        }
        let Some(&cmd) = self.tx.front() else {
            return;
        };
        let (alto, baixo) = self.tempos_ps(clk_sys);
        let leitura = cmd & CMD_LER != 0;
        let precisa_start = match self.conectado {
            None => true,
            Some(dir) => cmd & CMD_RESTART != 0 || dir != leitura,
        };
        if precisa_start {
            let endereco = (self.tar & 0x7f) as u8;
            let mut t = agora;
            let mut l = |t: u64, papel: u8, nivel: bool| {
                linhas.push(Linha {
                    tempo_ps: t,
                    papel,
                    nivel,
                })
            };
            if self.conectado.is_some() {
                // RESTART: solta SDA, sobe SCL
                l(t, PAPEL_SDA, true);
                l(t + baixo, PAPEL_SCL, true);
                t += baixo + alto;
            }
            l(t, PAPEL_SDA, false); // START: SDA desce com SCL alto
            l(t + alto, PAPEL_SCL, false);
            t += alto;
            let ack = dispositivo(Pedido::Iniciar { endereco, leitura })
                .map_or(self.presumir_ack, |a| a != 0);
            let fim = self.onda_byte(
                t,
                (endereco << 1) | u8::from(leitura),
                !ack,
                clk_sys,
                linhas,
            );
            self.pegajosos |= R_START_DET;
            self.fase = Some((fim, Fase::Endereco { leitura, ack }));
            return;
        }
        self.tx.pop_front();
        let stop = cmd & CMD_STOP != 0;
        if leitura {
            let valor = dispositivo(Pedido::Ler).unwrap_or(0xff);
            // nos 8 bits quem dirige SDA é a peça (o mestre solta); no 9º o mestre dá ACK,
            // menos no último byte (com STOP)
            let fim = self.onda_byte(agora, 0xff, stop, clk_sys, linhas);
            self.fase = Some((fim, Fase::Leitura { valor, stop }));
        } else {
            let valor = (cmd & 0xff) as u8;
            let ack = dispositivo(Pedido::Escrever(valor)).map_or(self.presumir_ack, |a| a != 0);
            let fim = self.onda_byte(agora, valor, !ack, clk_sys, linhas);
            self.fase = Some((fim, Fase::Escrita { ack, stop }));
        }
    }

    fn iniciar_stop(&mut self, t: u64, clk_sys: u32, linhas: &mut Vec<Linha>) {
        let (alto, baixo) = self.tempos_ps(clk_sys);
        linhas.push(Linha {
            tempo_ps: t,
            papel: PAPEL_SDA,
            nivel: false,
        });
        linhas.push(Linha {
            tempo_ps: t + baixo,
            papel: PAPEL_SCL,
            nivel: true,
        });
        linhas.push(Linha {
            tempo_ps: t + baixo + alto,
            papel: PAPEL_SDA,
            nivel: true,
        });
        self.fase = Some((t + baixo + alto, Fase::Stop));
    }

    fn abortar(&mut self, motivo: u32) {
        let descartados = self.tx.len() as u32;
        self.abrt_source = motivo | (descartados << 23);
        self.tx.clear();
        self.pegajosos |= R_TX_ABRT;
    }

    /// Termina fases cujo instante chegou e começa as seguintes.
    pub fn avancar(
        &mut self,
        agora: u64,
        clk_sys: u32,
        dispositivo: &mut dyn FnMut(Pedido) -> Option<u8>,
        linhas: &mut Vec<Linha>,
    ) -> bool {
        let mut mudou = false;
        while let Some((fim, fase)) = self.fase {
            if fim > agora {
                break;
            }
            mudou = true;
            self.fase = None;
            match fase {
                Fase::Endereco { leitura, ack } => {
                    if ack {
                        self.conectado = Some(leitura);
                    } else {
                        self.abortar(ABRT_7B_ADDR_NOACK);
                        self.conectado = Some(leitura);
                        self.iniciar_stop(fim, clk_sys, linhas);
                        continue;
                    }
                }
                Fase::Escrita { ack, stop } => {
                    if !ack {
                        self.abortar(ABRT_TXDATA_NOACK);
                        self.iniciar_stop(fim, clk_sys, linhas);
                        continue;
                    }
                    if stop {
                        self.iniciar_stop(fim, clk_sys, linhas);
                        continue;
                    }
                }
                Fase::Leitura { valor, stop } => {
                    if self.rx.len() < 16 {
                        self.rx.push_back(valor);
                    } else {
                        self.pegajosos |= R_RX_OVER;
                    }
                    if stop {
                        self.iniciar_stop(fim, clk_sys, linhas);
                        continue;
                    }
                }
                Fase::Stop => {
                    self.conectado = None;
                    self.pegajosos |= R_STOP_DET;
                    dispositivo(Pedido::Parar);
                    if self.enable & 2 != 0 {
                        self.enable &= !2;
                    }
                }
            }
            self.proxima(fim, clk_sys, dispositivo, linhas);
        }
        mudou
    }

    pub fn ler(&mut self, off: u32) -> u32 {
        let limpa = |s: &mut Self, m: u32| {
            let tinha = s.pegajosos & m != 0;
            s.pegajosos &= !m;
            u32::from(tinha)
        };
        match off {
            0x00 => self.con,
            0x04 => self.tar,
            0x08 => 0x55,
            0x10 => match self.rx.pop_front() {
                Some(v) => u32::from(v),
                None => {
                    self.pegajosos |= R_RX_UNDER;
                    0
                }
            },
            0x14 => self.ss_hcnt,
            0x18 => self.ss_lcnt,
            0x1c => self.fs_hcnt,
            0x20 => self.fs_lcnt,
            0x2c => self.raw() & self.intr_mask,
            0x30 => self.intr_mask,
            0x34 => self.raw(),
            0x38 => self.rx_tl,
            0x3c => self.tx_tl,
            0x40 => {
                let r = u32::from(self.raw() & 0x3eff != 0);
                self.pegajosos = 0;
                self.abrt_source = 0;
                r
            }
            0x44 => limpa(self, R_RX_UNDER),
            0x48 => limpa(self, R_RX_OVER),
            0x4c => limpa(self, R_TX_OVER),
            0x54 => {
                self.abrt_source = 0;
                limpa(self, R_TX_ABRT)
            }
            0x5c => u32::from(self.fase.is_some()),
            0x60 => limpa(self, R_STOP_DET),
            0x64 => limpa(self, R_START_DET),
            0x6c => self.enable,
            0x70 => {
                let ativo = self.fase.is_some() || self.conectado.is_some();
                u32::from(ativo)
                    | (u32::from(self.tx.len() < 16) << 1)
                    | (u32::from(self.tx.is_empty()) << 2)
                    | (u32::from(!self.rx.is_empty()) << 3)
                    | (u32::from(self.rx.len() >= 16) << 4)
                    | (u32::from(ativo) << 5)
            }
            0x74 => self.tx.len() as u32,
            0x78 => self.rx.len() as u32,
            0x7c => self.sda_hold,
            0x80 => self.abrt_source,
            0x88 => self.dma_cr,
            0x8c => self.dma_tdlr,
            0x90 => self.dma_rdlr,
            0x94 => self.sda_setup,
            0x9c => self.enable & 1,
            0xa0 => self.spklen,
            0xf4 => 0x00ff_ffef & 0x000f_0fef,
            0xf8 => 0x3230_312a,
            0xfc => 0x4457_0140,
            _ => 0,
        }
    }

    pub fn escrever(
        &mut self,
        off: u32,
        v: u32,
        agora: u64,
        clk_sys: u32,
        dispositivo: &mut dyn FnMut(Pedido) -> Option<u8>,
        linhas: &mut Vec<Linha>,
    ) {
        match off {
            0x00 => self.con = v & 0x7ff,
            0x04 => self.tar = v & 0xfff,
            0x10 => {
                if self.tx.len() < 16 {
                    self.tx.push_back(v & 0x7ff);
                } else {
                    self.pegajosos |= R_TX_OVER;
                }
            }
            0x14 => self.ss_hcnt = v & 0xffff,
            0x18 => self.ss_lcnt = v & 0xffff,
            0x1c => self.fs_hcnt = v & 0xffff,
            0x20 => self.fs_lcnt = v & 0xffff,
            0x30 => self.intr_mask = v & 0x1fff,
            0x38 => self.rx_tl = v & 0xff,
            0x3c => self.tx_tl = v & 0xff,
            0x6c => {
                self.enable = v & 7;
                if v & 1 == 0 {
                    self.tx.clear();
                    self.rx.clear();
                }
            }
            0x7c => self.sda_hold = v,
            0x88 => self.dma_cr = v & 3,
            0x8c => self.dma_tdlr = v & 0xf,
            0x90 => self.dma_rdlr = v & 0xf,
            0x94 => self.sda_setup = v & 0xff,
            0xa0 => self.spklen = v & 0xff,
            _ => {}
        }
        self.proxima(agora, clk_sys, dispositivo, linhas);
    }
}
