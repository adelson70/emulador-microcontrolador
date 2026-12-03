//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/sio.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! SIO: GPIO rápido, divisor por hardware, spinlocks e interpoladores. Só o núcleo 0 existe;
//! o FIFO entre núcleos aparece sempre vazio (segundo núcleo é pendente).

use crate::interpolador::Interpolador;

pub const MASCARA_GPIO: u32 = 0x3fff_ffff;

#[derive(Debug, Clone)]
pub struct Sio {
    pub gpio_saida: u32,
    pub gpio_oe: u32,
    pub qspi_saida: u32,
    pub qspi_oe: u32,
    dividendo: u32,
    divisor: u32,
    quociente: u32,
    resto: u32,
    csr_div: u32,
    spinlocks: u32,
    pub interp: [Interpolador; 2],
    /// Ciclos extras que a última operação custou (o divisor leva 8).
    pub ciclos_extra: u32,
}

impl Default for Sio {
    fn default() -> Self {
        Self::novo()
    }
}

impl Sio {
    pub fn novo() -> Self {
        Sio {
            gpio_saida: 0,
            gpio_oe: 0,
            qspi_saida: 0,
            qspi_oe: 0,
            dividendo: 0,
            divisor: 1,
            quociente: 0,
            resto: 0,
            csr_div: 0,
            spinlocks: 0,
            interp: [Interpolador::novo(0), Interpolador::novo(1)],
            ciclos_extra: 0,
        }
    }

    fn atualizar_divisor(&mut self, com_sinal: bool) {
        if self.divisor == 0 {
            // divisão por zero: quociente -1 (ou 1 se dividendo negativo com sinal)
            self.quociente = if com_sinal && (self.dividendo as i32) < 0 {
                1
            } else {
                0xffff_ffff
            };
            self.resto = self.dividendo;
        } else if com_sinal {
            let (a, b) = (self.dividendo as i32, self.divisor as i32);
            self.quociente = a.wrapping_div(b) as u32;
            self.resto = a.wrapping_rem(b) as u32;
        } else {
            self.quociente = self.dividendo / self.divisor;
            self.resto = self.dividendo % self.divisor;
        }
        self.csr_div = 0b11;
        self.ciclos_extra += 8;
    }

    /// `qspi_entrada` e `gpio_entrada` vêm do banco de pinos.
    pub fn ler(&mut self, off: u32, gpio_entrada: u32, qspi_entrada: u32) -> u32 {
        if (0x100..=0x17c).contains(&off) {
            let bit = 1u32 << ((off - 0x100) / 4);
            if self.spinlocks & bit != 0 {
                return 0;
            }
            self.spinlocks |= bit;
            return bit;
        }
        match off {
            0x000 => 0, // CPUID: sempre o núcleo 0
            0x004 => gpio_entrada,
            0x008 => qspi_entrada,
            0x010 => self.gpio_saida,
            0x020 => self.gpio_oe,
            0x030 => self.qspi_saida,
            0x040 => self.qspi_oe,
            0x014 | 0x018 | 0x01c | 0x024 | 0x028 | 0x02c | 0x034 | 0x038 | 0x03c | 0x044
            | 0x048 | 0x04c => 0,
            // FIFO entre núcleos: vazio e pronto para escrita
            0x050 => 0b10,
            0x054 | 0x058 => 0,
            0x05c => self.spinlocks,
            0x060 | 0x068 => self.dividendo,
            0x064 | 0x06c => self.divisor,
            0x070 => {
                self.csr_div &= !0b10;
                self.quociente
            }
            0x074 => self.resto,
            0x078 => self.csr_div,
            0x080..=0x0fc => self.ler_interpolador(off),
            _ => 0xffff_ffff,
        }
    }

    fn ler_interpolador(&mut self, off: u32) -> u32 {
        let i = ((off - 0x80) / 0x40) as usize;
        let reg = (off - 0x80) % 0x40;
        let ip = &mut self.interp[i];
        match reg {
            0x00 => ip.accum0,
            0x04 => ip.accum1,
            0x08 => ip.base0,
            0x0c => ip.base1,
            0x10 => ip.base2,
            0x14 => {
                let v = ip.resultado0;
                ip.gravar_de_volta();
                v
            }
            0x18 => {
                let v = ip.resultado1;
                ip.gravar_de_volta();
                v
            }
            0x1c => {
                let v = ip.resultado2;
                ip.gravar_de_volta();
                v
            }
            0x20 => ip.resultado0,
            0x24 => ip.resultado1,
            0x28 => ip.resultado2,
            0x2c => ip.ctrl0,
            0x30 => ip.ctrl1,
            0x34 => ip.resultado_sm0,
            0x38 => ip.resultado_sm1,
            _ => 0xffff_ffff,
        }
    }

    /// Devolve a máscara dos pinos GPIO cuja saída ou OE mudou.
    pub fn escrever(&mut self, off: u32, v: u32) -> u32 {
        if (0x100..=0x17c).contains(&off) {
            self.spinlocks &= !(1 << ((off - 0x100) / 4));
            return 0;
        }
        let (saida_antes, oe_antes) = (self.gpio_saida, self.gpio_oe);
        match off {
            0x010 => self.gpio_saida = v & MASCARA_GPIO,
            0x014 => self.gpio_saida |= v & MASCARA_GPIO,
            0x018 => self.gpio_saida &= !v,
            0x01c => self.gpio_saida ^= v & MASCARA_GPIO,
            0x020 => self.gpio_oe = v & MASCARA_GPIO,
            0x024 => self.gpio_oe |= v & MASCARA_GPIO,
            0x028 => self.gpio_oe &= !v,
            0x02c => self.gpio_oe ^= v & MASCARA_GPIO,
            0x030 => self.qspi_saida = v & MASCARA_GPIO,
            0x034 => self.qspi_saida |= v & MASCARA_GPIO,
            0x038 => self.qspi_saida &= !v,
            0x03c => self.qspi_saida ^= v & MASCARA_GPIO,
            0x040 => self.qspi_oe = v & MASCARA_GPIO,
            0x044 => self.qspi_oe |= v & MASCARA_GPIO,
            0x048 => self.qspi_oe &= !v,
            0x04c => self.qspi_oe ^= v & MASCARA_GPIO,
            0x050..=0x058 => {} // FIFO entre núcleos: escrita descartada
            0x060 => {
                self.dividendo = v;
                self.atualizar_divisor(false);
            }
            0x068 => {
                self.dividendo = v;
                self.atualizar_divisor(true);
            }
            0x064 => {
                self.divisor = v;
                self.atualizar_divisor(false);
            }
            0x06c => {
                self.divisor = v;
                self.atualizar_divisor(true);
            }
            0x070 => {
                self.quociente = v;
                self.csr_div = 0b11;
            }
            0x074 => {
                self.resto = v;
                self.csr_div = 0b11;
            }
            0x080..=0x0fc => self.escrever_interpolador(off, v),
            _ => {}
        }
        (self.gpio_saida ^ saida_antes) | (self.gpio_oe ^ oe_antes)
    }

    fn escrever_interpolador(&mut self, off: u32, v: u32) {
        let i = ((off - 0x80) / 0x40) as usize;
        let reg = (off - 0x80) % 0x40;
        let ip = &mut self.interp[i];
        match reg {
            0x00 => ip.accum0 = v,
            0x04 => ip.accum1 = v,
            0x08 => ip.base0 = v,
            0x0c => ip.base1 = v,
            0x10 => ip.base2 = v,
            0x2c => ip.ctrl0 = v,
            0x30 => ip.ctrl1 = v,
            0x34 => ip.accum0 = ip.accum0.wrapping_add(v),
            0x38 => ip.accum1 = ip.accum1.wrapping_add(v),
            0x3c => {
                ip.definir_base01(v);
                return;
            }
            _ => return,
        }
        ip.atualizar();
    }
}
