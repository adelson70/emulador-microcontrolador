//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/interpolator.ts`.
//! Copyright (c) 2021 Uri Shaked.
//!
//! Os dois interpoladores do SIO.

#[derive(Debug, Clone, Copy, Default)]
struct Config {
    shift: u32,
    mask_lsb: u32,
    mask_msb: u32,
    com_sinal: bool,
    entrada_cruzada: bool,
    resultado_cruzado: bool,
    soma_bruta: bool,
    forca_msb: u32,
    mistura: bool,
    limitar: bool,
    overf0: bool,
    overf1: bool,
    overf: bool,
}

impl Config {
    fn de(v: u32) -> Self {
        Config {
            shift: v & 0x1f,
            mask_lsb: (v >> 5) & 0x1f,
            mask_msb: (v >> 10) & 0x1f,
            com_sinal: (v >> 15) & 1 != 0,
            entrada_cruzada: (v >> 16) & 1 != 0,
            resultado_cruzado: (v >> 17) & 1 != 0,
            soma_bruta: (v >> 18) & 1 != 0,
            forca_msb: (v >> 19) & 3,
            mistura: (v >> 21) & 1 != 0,
            limitar: (v >> 22) & 1 != 0,
            overf0: (v >> 23) & 1 != 0,
            overf1: (v >> 24) & 1 != 0,
            overf: (v >> 25) & 1 != 0,
        }
    }

    fn para_u32(self) -> u32 {
        self.shift
            | (self.mask_lsb << 5)
            | (self.mask_msb << 10)
            | (u32::from(self.com_sinal) << 15)
            | (u32::from(self.entrada_cruzada) << 16)
            | (u32::from(self.resultado_cruzado) << 17)
            | (u32::from(self.soma_bruta) << 18)
            | (self.forca_msb << 19)
            | (u32::from(self.mistura) << 21)
            | (u32::from(self.limitar) << 22)
            | (u32::from(self.overf0) << 23)
            | (u32::from(self.overf1) << 24)
            | (u32::from(self.overf) << 25)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Interpolador {
    indice: u32,
    pub accum0: u32,
    pub accum1: u32,
    pub base0: u32,
    pub base1: u32,
    pub base2: u32,
    pub ctrl0: u32,
    pub ctrl1: u32,
    pub resultado0: u32,
    pub resultado1: u32,
    pub resultado2: u32,
    pub resultado_sm0: u32,
    pub resultado_sm1: u32,
}

fn mascara_msb(msb: u32) -> u32 {
    if msb == 31 {
        0xffff_ffff
    } else {
        (1u32 << (msb + 1)) - 1
    }
}

impl Interpolador {
    pub fn novo(indice: u32) -> Self {
        let mut i = Interpolador {
            indice,
            ..Default::default()
        };
        i.atualizar();
        i
    }

    pub fn atualizar(&mut self) {
        let n = self.indice;
        let mut c0 = Config::de(self.ctrl0);
        let mut c1 = Config::de(self.ctrl1);
        let limitar = c0.limitar && n == 1;
        let misturar = c0.mistura && n == 0;
        c0.limitar = limitar;
        c0.mistura = misturar;
        c1.limitar = false;
        c1.mistura = false;
        c1.overf0 = false;
        c1.overf1 = false;
        c1.overf = false;

        let in0 = if c0.entrada_cruzada {
            self.accum1
        } else {
            self.accum0
        } as i32;
        let in1 = if c1.entrada_cruzada {
            self.accum0
        } else {
            self.accum1
        } as i32;

        let msb0 = mascara_msb(c0.mask_msb);
        let msb1 = mascara_msb(c1.mask_msb);
        let mask0 = msb0 & !((1u32 << c0.mask_lsb).wrapping_sub(1));
        let mask1 = msb1 & !((1u32 << c1.mask_lsb).wrapping_sub(1));

        // `input >>> shift` do JS: deslocamento lógico sobre o valor de 32 bits
        let u0 = ((in0 as u32) >> c0.shift) & mask0;
        let u1 = ((in1 as u32) >> c1.shift) & mask1;
        let overf0 = ((in0 as u32) >> c0.shift) & !msb0 != 0;
        let overf1 = ((in1 as u32) >> c1.shift) & !msb1 != 0;
        let overf = overf0 || overf1;

        let sext = |u: u32, msb: u32| -> u32 {
            if u & (1 << msb) != 0 {
                (u32::MAX).wrapping_shl(msb)
            } else {
                0
            }
        };
        let s0 = u0 | sext(u0, c0.mask_msb);
        let s1 = u1 | sext(u1, c1.mask_msb);
        let r0 = if c0.com_sinal { s0 } else { u0 };
        let r1 = if c1.com_sinal { s1 } else { u1 };

        let soma0 = self
            .base0
            .wrapping_add(if c0.soma_bruta { in0 as u32 } else { r0 });
        let soma1 = self
            .base1
            .wrapping_add(if c1.soma_bruta { in1 as u32 } else { r1 });
        let soma2 = self
            .base2
            .wrapping_add(r0)
            .wrapping_add(if misturar { 0 } else { r1 });

        let (b0, b1) = (self.base0, self.base1);
        let limite_u = if r0 < b0 {
            b0
        } else if r0 > b1 {
            b1
        } else {
            r0
        };
        let limite_s = if (r0 as i32) < (b0 as i32) {
            b0
        } else if (r0 as i32) > (b1 as i32) {
            b1
        } else {
            r0
        };
        let limite0 = if c0.com_sinal { limite_s } else { limite_u };

        let alfa = r1 & 0xff;
        let mist_u =
            b0.wrapping_add(((i64::from(alfa) * (i64::from(b1) - i64::from(b0))) >> 8) as u32);
        let mist_s = (b0 as i32).wrapping_add(
            ((i64::from(alfa) * (i64::from(b1 as i32) - i64::from(b0 as i32))) >> 8) as i32,
        ) as u32;
        let mistura1 = if c1.com_sinal { mist_s } else { mist_u };

        self.resultado_sm0 = r0;
        self.resultado_sm1 = r1;
        let msb_forcado = c0.forca_msb << 28;
        self.resultado0 = if misturar {
            alfa
        } else {
            (if limitar { limite0 } else { soma0 }) | msb_forcado
        };
        self.resultado1 = (if misturar { mistura1 } else { soma1 }) | msb_forcado;
        self.resultado2 = soma2;

        c0.overf0 = overf0;
        c0.overf1 = overf1;
        c0.overf = overf;
        self.ctrl0 = c0.para_u32();
        self.ctrl1 = c1.para_u32();
    }

    /// Lê com "pop": grava os resultados nos acumuladores.
    pub fn gravar_de_volta(&mut self) {
        let c0 = Config::de(self.ctrl0);
        let c1 = Config::de(self.ctrl1);
        self.accum0 = if c0.resultado_cruzado {
            self.resultado1
        } else {
            self.resultado0
        };
        self.accum1 = if c1.resultado_cruzado {
            self.resultado0
        } else {
            self.resultado1
        };
        self.atualizar();
    }

    pub fn definir_base01(&mut self, valor: u32) {
        let c0 = Config::de(self.ctrl0);
        let c1 = Config::de(self.ctrl1);
        let misturar = c0.mistura && self.indice == 0;
        let in0 = valor & 0xffff;
        let in1 = valor >> 16;
        let ext = |v: u32| if v & 0x8000 != 0 { v | 0xffff_8000 } else { v };
        let com_sinal0 = if misturar { c1.com_sinal } else { c0.com_sinal };
        self.base0 = if com_sinal0 { ext(in0) } else { in0 };
        self.base1 = if c1.com_sinal { ext(in1) } else { in1 };
        self.atualizar();
    }
}
