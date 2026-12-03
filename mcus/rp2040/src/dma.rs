//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/dma.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! DMA básico: 12 canais, os 4 apelidos de registradores (com e sem gatilho), tamanhos de 8, 16
//! e 32 bits, incremento de leitura e escrita, anel (RING), troca de bytes (BSWAP), encadeamento
//! (CHAIN_TO), IRQ_QUIET, interrupções DMA_IRQ_0 e 1, MULTI_CHAN_TRIGGER e CHAN_ABORT.
//! Ritmo pelo DREQ do periférico (nível, como o rp2040js) ou permanente (0x3f).
//!
//! As transferências em si ficam no barramento (`Barramento::servir_dma`), que tem acesso à
//! memória. Faltam: sniffer (CRC), timers de ritmo (TREQ 0x3b a 0x3e: tratados como
//! permanentes) e a prioridade alta.

const BUSY: u32 = 1 << 24;
const EN: u32 = 1;
const IRQ_QUIET: u32 = 1 << 21;
const ESCRITA_CTRL: u32 = 0x00ff_ffff;
const W1C_CTRL: u32 = (1 << 30) | (1 << 29);

/// DREQ permanente (sem ritmo).
pub const TREQ_PERMANENTE: u32 = 0x3f;

#[derive(Debug, Clone, Default)]
pub struct Canal {
    pub ctrl: u32,
    pub leitura: u32,
    pub escrita: u32,
    pub contagem: u32,
    pub recarga: u32,
}

impl Canal {
    pub fn ocupado(&self) -> bool {
        self.ctrl & EN != 0 && self.ctrl & BUSY != 0
    }
    pub fn treq(&self) -> u32 {
        (self.ctrl >> 15) & 0x3f
    }
    pub fn encadear(&self) -> usize {
        ((self.ctrl >> 11) & 0xf) as usize
    }
    /// Tamanho de cada transferência em bytes.
    pub fn tamanho(&self) -> u32 {
        match (self.ctrl >> 2) & 3 {
            1 => 2,
            2 => 4,
            _ => 1,
        }
    }
    pub fn bswap(&self) -> bool {
        self.ctrl & (1 << 22) != 0
    }
    fn mascara_anel(&self) -> u32 {
        match (self.ctrl >> 6) & 0xf {
            0 => 0,
            n => (1 << n) - 1,
        }
    }

    /// Avança os endereços depois de uma transferência.
    pub fn avancar_enderecos(&mut self) {
        let t = self.tamanho();
        let anel = self.mascara_anel();
        let anel_na_escrita = self.ctrl & (1 << 10) != 0;
        let somar = |a: u32, com_anel: bool| {
            if com_anel && anel != 0 {
                (a & !anel) | (a.wrapping_add(t) & anel)
            } else {
                a.wrapping_add(t)
            }
        };
        if self.ctrl & (1 << 4) != 0 {
            self.leitura = somar(self.leitura, !anel_na_escrita);
        }
        if self.ctrl & (1 << 5) != 0 {
            self.escrita = somar(self.escrita, anel_na_escrita);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Dma {
    pub canais: [Canal; 12],
    pub intr: u32,
    inte0: u32,
    intf0: u32,
    inte1: u32,
    intf1: u32,
    timers: [u32; 4],
}

impl Default for Dma {
    fn default() -> Self {
        Self::novo()
    }
}

impl Dma {
    pub fn novo() -> Self {
        let mut d = Dma {
            canais: Default::default(),
            intr: 0,
            inte0: 0,
            intf0: 0,
            inte1: 0,
            intf1: 0,
            timers: [0; 4],
        };
        for (i, c) in d.canais.iter_mut().enumerate() {
            // CHAIN_TO = o próprio canal (sem encadear)
            c.ctrl = (i as u32) << 11;
        }
        d
    }

    pub fn irqs(&self) -> (bool, bool) {
        (
            (self.intr & self.inte0) | self.intf0 != 0,
            (self.intr & self.inte1) | self.intf1 != 0,
        )
    }

    pub fn algum_ocupado(&self) -> bool {
        self.canais.iter().any(Canal::ocupado)
    }

    /// Dispara o canal `i` (gatilho).
    pub fn iniciar(&mut self, i: usize) {
        let c = &mut self.canais[i];
        if c.ctrl & EN == 0 || c.ctrl & BUSY != 0 {
            return;
        }
        c.contagem = c.recarga;
        if c.contagem > 0 {
            c.ctrl |= BUSY;
        } else {
            self.terminar(i);
        }
    }

    /// O canal `i` acabou a sequência: interrupção e encadeamento.
    pub fn terminar(&mut self, i: usize) {
        let c = &mut self.canais[i];
        c.ctrl &= !BUSY;
        if c.ctrl & IRQ_QUIET == 0 {
            self.intr |= 1 << i;
        }
        let prox = c.encadear();
        if prox != i && prox < 12 {
            self.iniciar(prox);
        }
    }

    pub fn ler(&self, off: u32) -> u32 {
        if off < 0x300 {
            let c = &self.canais[(off >> 6) as usize];
            return match off & 0x3f {
                0x00 | 0x14 | 0x28 | 0x3c => c.leitura,
                0x04 | 0x18 | 0x2c | 0x34 => c.escrita,
                0x08 | 0x1c | 0x24 | 0x38 => c.contagem,
                _ => c.ctrl,
            };
        }
        if (0x800..0x800 + 12 * 0x40).contains(&off) {
            let c = &self.canais[((off - 0x800) >> 6) as usize];
            return if off & 0x3f == 4 { c.recarga } else { 0 };
        }
        match off {
            0x400 => self.intr,
            0x404 => self.inte0,
            0x408 => self.intf0,
            0x40c => (self.intr & self.inte0) | self.intf0,
            0x414 => self.inte1,
            0x418 => self.intf1,
            0x41c => (self.intr & self.inte1) | self.intf1,
            0x420..=0x42c => self.timers[((off - 0x420) >> 2) as usize],
            0x448 => 12,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32, bruto: u32) {
        if off < 0x300 {
            let i = (off >> 6) as usize;
            let reg = off & 0x3f;
            let c = &mut self.canais[i];
            match reg {
                0x00 | 0x14 | 0x28 | 0x3c => c.leitura = v,
                0x04 | 0x18 | 0x2c | 0x34 => c.escrita = v,
                0x08 | 0x1c | 0x24 | 0x38 => c.recarga = v,
                _ => {
                    c.ctrl = (c.ctrl & !ESCRITA_CTRL) | (v & ESCRITA_CTRL);
                    c.ctrl &= !(bruto & W1C_CTRL);
                    if v & EN == 0 {
                        c.ctrl &= !BUSY;
                    }
                }
            }
            let gatilho = matches!(reg, 0x0c | 0x1c | 0x2c | 0x3c);
            if gatilho {
                if v != 0 {
                    self.iniciar(i);
                } else if self.canais[i].ctrl & IRQ_QUIET != 0 {
                    // gatilho nulo com IRQ_QUIET: fim de uma cadeia
                    self.intr |= 1 << i;
                }
            }
            return;
        }
        match off {
            0x400 | 0x40c | 0x41c => self.intr &= !bruto,
            0x404 => self.inte0 = v & 0xffff,
            0x408 => self.intf0 = v & 0xffff,
            0x414 => self.inte1 = v & 0xffff,
            0x418 => self.intf1 = v & 0xffff,
            0x420..=0x42c => self.timers[((off - 0x420) >> 2) as usize] = v,
            0x430 => {
                for i in 0..12 {
                    if v & (1 << i) != 0 {
                        self.iniciar(i);
                    }
                }
            }
            0x444 => {
                for i in 0..12 {
                    if v & (1 << i) != 0 {
                        self.canais[i].ctrl &= !BUSY;
                    }
                }
            }
            _ => {}
        }
    }
}
