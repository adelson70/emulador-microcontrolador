//! Módulo relé: o pino IN aciona a bobina; depois de `atraso_ms` (tempo mecânico) o contato
//! COM troca de NC para NO. Padrão: aciona com IN alto; `ativo_em_baixo = 1` para módulos
//! comuns de bobina com optoacoplador (aciona com IN baixo).

use crate::agenda::Agenda;
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "rele",
    nome: "Módulo relé",
    pinos: &["VCC", "GND", "IN", "NC", "COM", "NO"],
    propriedades: &[
        InfoPropriedade {
            nome: "ativo_em_baixo",
            padrao: 0.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = aciona com IN em nível baixo.",
        },
        InfoPropriedade {
            nome: "atraso_ms",
            padrao: 5.0,
            min: 0.0,
            max: 100.0,
            unidade: "ms",
            descricao: "Tempo mecânico até o contato trocar.",
        },
    ],
    criar: || Box::new(Rele::novo()),
};

const IN: usize = 2;
const NC: usize = 3;
const COM: usize = 4;
const NO: usize = 5;

pub struct Rele {
    ativo_em_baixo: bool,
    atraso_ms: f64,
    bobina: bool,
    contato_no: bool,
    agenda: Agenda,
}

impl Rele {
    pub fn novo() -> Self {
        Rele {
            ativo_em_baixo: false,
            atraso_ms: 5.0,
            bobina: false,
            contato_no: false,
            agenda: Agenda::default(),
        }
    }

    /// A bobina está acionada?
    pub fn bobina(&self) -> bool {
        self.bobina
    }

    /// COM está ligado a NO (contato já trocou)?
    pub fn contato_no(&self) -> bool {
        self.contato_no
    }
}

impl Peca for Rele {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "ativo_em_baixo" => Some(f64::from(u8::from(self.ativo_em_baixo))),
            "atraso_ms" => Some(self.atraso_ms),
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
        if nome == "ativo_em_baixo" {
            self.ativo_em_baixo = v >= 0.5;
        } else {
            self.atraso_ms = v;
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != IN {
            return;
        }
        let nova = nivel.alto() != self.ativo_em_baixo;
        if nova == self.bobina {
            return;
        }
        self.bobina = nova;
        let quando = t + (self.atraso_ms * MS as f64) as Ns;
        // uma troca pendente em sentido contrário é cancelada pela nova ordem
        self.agenda.limpar();
        self.agenda.agendar(EventoPeca::Chave {
            t: quando,
            a: COM,
            b: NO,
            fechada: nova,
        });
        self.agenda.agendar(EventoPeca::Chave {
            t: quando,
            a: COM,
            b: NC,
            fechada: !nova,
        });
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        let antes = saidas.len();
        self.agenda.emitir_ate(ate, saidas);
        for e in &saidas[antes..] {
            if let EventoPeca::Chave { b: NO, fechada, .. } = e {
                self.contato_no = *fechada;
            }
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Ligado(self.contato_no)
    }
}
