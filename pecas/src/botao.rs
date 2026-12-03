//! Botão (push button): `pressionado` = 1 fecha o contato entre os pinos 1 e 2. Com
//! `bounce_ms` > 0 o contato oscila antes de assentar (5 transições em `bounce_ms`), como um
//! botão real; use para testar debounce no firmware.

use crate::agenda::Agenda;
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "botao",
    nome: "Botão (push button)",
    pinos: &["1", "2"],
    propriedades: &[
        InfoPropriedade {
            nome: "pressionado",
            padrao: 0.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = apertado (contato fechado).",
        },
        InfoPropriedade {
            nome: "bounce_ms",
            padrao: 5.0,
            min: 0.0,
            max: 50.0,
            unidade: "ms",
            descricao: "Duração da oscilação do contato ao apertar/soltar (0 = sem oscilação).",
        },
    ],
    criar: || Box::new(Botao::novo()),
};

/// Instantes das transições, em fração de `bounce_ms`; a última é o estado final.
const RICOCHETE: [f64; 5] = [0.0, 0.1, 0.25, 0.4, 0.6];

pub struct Botao {
    pressionado: bool,
    bounce_ms: f64,
    agenda: Agenda,
}

impl Botao {
    pub fn novo() -> Self {
        Botao {
            pressionado: false,
            bounce_ms: 5.0,
            agenda: Agenda::default(),
        }
    }

    pub fn pressionado(&self) -> bool {
        self.pressionado
    }
}

impl Peca for Botao {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "pressionado" => Some(f64::from(u8::from(self.pressionado))),
            "bounce_ms" => Some(self.bounce_ms),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        saidas: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO, nome, valor)?;
        if nome == "bounce_ms" {
            self.bounce_ms = v;
            return Ok(());
        }
        let novo = v >= 0.5;
        if novo == self.pressionado {
            return Ok(());
        }
        self.pressionado = novo;
        self.agenda.limpar();
        if self.bounce_ms <= 0.0 {
            saidas.push(EventoPeca::Chave {
                t,
                a: 0,
                b: 1,
                fechada: novo,
            });
        } else {
            for (i, f) in RICOCHETE.iter().enumerate() {
                let fechada = if i % 2 == 0 { novo } else { !novo };
                let quando = t + (f * self.bounce_ms * MS as f64) as Ns;
                self.agenda.agendar(EventoPeca::Chave {
                    t: quando,
                    a: 0,
                    b: 1,
                    fechada,
                });
            }
            // a primeira transição é imediata
            self.agenda.emitir_ate(t, saidas);
        }
        Ok(())
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.agenda.emitir_ate(ate, saidas);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Ligado(self.pressionado)
    }
}
