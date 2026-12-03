//! BME280 (temperatura, pressão e umidade) por I2C.
//!
//! Endereço 0x76 (SDO em GND) ou 0x77 (SDO em VCC). Registradores do datasheet
//! (BST-BME280-DS002): 0xD0 id = 0x60, 0xE0 reset (0xB6), 0xF2 ctrl_hum, 0xF3 status
//! (bit 3 `measuring`, bit 0 `im_update`), 0xF4 ctrl_meas, 0xF5 config, 0xF7–0xFE dados
//! (pressão e temperatura em 20 bits, umidade em 16), calibração em 0x88–0xA1 e 0xE1–0xE7.
//!
//! Os valores brutos são achados por busca binária: o chip devolve o ADC que, passado pelas
//! fórmulas de compensação em inteiros do datasheet (seção 4.2.3), dá a temperatura, a pressão
//! e a umidade das propriedades. A calibração de temperatura e pressão é a do exemplo do
//! datasheet do BMP280 (dig_T1 = 27504…); a de umidade é um conjunto típico.
//!
//! Tempo de medida (apêndice B, típico): 1 + 2·T + (2·P + 0,5) + (2·H + 0,5) ms, com T, P e H
//! as sobreamostragens (termo some se a medida estiver desligada). Modo forçado: mede uma vez e
//! volta a dormir; modo normal: mede de novo a cada t_medida + t_standby. Antes da primeira
//! medida os dados valem 0x80000 / 0x8000 (valor de reset). Depois de ligar ou do reset por
//! software, `im_update` fica em 1 por 2 ms (cópia da NVM).

use crate::i2c::{DispositivoI2c, PortaI2c};
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "bme280",
    nome: "Sensor BME280 (temperatura, pressão e umidade, I2C)",
    pinos: &["VCC", "GND", "SCL", "SDA", "CSB", "SDO"],
    propriedades: &[
        InfoPropriedade {
            nome: "temperatura",
            padrao: 25.0,
            min: -40.0,
            max: 85.0,
            unidade: "°C",
            descricao: "Temperatura (resolução 0,01 °C).",
        },
        InfoPropriedade {
            nome: "pressao",
            padrao: 1013.25,
            min: 300.0,
            max: 1100.0,
            unidade: "hPa",
            descricao: "Pressão atmosférica.",
        },
        InfoPropriedade {
            nome: "umidade",
            padrao: 50.0,
            min: 0.0,
            max: 100.0,
            unidade: "%",
            descricao: "Umidade relativa.",
        },
    ],
    criar: || Box::new(Bme280::novo()),
};

const PINO_SCL: usize = 2;
const PINO_SDA: usize = 3;
const PINO_SDO: usize = 5;

const ID: u8 = 0xD0;
const RESET: u8 = 0xE0;
const CTRL_HUM: u8 = 0xF2;
const STATUS: u8 = 0xF3;
const CTRL_MEAS: u8 = 0xF4;
const CONFIG: u8 = 0xF5;
const COPIA_NVM: Ns = 2 * MS;

/// Calibração (dig_T1..T3, dig_P1..P9, dig_H1..H6).
#[derive(Clone, Copy, Debug)]
pub struct Calibracao {
    pub t: [i64; 3],
    pub p: [i64; 9],
    pub h: [i64; 6],
}

/// T e P: exemplo do datasheet do BMP280 (mesmas fórmulas); H: valores típicos de um BME280.
pub const CALIBRACAO: Calibracao = Calibracao {
    t: [27504, 26435, -1000],
    p: [36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000],
    h: [75, 362, 0, 313, 50, 30],
};

impl Calibracao {
    /// Os bytes da calibração como o chip guarda: 0x88..=0xA1 (26 bytes) e 0xE1..=0xE7 (7).
    pub fn bytes(&self) -> ([u8; 26], [u8; 7]) {
        let mut a = [0u8; 26];
        let mut i = 0;
        for v in self.t.iter().chain(self.p.iter()) {
            let b = (*v as i16).to_le_bytes();
            a[i] = b[0];
            a[i + 1] = b[1];
            i += 2;
        }
        a[24] = 0; // 0xA0 sem uso
        a[25] = self.h[0] as u8;
        let h2 = (self.h[1] as i16).to_le_bytes();
        let (h4, h5) = (self.h[3] as i16, self.h[4] as i16);
        let e = [
            h2[0],
            h2[1],
            self.h[2] as u8,
            (h4 >> 4) as u8,
            ((h4 & 0x0F) as u8) | (((h5 & 0x0F) as u8) << 4),
            (h5 >> 4) as u8,
            self.h[5] as i8 as u8,
        ];
        (a, e)
    }

    /// Lê de volta dos bytes (como a biblioteca da Adafruit faz).
    pub fn de_bytes(a: &[u8; 26], e: &[u8; 7]) -> Self {
        let u16le = |i: usize| i64::from(u16::from_le_bytes([a[i], a[i + 1]]));
        let s16le = |i: usize| i64::from(i16::from_le_bytes([a[i], a[i + 1]]));
        let mut p = [0i64; 9];
        p[0] = u16le(6);
        for (k, v) in p.iter_mut().enumerate().skip(1) {
            *v = s16le(6 + 2 * k);
        }
        Calibracao {
            t: [u16le(0), s16le(2), s16le(4)],
            p,
            h: [
                i64::from(a[25]),
                i64::from(i16::from_le_bytes([e[0], e[1]])),
                i64::from(e[2]),
                (i64::from(e[3] as i8) << 4) | i64::from(e[4] & 0x0F),
                (i64::from(e[5] as i8) << 4) | i64::from(e[4] >> 4),
                i64::from(e[6] as i8),
            ],
        }
    }

    /// (t_fine, temperatura em centésimos de °C) — fórmula em inteiros do datasheet.
    pub fn temperatura(&self, adc_t: i64) -> (i64, i64) {
        let [t1, t2, t3] = self.t;
        let v1 = (((adc_t >> 3) - (t1 << 1)) * t2) >> 11;
        let d = (adc_t >> 4) - t1;
        let v2 = (((d * d) >> 12) * t3) >> 14;
        let t_fine = v1 + v2;
        (t_fine, (t_fine * 5 + 128) >> 8)
    }

    /// Pressão em Pa × 256 (Q24.8) — fórmula de 64 bits do datasheet.
    pub fn pressao(&self, adc_p: i64, t_fine: i64) -> i64 {
        let [p1, p2, p3, p4, p5, p6, p7, p8, p9] = self.p;
        let mut v1 = t_fine - 128_000;
        let mut v2 = v1 * v1 * p6;
        v2 += (v1 * p5) << 17;
        v2 += p4 << 35;
        v1 = ((v1 * v1 * p3) >> 8) + ((v1 * p2) << 12);
        v1 = (((1i64 << 47) + v1) * p1) >> 33;
        if v1 == 0 {
            return 0;
        }
        let mut p = 1_048_576 - adc_p;
        p = (((p << 31) - v2) * 3125) / v1;
        let v1 = (p9 * (p >> 13) * (p >> 13)) >> 25;
        let v2 = (p8 * p) >> 19;
        ((p + v1 + v2) >> 8) + (p7 << 4)
    }

    /// Umidade em %RH × 1024 (Q22.10) — fórmula em inteiros do datasheet.
    pub fn umidade(&self, adc_h: i64, t_fine: i64) -> i64 {
        let [h1, h2, h3, h4, h5, h6] = self.h;
        let mut v = t_fine - 76_800;
        v = ((((adc_h << 14) - (h4 << 20) - (h5 * v)) + 16_384) >> 15)
            * (((((((v * h6) >> 10) * (((v * h3) >> 11) + 32_768)) >> 10) + 2_097_152) * h2
                + 8192)
                >> 14);
        v -= ((((v >> 15) * (v >> 15)) >> 7) * h1) >> 4;
        v = v.clamp(0, 419_430_400);
        v >> 12
    }
}

/// Menor `x` em `[0, max]` com `f(x) >= alvo` (`f` crescente).
fn buscar(max: i64, alvo: i64, f: impl Fn(i64) -> i64) -> i64 {
    let (mut lo, mut hi) = (0i64, max);
    while lo < hi {
        let m = (lo + hi) / 2;
        if f(m) >= alvo {
            hi = m;
        } else {
            lo = m + 1;
        }
    }
    lo
}

/// Sobreamostragem pelo código de 3 bits (0 = medida desligada).
fn sobreamostragem(c: u8) -> u32 {
    match c & 7 {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 4,
        4 => 8,
        _ => 16,
    }
}

/// t_standby do registrador config (modo normal), em ns.
fn standby(config: u8) -> Ns {
    const T: [Ns; 8] = [
        500 * US,
        62_500 * US,
        125 * MS,
        250 * MS,
        500 * MS,
        1000 * MS,
        10 * MS,
        20 * MS,
    ];
    T[(config >> 5) as usize]
}

pub struct Chip {
    endereco: u8,
    agora: Ns,
    regs: [u8; 256],
    ponteiro: u8,
    espera_registrador: bool,
    /// temperatura (°C), pressão (hPa), umidade (%).
    v: [f64; 3],
    /// ctrl_hum efetivo (só vale depois de escrever ctrl_meas).
    osrs_h: u8,
    nvm_ate: Ns,
    /// Início do modo atual (forçado ou normal) e duração de uma medida.
    medindo_desde: Option<(Ns, Ns)>,
    /// Dados da última medida concluída (8 bytes de 0xF7).
    dados: [u8; 8],
}

impl Chip {
    fn novo() -> Self {
        let mut c = Chip {
            endereco: 0x76,
            agora: 0,
            regs: [0; 256],
            ponteiro: 0,
            espera_registrador: false,
            v: [25.0, 1013.25, 50.0],
            osrs_h: 0,
            nvm_ate: COPIA_NVM,
            medindo_desde: None,
            dados: [0x80, 0, 0, 0x80, 0, 0, 0x80, 0],
        };
        c.reiniciar(0);
        c
    }

    fn reiniciar(&mut self, t: Ns) {
        let end = self.endereco;
        let v = self.v;
        self.regs = [0; 256];
        let (a, e) = CALIBRACAO.bytes();
        self.regs[0x88..=0xA1].copy_from_slice(&a);
        self.regs[0xE1..=0xE7].copy_from_slice(&e);
        self.endereco = end;
        self.v = v;
        self.osrs_h = 0;
        self.nvm_ate = t + COPIA_NVM;
        self.medindo_desde = None;
        self.dados = [0x80, 0, 0, 0x80, 0, 0, 0x80, 0];
    }

    /// Tempo típico de uma medida com a configuração atual.
    pub fn tempo_medida(&self) -> Ns {
        let m = self.regs[CTRL_MEAS as usize];
        let (ot, op, oh) = (
            sobreamostragem(m >> 5),
            sobreamostragem(m >> 2),
            sobreamostragem(self.osrs_h),
        );
        let mut us = 1000.0 + 2000.0 * f64::from(ot);
        if op > 0 {
            us += 2000.0 * f64::from(op) + 500.0;
        }
        if oh > 0 {
            us += 2000.0 * f64::from(oh) + 500.0;
        }
        (us * 1000.0) as Ns
    }

    /// Os 8 bytes de dados que uma medida feita agora daria.
    fn medir(&self) -> [u8; 8] {
        let m = self.regs[CTRL_MEAS as usize];
        let c = &CALIBRACAO;
        let alvo_t = (self.v[0] * 100.0).round() as i64;
        let adc_t = buscar((1 << 20) - 1, alvo_t, |x| c.temperatura(x).1);
        let (t_fine, _) = c.temperatura(adc_t);
        // pressão cai com o ADC: busca no complemento
        let alvo_p = (self.v[1] * 100.0 * 256.0).round() as i64;
        let max = (1 << 20) - 1;
        let adc_p = max - buscar(max, alvo_p, |x| c.pressao(max - x, t_fine));
        let alvo_h = (self.v[2] * 1024.0).round() as i64;
        let adc_h = buscar(0xFFFF, alvo_h, |x| c.umidade(x, t_fine));
        let (adc_t, adc_p) = (
            if sobreamostragem(m >> 5) == 0 {
                0x80000
            } else {
                adc_t
            },
            if sobreamostragem(m >> 2) == 0 {
                0x80000
            } else {
                adc_p
            },
        );
        let adc_h = if sobreamostragem(self.osrs_h) == 0 {
            0x8000
        } else {
            adc_h
        };
        let b20 = |v: i64| [(v >> 12) as u8, (v >> 4) as u8, ((v & 0xF) << 4) as u8];
        let p = b20(adc_p);
        let t = b20(adc_t);
        [
            p[0],
            p[1],
            p[2],
            t[0],
            t[1],
            t[2],
            (adc_h >> 8) as u8,
            adc_h as u8,
        ]
    }

    /// Atualiza o estado da medida até `self.agora`; devolve se está medindo.
    fn atualizar(&mut self) -> bool {
        let t = self.agora;
        let modo = self.regs[CTRL_MEAS as usize] & 3;
        let Some((desde, dur)) = self.medindo_desde else {
            return false;
        };
        match modo {
            1 | 2 => {
                if t >= desde + dur {
                    self.dados = self.medir();
                    self.medindo_desde = None;
                    self.regs[CTRL_MEAS as usize] &= !3; // volta a dormir
                    false
                } else {
                    true
                }
            }
            3 => {
                let periodo = dur + standby(self.regs[CONFIG as usize]);
                if t < desde + dur {
                    return true;
                }
                // pelo menos uma medida concluída: valores atuais
                self.dados = self.medir();
                (t - desde) % periodo < dur
            }
            _ => false,
        }
    }

    fn le(&mut self, r: u8) -> u8 {
        match r {
            ID => 0x60,
            STATUS => {
                let medindo = self.atualizar();
                (u8::from(medindo) << 3) | u8::from(self.agora < self.nvm_ate)
            }
            0xF7..=0xFE => {
                self.atualizar();
                self.dados[(r - 0xF7) as usize]
            }
            _ => self.regs[r as usize],
        }
    }
}

impl DispositivoI2c for Chip {
    fn endereco(&self) -> u8 {
        self.endereco
    }

    fn iniciar(&mut self, leitura: bool) {
        self.espera_registrador = !leitura;
    }

    fn escrever(&mut self, b: u8) -> bool {
        if self.espera_registrador {
            self.ponteiro = b;
            self.espera_registrador = false;
            return true;
        }
        let r = self.ponteiro;
        match r {
            RESET if b == 0xB6 => self.reiniciar(self.agora),
            CTRL_HUM => self.regs[r as usize] = b & 7,
            CTRL_MEAS => {
                self.atualizar();
                self.regs[r as usize] = b;
                self.osrs_h = self.regs[CTRL_HUM as usize];
                self.medindo_desde = if b & 3 != 0 {
                    Some((self.agora, self.tempo_medida()))
                } else {
                    None
                };
            }
            CONFIG => self.regs[r as usize] = b,
            _ => {}
        }
        // na escrita em rajada o BME280 espera pares (registrador, valor)
        self.espera_registrador = true;
        true
    }

    fn ler(&mut self) -> u8 {
        let b = self.le(self.ponteiro);
        self.ponteiro = self.ponteiro.wrapping_add(1);
        b
    }
}

pub struct Bme280 {
    porta: PortaI2c,
    chip: Chip,
}

impl Bme280 {
    pub fn novo() -> Self {
        Bme280 {
            porta: PortaI2c::nova(PINO_SCL, PINO_SDA),
            chip: Chip::novo(),
        }
    }

    pub fn endereco(&self) -> u8 {
        self.chip.endereco
    }

    pub fn tempo_medida(&self) -> Ns {
        self.chip.tempo_medida()
    }
}

const NOMES: [&str; 3] = ["temperatura", "pressao", "umidade"];

impl Peca for Bme280 {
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
        self.chip.agora = t;
        if pino == PINO_SDO {
            self.chip.endereco = 0x76 | u8::from(nivel.alto());
        } else if let Some(l) = self.porta.linha_de(pino) {
            self.porta.ao_mudar(t, l, nivel, &mut self.chip, saidas);
        }
    }
}
