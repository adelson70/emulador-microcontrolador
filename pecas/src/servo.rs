//! Servo SG90: o ângulo vem da largura do pulso de PWM (período de 20 ms / 50 Hz).
//! Padrão do datasheet: 1,0 ms = 0°, 1,5 ms = 90°, 2,0 ms = 180° (linear). Larguras entre
//! 0,4 e 2,6 ms valem e são limitadas a 0–180°; fora disso o pulso é ignorado.
//! A faixa da biblioteca Servo do Arduino (544 a 2400 µs) se obtém com `min_us`/`max_us`.

use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "servo",
    nome: "Servo SG90",
    pinos: &["GND", "V+", "PWM"],
    propriedades: &[
        InfoPropriedade {
            nome: "min_us",
            padrao: 1000.0,
            min: 400.0,
            max: 1500.0,
            unidade: "µs",
            descricao: "Largura do pulso que dá 0°.",
        },
        InfoPropriedade {
            nome: "max_us",
            padrao: 2000.0,
            min: 1500.0,
            max: 2600.0,
            unidade: "µs",
            descricao: "Largura do pulso que dá 180°.",
        },
    ],
    criar: || Box::new(Servo::novo()),
};

const PWM: usize = 2;
const LARGURA_MIN: Ns = 400 * US;
const LARGURA_MAX: Ns = 2600 * US;

pub struct Servo {
    min_us: f64,
    max_us: f64,
    angulo: f64,
    subida: Option<Ns>,
    ultima_largura: Option<Ns>,
}

impl Servo {
    pub fn novo() -> Self {
        Servo {
            min_us: 1000.0,
            max_us: 2000.0,
            angulo: 90.0,
            subida: None,
            ultima_largura: None,
        }
    }

    /// Ângulo atual em graus (começa em 90° até o primeiro pulso).
    pub fn angulo(&self) -> f64 {
        self.angulo
    }

    /// Largura do último pulso aceito.
    pub fn ultima_largura(&self) -> Option<Ns> {
        self.ultima_largura
    }
}

impl Peca for Servo {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "min_us" => Some(self.min_us),
            "max_us" => Some(self.max_us),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO, nome, valor)?;
        if nome == "min_us" {
            self.min_us = v;
        } else {
            self.max_us = v;
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != PWM {
            return;
        }
        match nivel {
            Nivel::Alto => self.subida = Some(t),
            Nivel::Baixo => {
                let Some(s) = self.subida.take() else { return };
                let largura = t - s;
                if (LARGURA_MIN..=LARGURA_MAX).contains(&largura) {
                    let us = largura as f64 / US as f64;
                    self.angulo = ((us - self.min_us) / (self.max_us - self.min_us) * 180.0)
                        .clamp(0.0, 180.0);
                    self.ultima_largura = Some(largura);
                }
            }
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo(self.angulo)
    }
}
