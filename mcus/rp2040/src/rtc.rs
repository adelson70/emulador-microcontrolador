//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/rtc.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! RTC: data e hora carregadas por SETUP_0/1 + LOAD, contando com o tempo do simulador
//! enquanto ligado. Começa em 01/01/2021 00:00:00 (sexta), como o rp2040js.
//!
//! Diferenças: o calendário é calculado aqui (o rp2040js usa o `Date` do JavaScript, que
//! depende do fuso da máquina); o relógio para quando o RTC é desligado; o dia da semana
//! (DOTW) vem da própria data. Alarme (IRQ_SETUP) não existe: lê 0.

const CTRL_ENABLE: u32 = 1;
const CTRL_ACTIVE: u32 = 1 << 1;
const CTRL_LOAD: u32 = 1 << 4;

/// Dias desde 1970-01-01 (algoritmo civil de H. Hinnant, domínio público).
fn dias_de_civil(a: i64, m: u32, d: u32) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let ano_da_era = a - era * 400;
    let m = i64::from(m);
    let dia_do_ano = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let dia_da_era = ano_da_era * 365 + ano_da_era / 4 - ano_da_era / 100 + dia_do_ano;
    era * 146_097 + dia_da_era - 719_468
}

fn civil_de_dias(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let dia_da_era = z - era * 146_097;
    let ano_da_era =
        (dia_da_era - dia_da_era / 1460 + dia_da_era / 36_524 - dia_da_era / 146_096) / 365;
    let dia_do_ano = dia_da_era - (365 * ano_da_era + ano_da_era / 4 - ano_da_era / 100);
    let mp = (5 * dia_do_ano + 2) / 153;
    let d = (dia_do_ano - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let a = ano_da_era + era * 400 + i64::from(m <= 2);
    (a, m, d)
}

#[derive(Debug, Clone)]
pub struct Rtc {
    clkdiv: u32,
    setup0: u32,
    setup1: u32,
    ctrl: u32,
    inte: u32,
    intf: u32,
    /// Segundos desde 1970 no instante `base_ps`.
    base_seg: i64,
    base_ps: u64,
}

impl Default for Rtc {
    fn default() -> Self {
        Self::novo()
    }
}

impl Rtc {
    pub fn novo() -> Self {
        Rtc {
            clkdiv: 0,
            setup0: 0,
            setup1: 0,
            ctrl: 0,
            inte: 0,
            intf: 0,
            base_seg: dias_de_civil(2021, 1, 1) * 86_400,
            base_ps: 0,
        }
    }

    fn segundos(&self, agora: u64) -> i64 {
        if self.ctrl & CTRL_ENABLE != 0 {
            self.base_seg + ((agora.saturating_sub(self.base_ps)) / 1_000_000_000_000) as i64
        } else {
            self.base_seg
        }
    }

    /// (ano, mês, dia, dia da semana 0 = domingo, hora, minuto, segundo).
    pub fn data_hora(&self, agora: u64) -> (i64, u32, u32, u32, u32, u32, u32) {
        let s = self.segundos(agora);
        let dias = s.div_euclid(86_400);
        let resto = s.rem_euclid(86_400) as u32;
        let (a, m, d) = civil_de_dias(dias);
        let dotw = (dias + 4).rem_euclid(7) as u32;
        (a, m, d, dotw, resto / 3600, (resto / 60) % 60, resto % 60)
    }

    pub fn irq(&self) -> bool {
        self.intf & 1 != 0
    }

    pub fn ler(&self, off: u32, agora: u64) -> u32 {
        let (a, m, d, dotw, h, min, s) = self.data_hora(agora);
        match off {
            0x00 => self.clkdiv,
            0x04 => self.setup0,
            0x08 => self.setup1,
            0x0c => self.ctrl,
            0x18 => ((a as u32 & 0xfff) << 12) | (m << 8) | d,
            0x1c => (dotw << 24) | (h << 16) | (min << 8) | s,
            0x24 => self.inte,
            0x28 => self.intf,
            0x2c => self.intf & 1,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32, agora: u64) {
        match off {
            0x00 => self.clkdiv = v & 0xffff,
            0x04 => self.setup0 = v & 0xff_ffff,
            0x08 => self.setup1 = v & 0x7ff_ffff,
            0x0c => {
                // o pico-sdk escreve LOAD e ENABLE em vezes separadas
                if v & CTRL_LOAD != 0 {
                    self.ctrl |= CTRL_LOAD;
                }
                if v & CTRL_ENABLE != 0 {
                    if self.ctrl & CTRL_ENABLE == 0 {
                        self.base_ps = agora;
                    }
                    self.ctrl |= CTRL_ENABLE | CTRL_ACTIVE;
                    if self.ctrl & CTRL_LOAD != 0 {
                        self.carregar(agora);
                    }
                } else {
                    // para o relógio onde está
                    self.base_seg = self.segundos(agora);
                    self.base_ps = agora;
                    self.ctrl &= !(CTRL_ENABLE | CTRL_ACTIVE);
                    if self.ctrl & CTRL_LOAD != 0 {
                        self.carregar(agora);
                    }
                }
            }
            0x24 => self.inte = v & 1,
            0x28 => self.intf = v & 1,
            _ => {}
        }
    }

    fn carregar(&mut self, agora: u64) {
        let ano = i64::from((self.setup0 >> 12) & 0xfff);
        let mes = ((self.setup0 >> 8) & 0xf).clamp(1, 12);
        let dia = (self.setup0 & 0x1f).max(1);
        let h = i64::from((self.setup1 >> 16) & 0x1f);
        let m = i64::from((self.setup1 >> 8) & 0x3f);
        let s = i64::from(self.setup1 & 0x3f);
        self.base_seg = dias_de_civil(ano, mes, dia) * 86_400 + h * 3600 + m * 60 + s;
        self.base_ps = agora;
        self.ctrl &= !CTRL_LOAD;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn calendario_ida_e_volta() {
        for (a, m, d) in [(2021, 1, 1), (2024, 2, 29), (1999, 12, 31), (2100, 3, 1)] {
            assert_eq!(civil_de_dias(dias_de_civil(a, m, d)), (a, m, d));
        }
        // 01/01/2021 foi sexta (5)
        assert_eq!((dias_de_civil(2021, 1, 1) + 4).rem_euclid(7), 5);
    }
}
