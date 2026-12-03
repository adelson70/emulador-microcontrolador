//! HC-SR04: TRIG alto por ≥ 10 µs dispara; o sensor manda 8 pulsos de 40 kHz (~200 µs) e põe
//! ECHO em alto por um tempo proporcional à distância (µs ÷ 58 = cm, ida e volta a 343 m/s).
//! Sem obstáculo (> 4 m) o ECHO fica alto ~38 ms.

use crate::agenda::Agenda;
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "hc-sr04",
    nome: "Sensor ultrassônico HC-SR04",
    pinos: &["VCC", "TRIG", "ECHO", "GND"],
    propriedades: &[InfoPropriedade {
        nome: "distancia_cm",
        padrao: 100.0,
        min: 0.0,
        max: 1000.0,
        unidade: "cm",
        descricao:
            "Distância do obstáculo. Abaixo de 2 cm vale 2; acima de 400 cm não há eco (38 ms).",
    }],
    criar: || Box::new(HcSr04::novo()),
};

const TRIG: usize = 1;
const ECHO: usize = 2;
const TRIG_MIN: Ns = 10 * US;
const RAJADA: Ns = 200 * US;
const SEM_ECO: Ns = 38 * MS;
/// Ida e volta a 343 m/s: 2 / 343 m/s = 58,3 µs por cm.
const NS_POR_CM: f64 = 58_309.0;

pub struct HcSr04 {
    distancia_cm: f64,
    trig_desde: Option<Ns>,
    ocupado_ate: Ns,
    agenda: Agenda,
}

impl HcSr04 {
    pub fn novo() -> Self {
        HcSr04 {
            distancia_cm: 100.0,
            trig_desde: None,
            ocupado_ate: 0,
            agenda: Agenda::default(),
        }
    }

    /// Largura do pulso de ECHO para a distância atual.
    pub fn largura_eco(&self) -> Ns {
        if self.distancia_cm > 400.0 {
            SEM_ECO
        } else {
            (self.distancia_cm.max(2.0) * NS_POR_CM) as Ns
        }
    }
}

impl Peca for HcSr04 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "distancia_cm").then_some(self.distancia_cm)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        self.distancia_cm = validar(&INFO, nome, valor)?;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != TRIG {
            return;
        }
        match nivel {
            Nivel::Alto => self.trig_desde = Some(t),
            Nivel::Baixo => {
                let Some(desde) = self.trig_desde.take() else {
                    return;
                };
                if t - desde < TRIG_MIN || t < self.ocupado_ate {
                    return;
                }
                let subida = t + RAJADA;
                let descida = subida + self.largura_eco();
                self.ocupado_ate = descida;
                self.agenda.agendar(EventoPeca::Pino {
                    t: subida,
                    pino: ECHO,
                    saida: Saida::Alto,
                });
                self.agenda.agendar(EventoPeca::Pino {
                    t: descida,
                    pino: ECHO,
                    saida: Saida::Baixo,
                });
            }
        }
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.agenda.emitir_ate(ate, saidas);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }
}
