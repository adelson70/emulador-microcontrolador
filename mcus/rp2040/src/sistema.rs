//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `reset.ts`, `psm.ts`, `watchdog.ts`, `ssi.ts`,
//! `sysinfo.ts`, `syscfg.ts`, `tbman.ts`, `busctrl.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! Periféricos de sistema pequenos.

pub const MASCARA_RESETS: u32 = 0x01ff_ffff;

/// Bits do registrador RESETS.
pub mod bit_reset {
    pub const ADC: u32 = 1;
    pub const DMA: u32 = 1 << 2;
    pub const I2C0: u32 = 1 << 3;
    pub const IO_BANK0: u32 = 1 << 5;
    pub const PIO0: u32 = 1 << 10;
    pub const PWM: u32 = 1 << 14;
    pub const RTC: u32 = 1 << 15;
    pub const SPI0: u32 = 1 << 16;
    pub const PADS_BANK0: u32 = 1 << 8;
    pub const UART0: u32 = 1 << 22;
    pub const UART1: u32 = 1 << 23;
}

#[derive(Debug, Clone, Default)]
pub struct Resets {
    reset: u32,
    wdsel: u32,
}

impl Resets {
    pub fn ler(&self, off: u32) -> u32 {
        match off {
            0 => self.reset,
            4 => self.wdsel,
            // pronto = fora de reset
            8 => !self.reset & MASCARA_RESETS,
            _ => 0,
        }
    }

    /// Devolve os blocos que acabaram de entrar em reset.
    pub fn escrever(&mut self, off: u32, v: u32) -> u32 {
        match off {
            0 => {
                let novo = v & MASCARA_RESETS;
                let subiu = novo & !self.reset;
                self.reset = novo;
                subiu
            }
            4 => {
                self.wdsel = v & MASCARA_RESETS;
                0
            }
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Psm {
    frce_on: u32,
    frce_off: u32,
    wdsel: u32,
}

impl Psm {
    const MASCARA: u32 = 0x0001_ffff;

    pub fn ler(&self, off: u32) -> u32 {
        match off {
            0 => self.frce_on,
            4 => self.frce_off,
            8 => self.wdsel,
            0xc => (Self::MASCARA & !self.frce_off) | (self.frce_on & self.frce_off),
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32) {
        match off {
            0 => self.frce_on = v & Self::MASCARA,
            4 => self.frce_off = v & Self::MASCARA,
            8 => self.wdsel = v & Self::MASCARA,
            _ => {}
        }
    }
}

/// Por que o watchdog reiniciou o chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoReset {
    Watchdog,
}

/// Watchdog: contagem regressiva em passos de 0,5 µs (o erro RP2040-E1 desconta duas vezes por
/// tique). Ao zerar, pede reset ao simulador.
#[derive(Debug, Clone)]
pub struct Watchdog {
    pub scratch: [u32; 8],
    habilitado: bool,
    carga: u32,
    /// Instante (ps) em que o contador chega a zero, se estiver correndo.
    zera_em_ps: Option<u64>,
    pub(crate) motivo: u32,
    tick: u32,
}

impl Default for Watchdog {
    fn default() -> Self {
        Watchdog {
            scratch: [0; 8],
            habilitado: false,
            carga: 0,
            zera_em_ps: None,
            motivo: 0,
            tick: 0x200 | (1 << 10), // ENABLE | RUNNING
        }
    }
}

const PS_POR_CONTAGEM: u64 = 500_000;

impl Watchdog {
    pub fn ler(&self, off: u32, tempo_ps: u64) -> u32 {
        match off {
            0 => {
                let restante = match self.zera_em_ps {
                    Some(z) if self.habilitado => {
                        (z.saturating_sub(tempo_ps) / PS_POR_CONTAGEM) as u32
                    }
                    _ => self.carga,
                };
                (u32::from(self.habilitado) << 30) | (7 << 24) | (restante & 0xff_ffff)
            }
            4 => 0,
            8 => self.motivo,
            0xc..=0x28 => self.scratch[((off - 0xc) >> 2) as usize],
            0x2c => self.tick,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32, tempo_ps: u64) -> Option<MotivoReset> {
        match off {
            0 => {
                if v & (1 << 31) != 0 {
                    self.motivo = 2;
                    return Some(MotivoReset::Watchdog);
                }
                let antes = self.habilitado;
                self.habilitado = v & (1 << 30) != 0;
                if self.habilitado && !antes {
                    self.zera_em_ps = Some(tempo_ps + u64::from(self.carga) * PS_POR_CONTAGEM);
                } else if !self.habilitado {
                    self.zera_em_ps = None;
                }
            }
            4 => {
                self.carga = v & 0xff_ffff;
                if self.habilitado {
                    self.zera_em_ps = Some(tempo_ps + u64::from(self.carga) * PS_POR_CONTAGEM);
                }
            }
            0xc..=0x28 => self.scratch[((off - 0xc) >> 2) as usize] = v,
            0x2c => self.tick = v & 0x200 | if v & 0x200 != 0 { 1 << 10 } else { 0 },
            _ => {}
        }
        None
    }

    pub fn avancar(&mut self, tempo_ps: u64) -> Option<MotivoReset> {
        if let (true, Some(z)) = (self.habilitado, self.zera_em_ps) {
            if tempo_ps >= z {
                self.motivo = 1;
                self.zera_em_ps = None;
                return Some(MotivoReset::Watchdog);
            }
        }
        None
    }

    pub fn proximo_ps(&self) -> Option<u64> {
        if self.habilitado {
            self.zera_em_ps
        } else {
            None
        }
    }
}

/// XIP_SSI. A leitura XIP vem direto da memória; as transferências pelo `DR` (o que a bootrom
/// faz para ler o boot2 do flash e o boot2 faz para configurar o chip) vão para um flash SPI
/// mínimo: cada byte enviado devolve um byte na FIFO de recepção. Comandos entendidos: `03h`
/// e `0Bh` (ler), `05h`/`35h` (status: livre, QE ligado), `9Fh` (JEDEC, W25Q16). O resto
/// devolve 0. O comando recomeça quando o CS muda (sobreposição em `IO_QSPI`) ou o SSI é
/// desligado. Código nosso.
#[derive(Debug, Clone, Default)]
pub struct Ssi {
    ctrlr0: u32,
    ctrlr1: u32,
    ssienr: u32,
    baudr: u32,
    rx_sample_dly: u32,
    spi_ctrlr0: u32,
    txd_drive_edge: u32,
    rx: std::collections::VecDeque<u8>,
    /// Primeiros bytes do comando em curso e quantos já vieram.
    comando: [u8; 5],
    bytes_comando: u32,
}

/// Profundidade da FIFO de recepção do SSI.
const SSI_FIFO: usize = 16;

impl Ssi {
    pub fn ler(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.ctrlr0,
            0x04 => self.ctrlr1,
            0x08 => self.ssienr,
            0x14 => self.baudr,
            0x20 => 0,
            0x24 => self.rx.len() as u32,
            // TFE | TFNF | RFNE
            0x28 => 0b0110 | (u32::from(!self.rx.is_empty()) << 3),
            0x58 => 0x5153_5049,
            0x5c => 0x3430_312a,
            0x60..=0x9c => self.rx.pop_front().map_or(0, u32::from),
            0xf0 => self.rx_sample_dly,
            0xf4 => self.spi_ctrlr0,
            0xf8 => self.txd_drive_edge,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32, flash: &[u8]) {
        match off {
            0x00 => self.ctrlr0 = v,
            0x04 => self.ctrlr1 = v,
            0x08 => {
                self.ssienr = v;
                if v & 1 == 0 {
                    self.rx.clear();
                    self.cs_mudou();
                }
            }
            0x14 => self.baudr = v,
            0xf0 => self.rx_sample_dly = v & 0xff,
            0xf4 => self.spi_ctrlr0 = v,
            0xf8 => self.txd_drive_edge = v & 0xff,
            0x60..=0x9c => {
                let r = self.trocar(v as u8, flash);
                if self.rx.len() < SSI_FIFO {
                    self.rx.push_back(r);
                }
            }
            _ => {}
        }
    }

    /// O CS do flash mudou: o próximo byte é um comando novo.
    pub fn cs_mudou(&mut self) {
        self.bytes_comando = 0;
    }

    /// Um byte vai para o flash; devolve o que o flash responde no mesmo quadro.
    fn trocar(&mut self, b: u8, flash: &[u8]) -> u8 {
        let k = self.bytes_comando as usize;
        if let Some(c) = self.comando.get_mut(k) {
            *c = b;
        }
        self.bytes_comando = self.bytes_comando.saturating_add(1);
        if k == 0 {
            return 0;
        }
        let endereco = |c: &[u8; 5], primeiro_dado: usize| {
            let base = (usize::from(c[1]) << 16) | (usize::from(c[2]) << 8) | usize::from(c[3]);
            base + (k - primeiro_dado)
        };
        match self.comando[0] {
            0x03 if k >= 4 => flash
                .get(endereco(&self.comando, 4) % flash.len().max(1))
                .copied()
                .unwrap_or(0xff),
            0x0b if k >= 5 => flash
                .get(endereco(&self.comando, 5) % flash.len().max(1))
                .copied()
                .unwrap_or(0xff),
            0x35 => 0x02,
            0x9f => [0xef, 0x40, 0x15][(k - 1) % 3],
            _ => 0,
        }
    }
}

/// ROSC mínimo: estável e ligado, bit aleatório fixo.
pub fn ler_rosc(off: u32) -> u32 {
    match off {
        0x18 => (1 << 31) | (1 << 12), // STATUS: STABLE | ENABLED
        _ => 0,
    }
}
