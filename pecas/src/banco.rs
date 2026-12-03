//! Mini-circuito digital para testar peças sem o núcleo do emulador.
//!
//! Cada **rede** é um nó: o "MCU" (quem escreve o teste) e os pinos das peças ligados a ela
//! dirigem `Solto`/`Baixo`/`Alto`. O nível da rede é: `Baixo` se alguém dirige baixo; senão
//! `Alto` se alguém dirige alto; senão (todos soltos) `Alto` com pull-up e `Baixo` sem.
//! Dois drivers em conflito (um baixo e um alto) resolvem para `Baixo`; o banco não avisa.
//!
//! O banco cuida da ordem dos eventos: processa, em ordem de tempo, as ações do MCU, os
//! eventos que as peças geram e os temporizadores internos das peças (`proximo_evento`).
//!
//! Contatos internos (`EventoPeca::Chave`: botão, relé, teclado matricial) **juntam** as redes
//! dos dois pinos enquanto estão fechados: o nível sai de todos os drivers das redes unidas
//! (pull-up se alguma delas tiver).

use crate::tipos::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fonte {
    Mcu,
    Peca(usize, usize),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Acao {
    Dirigir {
        rede: usize,
        fonte: Fonte,
        saida: Saida,
    },
    Chave {
        peca: usize,
        a: usize,
        b: usize,
        fechada: bool,
    },
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Pendente {
    t: Ns,
    seq: u64,
    acao: Acao,
}

struct Rede {
    pull_up: bool,
    mcu: Saida,
    pecas: Vec<(usize, usize, Saida)>,
    nivel: Nivel,
    historico: Vec<(Ns, Nivel)>,
}

impl Rede {
    /// `Some(Baixo)` se alguém dirige baixo; `Some(Alto)` se alguém dirige alto; `None` se
    /// todos estão soltos.
    fn dirigido(&self) -> Option<Nivel> {
        let todos = std::iter::once(self.mcu).chain(self.pecas.iter().map(|p| p.2));
        let mut alto = false;
        for s in todos {
            match s {
                Saida::Baixo => return Some(Nivel::Baixo),
                Saida::Alto => alto = true,
                Saida::Solto => {}
            }
        }
        alto.then_some(Nivel::Alto)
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
    /// Contatos fechados agora: (peça, pino a, pino b).
    fechados: Vec<(usize, usize, usize)>,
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
            fechados: vec![],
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

    /// A peça `i` como o tipo concreto `T`, mutável (para chamar métodos como
    /// `Uart::enviar`). Os eventos gerados devem ser entregues com `entregar`.
    pub fn peca_como_mut<T: 'static>(&mut self, i: usize) -> Option<&mut T> {
        self.pecas[i].como_any_mut()?.downcast_mut::<T>()
    }

    /// Entrega ao banco eventos que uma peça gerou fora do fluxo normal (por um método do
    /// tipo concreto) e processa o que vencer agora.
    pub fn entregar(&mut self, peca: usize, saidas: Vec<EventoPeca>) {
        self.absorver(peca, saidas);
        let t = self.t;
        self.rodar_ate(t);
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
        self.empurrar(
            self.t,
            Acao::Dirigir {
                rede,
                fonte: Fonte::Mcu,
                saida,
            },
        );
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

    fn empurrar(&mut self, t: Ns, acao: Acao) {
        self.seq += 1;
        self.fila.push(Reverse(Pendente {
            t,
            seq: self.seq,
            acao,
        }));
    }

    /// Rede onde está ligado o pino `pino` da peça `peca`.
    fn rede_do_pino(&self, peca: usize, pino: usize) -> Option<usize> {
        self.redes
            .iter()
            .position(|r| r.pecas.iter().any(|p| p.0 == peca && p.1 == pino))
    }

    /// Recebe o que uma peça gerou: pinos e contatos viram eventos na fila.
    fn absorver(&mut self, peca: usize, saidas: Vec<EventoPeca>) {
        for e in saidas {
            match e {
                EventoPeca::Pino { t, pino, saida } => {
                    if let Some(rede) = self.rede_do_pino(peca, pino) {
                        let fonte = Fonte::Peca(peca, pino);
                        self.empurrar(t.max(self.t), Acao::Dirigir { rede, fonte, saida });
                    }
                }
                EventoPeca::Chave { t, a, b, fechada } => self.empurrar(
                    t.max(self.t),
                    Acao::Chave {
                        peca,
                        a,
                        b,
                        fechada,
                    },
                ),
            }
        }
    }

    fn aplicar(&mut self, p: Pendente) {
        let t = p.t;
        match p.acao {
            Acao::Dirigir { rede, fonte, saida } => {
                let r = &mut self.redes[rede];
                match fonte {
                    Fonte::Mcu => r.mcu = saida,
                    Fonte::Peca(i, pino) => {
                        if let Some(x) = r.pecas.iter_mut().find(|x| x.0 == i && x.1 == pino) {
                            x.2 = saida;
                        }
                    }
                }
                self.reavaliar(t, &[rede]);
            }
            Acao::Chave {
                peca,
                a,
                b,
                fechada,
            } => {
                self.chaves.push(MudancaChave {
                    t,
                    peca,
                    a,
                    b,
                    fechada,
                });
                let par = (peca, a.min(b), a.max(b));
                let ja = self.fechados.contains(&par);
                if fechada == ja {
                    return;
                }
                if fechada {
                    self.fechados.push(par);
                } else {
                    self.fechados.retain(|x| *x != par);
                }
                let afetadas: Vec<usize> = [a, b]
                    .iter()
                    .filter_map(|&pino| self.rede_do_pino(peca, pino))
                    .collect();
                self.reavaliar(t, &afetadas);
            }
        }
    }

    /// Redes unidas a `inicio` por contatos fechados (inclui `inicio`).
    fn grupo(&self, inicio: usize) -> Vec<usize> {
        let mut grupo = vec![inicio];
        let mut i = 0;
        while i < grupo.len() {
            let r = grupo[i];
            for &(peca, a, b) in &self.fechados {
                let (ra, rb) = (self.rede_do_pino(peca, a), self.rede_do_pino(peca, b));
                for (x, y) in [(ra, rb), (rb, ra)] {
                    if x == Some(r) {
                        if let Some(y) = y {
                            if !grupo.contains(&y) {
                                grupo.push(y);
                            }
                        }
                    }
                }
            }
            i += 1;
        }
        grupo
    }

    /// Recalcula o nível das redes (e das unidas a elas) e avisa as peças do que mudou.
    fn reavaliar(&mut self, t: Ns, redes: &[usize]) {
        let mut mudaram = vec![];
        let mut vistas: Vec<usize> = vec![];
        for &r in redes {
            if vistas.contains(&r) {
                continue;
            }
            let grupo = if self.fechados.is_empty() {
                vec![r]
            } else {
                self.grupo(r)
            };
            vistas.extend(&grupo);
            let mut nivel = None;
            for &g in &grupo {
                match self.redes[g].dirigido() {
                    Some(Nivel::Baixo) => {
                        nivel = Some(Nivel::Baixo);
                        break;
                    }
                    Some(Nivel::Alto) => nivel = Some(Nivel::Alto),
                    None => {}
                }
            }
            let pull_up = grupo.iter().any(|&g| self.redes[g].pull_up);
            let novo = nivel.unwrap_or(Nivel::from(pull_up));
            for g in grupo {
                let rede = &mut self.redes[g];
                if rede.nivel != novo {
                    rede.nivel = novo;
                    rede.historico.push((t, novo));
                    mudaram.push(g);
                }
            }
        }
        for g in mudaram {
            let novo = self.redes[g].nivel;
            let ligados: Vec<(usize, usize)> =
                self.redes[g].pecas.iter().map(|x| (x.0, x.1)).collect();
            for (i, pino) in ligados {
                let mut saidas = vec![];
                self.pecas[i].ao_mudar_pino(t, pino, novo, &mut saidas);
                self.absorver(i, saidas);
            }
        }
    }
}
