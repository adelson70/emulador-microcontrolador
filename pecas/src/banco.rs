//! Mini-circuito digital para testar peças sem o núcleo do emulador.
//!
//! Cada **rede** é um nó: o "MCU" (quem escreve o teste) e os pinos das peças ligados a ela
//! dirigem `Solto`/`Baixo`/`Alto`. O nível da rede é: `Baixo` se alguém dirige baixo; senão
//! `Alto` se alguém dirige alto; senão (todos soltos) `Alto` com pull-up e `Baixo` sem.
//! Dois drivers em conflito (um baixo e um alto) resolvem para `Baixo`; o banco não avisa.
//!
//! O banco cuida da ordem dos eventos: processa, em ordem de tempo, as ações do MCU, os
//! eventos que as peças geram e os temporizadores internos das peças (`proximo_evento`).

use crate::tipos::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fonte {
    Mcu,
    Peca(usize, usize),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Pendente {
    t: Ns,
    seq: u64,
    rede: usize,
    fonte: Fonte,
    saida: Saida,
}

struct Rede {
    pull_up: bool,
    mcu: Saida,
    pecas: Vec<(usize, usize, Saida)>,
    nivel: Nivel,
    historico: Vec<(Ns, Nivel)>,
}

impl Rede {
    fn resolver(&self) -> Nivel {
        let todos = std::iter::once(self.mcu).chain(self.pecas.iter().map(|p| p.2));
        let mut alto = false;
        for s in todos {
            match s {
                Saida::Baixo => return Nivel::Baixo,
                Saida::Alto => alto = true,
                Saida::Solto => {}
            }
        }
        Nivel::from(alto || self.pull_up)
    }
}

/// Registro de um contato interno (botão, relé) que mudou.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MudancaChave {
    pub t: Ns,
    pub peca: usize,
    pub a: usize,
    pub b: usize,
    pub fechada: bool,
}

pub struct Banco {
    t: Ns,
    pecas: Vec<Box<dyn Peca>>,
    redes: Vec<Rede>,
    fila: BinaryHeap<Reverse<Pendente>>,
    seq: u64,
    chaves: Vec<MudancaChave>,
}

impl Default for Banco {
    fn default() -> Self {
        Self::novo()
    }
}

impl Banco {
    pub fn novo() -> Self {
        Banco {
            t: 0,
            pecas: vec![],
            redes: vec![],
            fila: BinaryHeap::new(),
            seq: 0,
            chaves: vec![],
        }
    }

    /// Hora atual em ns.
    pub fn agora(&self) -> Ns {
        self.t
    }

    pub fn adicionar_peca(&mut self, p: Box<dyn Peca>) -> usize {
        self.pecas.push(p);
        self.pecas.len() - 1
    }

    pub fn peca(&self, i: usize) -> &dyn Peca {
        self.pecas[i].as_ref()
    }

    /// A peça `i` como o tipo concreto `T` (None se for de outro tipo).
    pub fn peca_como<T: 'static>(&self, i: usize) -> Option<&T> {
        self.pecas[i].como_any().downcast_ref::<T>()
    }

    /// Nova rede; `pull_up` = resistor de pull-up (I2C, DHT22…).
    pub fn criar_rede(&mut self, pull_up: bool) -> usize {
        let nivel = Nivel::from(pull_up);
        self.redes.push(Rede {
            pull_up,
            mcu: Saida::Solto,
            pecas: vec![],
            nivel,
            historico: vec![(0, nivel)],
        });
        self.redes.len() - 1
    }

    /// Liga o pino `pino` (pelo nome) da peça `peca` à rede.
    pub fn ligar(&mut self, rede: usize, peca: usize, pino: &str) {
        let idx = self.pecas[peca]
            .indice_pino(pino)
            .unwrap_or_else(|| panic!("a peça {} não tem o pino {pino}", self.pecas[peca].tipo()));
        self.redes[rede].pecas.push((peca, idx, Saida::Solto));
    }

    /// O "MCU" passa a dirigir a rede, agora.
    pub fn mcu_dirigir(&mut self, rede: usize, saida: Saida) {
        self.empurrar(self.t, rede, Fonte::Mcu, saida);
        self.rodar_ate(self.t);
    }

    /// O "MCU" muda uma propriedade de peça (apertar botão, mudar temperatura…), agora.
    pub fn definir_propriedade(
        &mut self,
        peca: usize,
        nome: &str,
        valor: f64,
    ) -> Result<(), String> {
        let mut saidas = vec![];
        let t = self.t;
        self.pecas[peca].definir_propriedade(t, nome, valor, &mut saidas)?;
        self.absorver(peca, saidas);
        self.rodar_ate(t);
        Ok(())
    }

    pub fn nivel(&self, rede: usize) -> Nivel {
        self.redes[rede].nivel
    }

    /// Nível da rede em `t` (para o "MCU" amostrar o passado).
    pub fn nivel_em(&self, rede: usize, t: Ns) -> Nivel {
        let h = &self.redes[rede].historico;
        let i = h.partition_point(|(ht, _)| *ht <= t);
        h[i.saturating_sub(1)].1
    }

    /// Todas as transições da rede: `(t, novo nível)`; a primeira é o nível inicial em 0.
    pub fn historico(&self, rede: usize) -> &[(Ns, Nivel)] {
        &self.redes[rede].historico
    }

    pub fn chaves(&self) -> &[MudancaChave] {
        &self.chaves
    }

    /// O contato `a`–`b` da peça está fechado? (último evento visto; aberto se nunca houve)
    pub fn chave_fechada(&self, peca: usize, a: usize, b: usize) -> bool {
        self.chaves
            .iter()
            .rev()
            .find(|c| c.peca == peca && c.a == a && c.b == b)
            .is_some_and(|c| c.fechada)
    }

    /// Avança o relógio `dt` ns processando tudo o que acontecer.
    pub fn avancar(&mut self, dt: Ns) {
        self.rodar_ate(self.t + dt);
    }

    pub fn rodar_ate(&mut self, fim: Ns) {
        loop {
            let da_fila = self.fila.peek().map(|r| r.0.t);
            let da_peca = self
                .pecas
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.proximo_evento().map(|t| (t, i)))
                .min();
            // temporizador de peça primeiro em caso de empate
            let usar_peca = match (da_fila, da_peca) {
                (_, Some((tp, _))) if da_fila.is_none_or(|tf| tp <= tf) => Some(tp),
                _ => None,
            };
            if let Some(tp) = usar_peca {
                if tp > fim {
                    break;
                }
                let (_, i) = da_peca.unwrap();
                self.t = self.t.max(tp);
                let mut saidas = vec![];
                self.pecas[i].avancar(tp, &mut saidas);
                self.absorver(i, saidas);
            } else if let Some(tf) = da_fila {
                if tf > fim {
                    break;
                }
                let p = self.fila.pop().unwrap().0;
                self.t = self.t.max(p.t);
                self.aplicar(p);
            } else {
                break;
            }
        }
        self.t = self.t.max(fim);
    }

    fn empurrar(&mut self, t: Ns, rede: usize, fonte: Fonte, saida: Saida) {
        self.seq += 1;
        self.fila.push(Reverse(Pendente {
            t,
            seq: self.seq,
            rede,
            fonte,
            saida,
        }));
    }

    /// Recebe o que uma peça gerou: pinos viram eventos na fila; chaves vão para o registro.
    fn absorver(&mut self, peca: usize, saidas: Vec<EventoPeca>) {
        for e in saidas {
            match e {
                EventoPeca::Pino { t, pino, saida } => {
                    let rede = self
                        .redes
                        .iter()
                        .position(|r| r.pecas.iter().any(|p| p.0 == peca && p.1 == pino));
                    if let Some(rede) = rede {
                        self.empurrar(t.max(self.t), rede, Fonte::Peca(peca, pino), saida);
                    }
                }
                EventoPeca::Chave { t, a, b, fechada } => self.chaves.push(MudancaChave {
                    t,
                    peca,
                    a,
                    b,
                    fechada,
                }),
            }
        }
    }

    fn aplicar(&mut self, p: Pendente) {
        let r = &mut self.redes[p.rede];
        match p.fonte {
            Fonte::Mcu => r.mcu = p.saida,
            Fonte::Peca(i, pino) => {
                if let Some(x) = r.pecas.iter_mut().find(|x| x.0 == i && x.1 == pino) {
                    x.2 = p.saida;
                }
            }
        }
        let novo = r.resolver();
        if novo == r.nivel {
            return;
        }
        r.nivel = novo;
        r.historico.push((p.t, novo));
        let ligados: Vec<(usize, usize)> = r.pecas.iter().map(|x| (x.0, x.1)).collect();
        for (i, pino) in ligados {
            let mut saidas = vec![];
            self.pecas[i].ao_mudar_pino(p.t, pino, novo, &mut saidas);
            self.absorver(i, saidas);
        }
    }
}
