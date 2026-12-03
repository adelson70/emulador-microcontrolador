//! DHT22 / AM2302: protocolo de 1 fio com os tempos do datasheet.
//!
//! O mestre puxa o fio para baixo por ≥ 0,8 ms (típico 1 a 10 ms) e solta. Depois de ~30 µs o
//! sensor responde 80 µs baixo + 80 µs alto e envia 40 bits: cada um começa com 50 µs baixo e
//! segue com alto de ~27 µs (0) ou ~70 µs (1). Quadro: umidade (16 bits, ×10), temperatura
//! (16 bits, ×10, bit 15 = sinal), soma (8 bits). Termina com 50 µs baixo e solta o fio.
//!
//! O sensor real só puxa para baixo e depende do pull-up; aqui os pulsos "altos" são dirigidos
//! em `Alto` para funcionar mesmo num desenho sem pull-up. No fim do quadro o fio é solto.

use crate::agenda::Agenda;
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "dht22",
    nome: "Sensor DHT22",
    pinos: &["VCC", "SDA", "NC", "GND"],
    propriedades: &[
        InfoPropriedade {
            nome: "temperatura",
            padrao: 24.0,
            min: -40.0,
            max: 80.0,
            unidade: "°C",
            descricao: "Temperatura medida (resolução 0,1).",
        },
        InfoPropriedade {
            nome: "umidade",
            padrao: 55.0,
            min: 0.0,
            max: 100.0,
            unidade: "%",
            descricao: "Umidade relativa (resolução 0,1).",
        },
    ],
    criar: || Box::new(Dht22::novo()),
};

const PINO_DADOS: usize = 1;
/// Mínimo de fio baixo do mestre para valer como início (datasheet: 0,8 a 20 ms).
const INICIO_MIN: Ns = 800 * US;
const ATRASO_RESPOSTA: Ns = 30 * US;
const PULSO_RESPOSTA: Ns = 80 * US;
const BAIXO_BIT: Ns = 50 * US;
const ALTO_ZERO: Ns = 27 * US;
const ALTO_UM: Ns = 70 * US;

#[derive(Clone, Copy, PartialEq)]
enum Estado {
    Ocioso,
    MestreBaixo(Ns),
    Respondendo,
}

pub struct Dht22 {
    temperatura: f64,
    umidade: f64,
    estado: Estado,
    agenda: Agenda,
    leituras: u32,
}

impl Dht22 {
    pub fn novo() -> Self {
        Dht22 {
            temperatura: 24.0,
            umidade: 55.0,
            estado: Estado::Ocioso,
            agenda: Agenda::default(),
            leituras: 0,
        }
    }

    /// Os 5 bytes do quadro com a temperatura e a umidade atuais.
    pub fn quadro(&self) -> [u8; 5] {
        let h = (self.umidade * 10.0).round().clamp(0.0, 1000.0) as u16;
        let t = (self.temperatura.abs() * 10.0).round().min(800.0) as u16;
        let t = if self.temperatura < 0.0 {
            t | 0x8000
        } else {
            t
        };
        let b = [(h >> 8) as u8, h as u8, (t >> 8) as u8, t as u8];
        let soma = b.iter().fold(0u8, |a, x| a.wrapping_add(*x));
        [b[0], b[1], b[2], b[3], soma]
    }

    /// Quantas leituras completas já foram servidas.
    pub fn leituras(&self) -> u32 {
        self.leituras
    }

    fn agendar_resposta(&mut self, t0: Ns) {
        let pino = PINO_DADOS;
        let mut t = t0 + ATRASO_RESPOSTA;
        let p =
            |a: &mut Agenda, t: Ns, saida: Saida| a.agendar(EventoPeca::Pino { t, pino, saida });
        p(&mut self.agenda, t, Saida::Baixo);
        t += PULSO_RESPOSTA;
        p(&mut self.agenda, t, Saida::Alto);
        t += PULSO_RESPOSTA;
        for byte in self.quadro() {
            for i in (0..8).rev() {
                p(&mut self.agenda, t, Saida::Baixo);
                t += BAIXO_BIT;
                p(&mut self.agenda, t, Saida::Alto);
                t += if byte & (1 << i) != 0 {
                    ALTO_UM
                } else {
                    ALTO_ZERO
                };
            }
        }
        p(&mut self.agenda, t, Saida::Baixo);
        t += BAIXO_BIT;
        p(&mut self.agenda, t, Saida::Solto);
    }
}

impl Peca for Dht22 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "temperatura" => Some(self.temperatura),
            "umidade" => Some(self.umidade),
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
        match nome {
            "temperatura" => self.temperatura = v,
            _ => self.umidade = v,
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != PINO_DADOS {
            return;
        }
        match (self.estado, nivel) {
            (Estado::Ocioso, Nivel::Baixo) => self.estado = Estado::MestreBaixo(t),
            (Estado::MestreBaixo(desde), Nivel::Alto) => {
                if t - desde >= INICIO_MIN {
                    self.estado = Estado::Respondendo;
                    self.agendar_resposta(t);
                } else {
                    self.estado = Estado::Ocioso;
                }
            }
            // durante a resposta o nível do fio é o que nós mesmos dirigimos: ignora
            _ => {}
        }
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.agenda.emitir_ate(ate, saidas);
        if self.estado == Estado::Respondendo && self.agenda.vazia() {
            self.estado = Estado::Ocioso;
            self.leituras += 1;
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }
}
