//! MPU-6050 (acelerômetro + giroscópio + temperatura) por I2C, registradores básicos.
//!
//! Endereço 0x68 (pino AD0 baixo) ou 0x69 (AD0 alto). Registradores: 0x19 SMPLRT_DIV, 0x1A
//! CONFIG, 0x1B GYRO_CONFIG, 0x1C ACCEL_CONFIG, 0x3B–0x40 aceleração XYZ, 0x41–0x42 temperatura,
//! 0x43–0x48 giro XYZ (16 bits, big-endian), 0x6B PWR_MGMT_1 (padrão 0x40 = dormindo; bit 7
//! reinicia), 0x75 WHO_AM_I = 0x68. Os valores vêm das propriedades e são convertidos pela
//! escala escolhida em ACCEL_CONFIG/GYRO_CONFIG. Os dados são lidos mesmo com o chip dormindo
//! (como no chip real, que mantém o último valor).

use crate::i2c::{DispositivoI2c, PortaI2c};
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "mpu6050",
    nome: "Acelerômetro/giroscópio MPU6050 (I2C)",
    pinos: &["VCC", "GND", "SCL", "SDA", "XDA", "XCL", "AD0", "INT"],
    propriedades: &[
        InfoPropriedade {
            nome: "ax",
            padrao: 0.0,
            min: -16.0,
            max: 16.0,
            unidade: "g",
            descricao: "Aceleração em X.",
        },
        InfoPropriedade {
            nome: "ay",
            padrao: 0.0,
            min: -16.0,
            max: 16.0,
            unidade: "g",
            descricao: "Aceleração em Y.",
        },
        InfoPropriedade {
            nome: "az",
            padrao: 1.0,
            min: -16.0,
            max: 16.0,
            unidade: "g",
            descricao: "Aceleração em Z (1 g = parado, de frente para cima).",
        },
        InfoPropriedade {
            nome: "gx",
            padrao: 0.0,
            min: -2000.0,
            max: 2000.0,
            unidade: "°/s",
            descricao: "Velocidade angular em X.",
        },
        InfoPropriedade {
            nome: "gy",
            padrao: 0.0,
            min: -2000.0,
            max: 2000.0,
            unidade: "°/s",
            descricao: "Velocidade angular em Y.",
        },
        InfoPropriedade {
            nome: "gz",
            padrao: 0.0,
            min: -2000.0,
            max: 2000.0,
            unidade: "°/s",
            descricao: "Velocidade angular em Z.",
        },
        InfoPropriedade {
            nome: "temperatura",
            padrao: 25.0,
            min: -40.0,
            max: 85.0,
            unidade: "°C",
            descricao: "Temperatura do chip.",
        },
    ],
    criar: || Box::new(Mpu6050::novo()),
};

const PINO_SCL: usize = 2;
const PINO_SDA: usize = 3;
const PINO_AD0: usize = 6;

const WHO_AM_I: u8 = 0x75;
const PWR_MGMT_1: u8 = 0x6B;
const ACCEL_CONFIG: u8 = 0x1C;
const GYRO_CONFIG: u8 = 0x1B;

pub struct Chip {
    endereco: u8,
    regs: [u8; 256],
    ponteiro: u8,
    espera_registrador: bool,
    /// ax, ay, az (g), gx, gy, gz (°/s), temperatura (°C)
    v: [f64; 7],
}

impl Chip {
    fn novo() -> Self {
        let mut c = Chip {
            endereco: 0x68,
            regs: [0; 256],
            ponteiro: 0,
            espera_registrador: false,
            v: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 25.0],
        };
        c.reiniciar();
        c
    }

    fn reiniciar(&mut self) {
        self.regs = [0; 256];
        self.regs[PWR_MGMT_1 as usize] = 0x40;
    }

    fn bruto(valor: f64, lsb: f64) -> i16 {
        (valor * lsb).round().clamp(-32768.0, 32767.0) as i16
    }

    fn le(&self, r: u8) -> u8 {
        let lsb_a = 16384.0 / f64::from(1u32 << ((self.regs[ACCEL_CONFIG as usize] >> 3) & 3));
        let lsb_g =
            [131.0, 65.5, 32.8, 16.4][((self.regs[GYRO_CONFIG as usize] >> 3) & 3) as usize]; // tabela do datasheet
        let par = |x: i16, alto: bool| if alto { (x >> 8) as u8 } else { x as u8 };
        match r {
            0x3B..=0x40 => {
                let i = ((r - 0x3B) / 2) as usize;
                par(Self::bruto(self.v[i], lsb_a), (r - 0x3B).is_multiple_of(2))
            }
            0x41 | 0x42 => {
                let raw = ((self.v[6] - 36.53) * 340.0).round() as i16;
                par(raw, r == 0x41)
            }
            0x43..=0x48 => {
                let i = ((r - 0x43) / 2) as usize + 3;
                par(Self::bruto(self.v[i], lsb_g), (r - 0x43).is_multiple_of(2))
            }
            WHO_AM_I => 0x68,
            _ => self.regs[r as usize],
        }
    }
}

impl DispositivoI2c for Chip {
    fn endereco(&self) -> u8 {
        self.endereco
    }

    fn iniciar(&mut self, leitura: bool) {
        // escrita: o primeiro byte é o registrador; leitura: continua do ponteiro atual
        self.espera_registrador = !leitura;
    }

    fn escrever(&mut self, b: u8) -> bool {
        if self.espera_registrador {
            self.ponteiro = b;
            self.espera_registrador = false;
        } else {
            let r = self.ponteiro;
            if r == PWR_MGMT_1 && b & 0x80 != 0 {
                self.reiniciar();
            } else if !matches!(r, 0x3B..=0x48 | WHO_AM_I) {
                self.regs[r as usize] = b;
            }
            self.ponteiro = self.ponteiro.wrapping_add(1);
        }
        true
    }

    fn ler(&mut self) -> u8 {
        let b = self.le(self.ponteiro);
        self.ponteiro = self.ponteiro.wrapping_add(1);
        b
    }
}

pub struct Mpu6050 {
    porta: PortaI2c,
    chip: Chip,
    endereco_base: u8,
}

impl Mpu6050 {
    pub fn novo() -> Self {
        Mpu6050 {
            porta: PortaI2c::nova(PINO_SCL, PINO_SDA),
            chip: Chip::novo(),
            endereco_base: 0x68,
        }
    }

    /// Valor de um registrador como o chip entregaria agora.
    pub fn registrador(&self, r: u8) -> u8 {
        self.chip.le(r)
    }

    pub fn dormindo(&self) -> bool {
        self.chip.regs[PWR_MGMT_1 as usize] & 0x40 != 0
    }
}

const NOMES: [&str; 7] = ["ax", "ay", "az", "gx", "gy", "gz", "temperatura"];

impl Peca for Mpu6050 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        NOMES
            .iter()
            .position(|n| *n == nome)
            .map(|i| self.chip.v[i])
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO, nome, valor)?;
        let i = NOMES.iter().position(|n| *n == nome).expect("validado");
        self.chip.v[i] = v;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        if pino == PINO_AD0 {
            self.chip.endereco = self.endereco_base | u8::from(nivel.alto());
        } else if let Some(l) = self.porta.linha_de(pino) {
            self.porta.ao_mudar(t, l, nivel, &mut self.chip, saidas);
        }
    }
}
