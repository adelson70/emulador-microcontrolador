//! Buzzer. Passivo: a frequência vem do intervalo entre subidas do pino `+` (tone/PWM); sem
//! subidas por um tempo (3 períodos, mínimo 30 ms) a peça fica muda. Ativo: apita em
//! `frequencia_ativo` Hz enquanto o pino estiver alto.

use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "buzzer",
    nome: "Buzzer",
    pinos: &["+", "-"],
    propriedades: &[
        InfoPropriedade {
            nome: "ativo",
            padrao: 0.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao:
                "0 = passivo (toca o que o firmware gera), 1 = ativo (apita com o pino alto).",
        },
        InfoPropriedade {
            nome: "frequencia_ativo",
            padrao: 2300.0,
            min: 100.0,
            max: 10000.0,
            unidade: "Hz",
            descricao: "Tom do buzzer ativo.",
        },
    ],
    criar: || Box::new(Buzzer::novo()),
};

const MAIS: usize = 0;
const MUDO_MIN: Ns = 30 * MS;

pub struct Buzzer {
    ativo: bool,
    freq_ativo: f64,
    nivel: Nivel,
    ultima_subida: Option<Ns>,
    periodo: Option<Ns>,
    mudo_em: Option<Ns>,
}

impl Buzzer {
    pub fn novo() -> Self {
        Buzzer {
            ativo: false,
            freq_ativo: 2300.0,
            nivel: Nivel::Baixo,
            ultima_subida: None,
            periodo: None,
            mudo_em: None,
        }
    }

    /// Frequência que está soando agora, em Hz (0 = mudo).
    pub fn frequencia(&self) -> f64 {
        if self.ativo {
            return if self.nivel.alto() {
                self.freq_ativo
            } else {
                0.0
            };
        }
        match (self.periodo, self.mudo_em) {
            (Some(p), Some(_)) => 1e9 / p as f64,
            _ => 0.0,
        }
    }
}

impl Peca for Buzzer {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "ativo" => Some(f64::from(u8::from(self.ativo))),
            "frequencia_ativo" => Some(self.freq_ativo),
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
        if nome == "ativo" {
            self.ativo = v >= 0.5;
        } else {
            self.freq_ativo = v;
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != MAIS {
            return;
        }
        self.nivel = nivel;
        if nivel == Nivel::Alto {
            if let Some(u) = self.ultima_subida {
                let p = t - u;
                if p > 0 {
                    self.periodo = Some(p);
                    self.mudo_em = Some(t + (3 * p).max(MUDO_MIN));
                }
            }
            self.ultima_subida = Some(t);
        }
    }

    fn avancar(&mut self, ate: Ns, _s: &mut Vec<EventoPeca>) {
        if self.mudo_em.is_some_and(|m| ate >= m) {
            self.mudo_em = None;
            self.periodo = None;
            self.ultima_subida = None;
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.mudo_em
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Frequencia(self.frequencia())
    }
}
