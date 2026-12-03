//! Fila de eventos futuros de uma peça (respostas com tempo, como o DHT22 e o HC-SR04).

use crate::tipos::{EventoPeca, Ns};

#[derive(Default)]
pub struct Agenda {
    itens: Vec<EventoPeca>,
}

impl Agenda {
    /// Insere mantendo a ordem por tempo (estável: empates saem na ordem de chegada).
    pub fn agendar(&mut self, e: EventoPeca) {
        let pos = self.itens.partition_point(|x| x.t() <= e.t());
        self.itens.insert(pos, e);
    }

    pub fn limpar(&mut self) {
        self.itens.clear();
    }

    pub fn vazia(&self) -> bool {
        self.itens.is_empty()
    }

    pub fn proximo(&self) -> Option<Ns> {
        self.itens.first().map(|e| e.t())
    }

    /// Move para `saidas` tudo o que vence até `ate`. Devolve quantos saíram.
    pub fn emitir_ate(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) -> usize {
        let n = self.itens.partition_point(|x| x.t() <= ate);
        saidas.extend(self.itens.drain(..n));
        n
    }
}
