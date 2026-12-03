//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/clocks.ts`, `xosc.ts` e
//! `pll.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! Árvore de clocks mínima: XOSC, PLL_SYS/PLL_USB e CLOCKS. Calcula `clk_sys` e `clk_peri`
//! para o resto do simulador. Os osciladores ficam estáveis na hora (sem tempo de partida).

pub const FREQ_XOSC: f64 = 12_000_000.0;
pub const FREQ_ROSC: f64 = 6_500_000.0;

fn divisor_clock(div: u32) -> f64 {
    let inteiro = div >> 8;
    if inteiro != 0 {
        f64::from(inteiro) + f64::from(div & 0xff) / 256.0
    } else {
        65536.0
    }
}

/// PLL: `f = (xosc / REFDIV * FBDIV) / (POSTDIV1 * POSTDIV2)`. Sempre travada.
#[derive(Debug, Clone)]
pub struct Pll {
    cs: u32,
    pwr: u32,
    fbdiv: u32,
    prim: u32,
}

impl Default for Pll {
    fn default() -> Self {
        Pll {
            cs: 1,
            pwr: 0x2d,
            fbdiv: 0,
            prim: 0x77000,
        }
    }
}

impl Pll {
    pub fn frequencia(&self) -> f64 {
        let ref_div = (self.cs & 0x3f).max(1);
        let ref_freq = FREQ_XOSC / f64::from(ref_div);
        if self.cs & (1 << 8) != 0 {
            return ref_freq;
        }
        let p1 = ((self.prim >> 16) & 7).max(1);
        let p2 = ((self.prim >> 12) & 7).max(1);
        ref_freq * f64::from(self.fbdiv & 0xfff) / f64::from(p1 * p2)
    }

    pub fn ler(&self, off: u32) -> u32 {
        match off {
            0x0 => self.cs | (1 << 31),
            0x4 => self.pwr,
            0x8 => self.fbdiv,
            0xc => self.prim,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32) {
        match off {
            0x0 => self.cs = v,
            0x4 => self.pwr = v,
            0x8 => self.fbdiv = v,
            0xc => self.prim = v,
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Xosc {
    ctrl: u32,
    status: u32,
    dormente: u32,
    startup: u32,
    contagem: u32,
    habilitado: bool,
    estavel: bool,
    em_dormencia: bool,
}

impl Xosc {
    pub fn ler(&self, off: u32) -> u32 {
        match off {
            0x00 => self.ctrl,
            0x04 => {
                self.status
                    | (if self.estavel { 1 << 31 } else { 0 })
                    | (if self.habilitado { 1 << 12 } else { 0 })
            }
            0x08 => self.dormente,
            0x0c => self.startup,
            0x1c => self.contagem,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32) {
        match off {
            0x00 => {
                self.ctrl = v;
                match (v & 0x00ff_f000) >> 12 {
                    0xfab => {
                        if !self.em_dormencia {
                            self.habilitado = true;
                            self.estavel = true;
                        }
                    }
                    0xd1e => {
                        self.habilitado = false;
                        self.estavel = false;
                    }
                    0 => {}
                    _ => self.status |= 1 << 24, // BADWRITE
                }
            }
            0x04 => {
                if v & (1 << 24) != 0 {
                    self.status &= !(1 << 24);
                }
            }
            0x08 => {
                if v == 0x636f_6d61 {
                    self.em_dormencia = true;
                    self.estavel = false;
                } else if v == 0x7761_6b65 {
                    self.em_dormencia = false;
                    if self.habilitado {
                        self.estavel = true;
                    }
                }
                self.dormente = v;
            }
            0x0c => self.startup = v & 0x0010_3fff,
            0x1c => self.contagem = v & 0xff,
            _ => {}
        }
    }
}

/// Bloco CLOCKS.
#[derive(Debug, Clone)]
pub struct Clocks {
    gpout_ctrl: [u32; 4],
    gpout_div: [u32; 4],
    pub ref_ctrl: u32,
    ref_div: u32,
    pub sys_ctrl: u32,
    pub sys_div: u32,
    pub peri_ctrl: u32,
    peri_div: u32,
    usb_ctrl: u32,
    usb_div: u32,
    adc_ctrl: u32,
    adc_div: u32,
    rtc_ctrl: u32,
    rtc_div: u32,
}

impl Default for Clocks {
    fn default() -> Self {
        Clocks {
            gpout_ctrl: [0; 4],
            gpout_div: [0x100; 4],
            ref_ctrl: 0,
            ref_div: 0x100,
            sys_ctrl: 0,
            sys_div: 0x100,
            peri_ctrl: 0,
            peri_div: 0x100,
            usb_ctrl: 0,
            usb_div: 0x100,
            adc_ctrl: 0,
            adc_div: 0x100,
            rtc_ctrl: 0,
            rtc_div: 0x100,
        }
    }
}

impl Clocks {
    fn freq_fonte_ref(&self, pll_usb: &Pll) -> f64 {
        match self.ref_ctrl & 3 {
            0 => FREQ_ROSC,
            2 => FREQ_XOSC,
            1 if (self.ref_ctrl >> 5) & 3 == 0 => pll_usb.frequencia(),
            _ => 0.0,
        }
    }

    pub fn freq_ref(&self, pll_usb: &Pll) -> f64 {
        self.freq_fonte_ref(pll_usb) / divisor_clock(self.ref_div & 0x300)
    }

    /// `clk_sys` em Hz; 0 se a fonte não é modelada.
    pub fn freq_sys(&self, pll_sys: &Pll, pll_usb: &Pll) -> f64 {
        let fonte = if self.sys_ctrl & 1 == 0 {
            self.freq_ref(pll_usb)
        } else {
            match (self.sys_ctrl >> 5) & 7 {
                0 => pll_sys.frequencia(),
                1 => pll_usb.frequencia(),
                2 => FREQ_ROSC,
                3 => FREQ_XOSC,
                _ => 0.0,
            }
        };
        fonte / divisor_clock(self.sys_div)
    }

    /// `clk_peri` em Hz; 0 se parado ou de fonte não modelada.
    pub fn freq_peri(&self, pll_sys: &Pll, pll_usb: &Pll) -> f64 {
        if self.peri_ctrl & (1 << 11) == 0 || self.peri_ctrl & (1 << 10) != 0 {
            return 0.0;
        }
        match (self.peri_ctrl >> 5) & 7 {
            0 => self.freq_sys(pll_sys, pll_usb),
            1 => pll_sys.frequencia(),
            2 => pll_usb.frequencia(),
            3 => FREQ_ROSC,
            4 => FREQ_XOSC,
            _ => 0.0,
        }
    }

    pub fn ler(&self, off: u32) -> u32 {
        match off {
            0x00 | 0x0c | 0x18 | 0x24 => {
                self.gpout_ctrl[(off / 0x0c) as usize] & 0b1_0011_0001_1101_1110_0000
            }
            0x04 | 0x10 | 0x1c | 0x28 => self.gpout_div[(off / 0x0c) as usize],
            0x08 | 0x14 | 0x20 | 0x2c => 1,
            0x30 => self.ref_ctrl & 0b0_0110_0011,
            0x34 => self.ref_div & 0x300,
            0x38 => 1 << (self.ref_ctrl & 3),
            0x3c => self.sys_ctrl & 0b1110_0001,
            0x40 => self.sys_div,
            0x44 => 1 << (self.sys_ctrl & 1),
            0x48 => self.peri_ctrl & 0b1100_1110_0000,
            0x4c => self.peri_div,
            0x50 | 0x5c | 0x68 | 0x74 => 1,
            0x54 => self.usb_ctrl & 0b1_0011_0000_1100_1110_0000,
            0x58 => self.usb_div,
            0x60 => self.adc_ctrl & 0b1_0011_0000_1100_1110_0000,
            0x64 => self.adc_div & 0x300,
            0x6c => self.rtc_ctrl & 0b1_0011_0000_1100_1110_0000,
            0x70 => self.rtc_div,
            0x78 => 0xff,
            0x7c => 0,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32) {
        match off {
            0x00 | 0x0c | 0x18 | 0x24 => self.gpout_ctrl[(off / 0x0c) as usize] = v,
            0x04 | 0x10 | 0x1c | 0x28 => self.gpout_div[(off / 0x0c) as usize] = v,
            0x30 => self.ref_ctrl = v,
            0x34 => self.ref_div = v,
            0x3c => self.sys_ctrl = v,
            0x40 => self.sys_div = v,
            0x48 => self.peri_ctrl = v,
            0x4c => self.peri_div = v,
            0x54 => self.usb_ctrl = v,
            0x58 => self.usb_div = v,
            0x60 => self.adc_ctrl = v,
            0x64 => self.adc_div = v,
            0x6c => self.rtc_ctrl = v,
            0x70 => self.rtc_div = v,
            _ => {}
        }
    }
}
