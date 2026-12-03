//! `BancadaRadio`: vários chips de rádio no mesmo ar, cada um ligado direto a um "MCU" (quem
//! escreve o teste). É o integrador mínimo: mostra a ordem certa de chamar peça e ar.
//!
//! Laço de `rodar_ate(fim)`:
//! 1. alvo = o mais cedo entre o fim da próxima transmissão no ar, o próximo temporizador de
//!    alguma peça e `fim`;
//! 2. avança as peças até o alvo e passa ao ar o que elas fizeram (`tirar_eventos_ar`);
//! 3. avança o ar até o alvo e entrega os quadros (`receber`), que podem gerar mais eventos;
//! 4. repete até não sobrar nada até `fim`.

use super::PecaRadio;
use crate::tipos::{EventoPeca, Nivel, Ns, Saida};
use ::radio::{Ar, ConfigAr, IdRadio};

struct Membro {
    id: IdRadio,
    peca: Box<dyn PecaRadio>,
    /// O que a peça dirige em cada pino.
    saidas: Vec<Saida>,
}

pub struct BancadaRadio {
    pub ar: Ar,
    t: Ns,
    membros: Vec<Membro>,
}

impl Default for BancadaRadio {
    fn default() -> Self {
        Self::nova(ConfigAr::default())
    }
}

impl BancadaRadio {
    pub fn nova(config: ConfigAr) -> Self {
        BancadaRadio {
            ar: Ar::novo(config),
            t: 0,
            membros: vec![],
        }
    }

    pub fn agora(&self) -> Ns {
        self.t
    }

    /// Põe um chip no ar, na posição `(x, y)` do Mapa. Devolve o índice do chip na bancada.
    pub fn adicionar(&mut self, nome: &str, x: f64, y: f64, peca: Box<dyn PecaRadio>) -> usize {
        let id = self.ar.adicionar(nome, x, y);
        let n = peca.pinos().len();
        self.membros.push(Membro {
            id,
            peca,
            saidas: vec![Saida::Solto; n],
        });
        self.membros.len() - 1
    }

    pub fn id_radio(&self, i: usize) -> IdRadio {
        self.membros[i].id
    }

    /// O chip `i` como o tipo concreto.
    pub fn peca<T: 'static>(&self, i: usize) -> Option<&T> {
        self.membros[i].peca.como_any().downcast_ref::<T>()
    }

    /// O "MCU" põe `nivel` no pino de entrada `pino` do chip `i`, agora.
    pub fn dirigir(&mut self, i: usize, pino: &str, nivel: Nivel) {
        let m = &mut self.membros[i];
        let idx = m
            .peca
            .indice_pino(pino)
            .unwrap_or_else(|| panic!("a peça {} não tem o pino {pino}", m.peca.tipo()));
        let mut out = vec![];
        m.peca.ao_mudar_pino(self.t, idx, nivel, &mut out);
        aplicar(m, out);
        self.passar_ao_ar();
    }

    /// O que o chip dirige no pino (`Solto` = alta impedância).
    pub fn saida(&self, i: usize, pino: &str) -> Saida {
        let m = &self.membros[i];
        let idx = m.peca.indice_pino(pino).expect(pino);
        m.saidas[idx]
    }

    /// Nível lido pelo MCU no pino do chip (solto = alto, como com pull-up).
    pub fn nivel(&self, i: usize, pino: &str) -> Nivel {
        Nivel::from(self.saida(i, pino) != Saida::Baixo)
    }

    pub fn avancar(&mut self, dt: Ns) {
        self.rodar_ate(self.t + dt);
    }

    pub fn rodar_ate(&mut self, fim: Ns) {
        loop {
            let proximo_peca = self
                .membros
                .iter()
                .filter_map(|m| m.peca.proximo_evento())
                .min();
            let proximo = [self.ar.proximo_evento(), proximo_peca]
                .into_iter()
                .flatten()
                .min();
            let alvo = match proximo {
                Some(p) if p <= fim => p.max(self.t),
                _ => fim.max(self.t),
            };
            for m in &mut self.membros {
                if m.peca.proximo_evento().is_some_and(|p| p <= alvo) {
                    let mut out = vec![];
                    m.peca.avancar(alvo, &mut out);
                    aplicar(m, out);
                }
            }
            self.t = alvo;
            self.passar_ao_ar();
            self.ar.avancar(alvo);
            for e in self.ar.tirar_entregas() {
                if let Some(m) = self.membros.iter_mut().find(|m| m.id == e.receptor) {
                    let mut out = vec![];
                    m.peca.receber(&e, &mut out);
                    aplicar(m, out);
                }
            }
            self.passar_ao_ar();
            let resta = self.ar.proximo_evento().is_some_and(|p| p <= fim)
                || self
                    .membros
                    .iter()
                    .any(|m| m.peca.proximo_evento().is_some_and(|p| p <= fim));
            if alvo >= fim && !resta {
                break;
            }
        }
    }

    fn passar_ao_ar(&mut self) {
        for m in &mut self.membros {
            for e in m.peca.tirar_eventos_ar() {
                self.ar.registrar(m.id, e);
            }
        }
    }
}

fn aplicar(m: &mut Membro, out: Vec<EventoPeca>) {
    for e in out {
        if let EventoPeca::Pino { pino, saida, .. } = e {
            if let Some(s) = m.saidas.get_mut(pino) {
                *s = saida;
            }
        }
    }
}
