//! Switch virtual (também o "ar" do AP): aprende MACs, entrega unicast e espalha broadcast.

use crate::quadro::{mac_de_grupo, Eth, Mac};
use std::collections::{BTreeMap, VecDeque};

/// Quadros que cada porta guarda antes de descartar (como o buffer de uma placa).
const FILA_MAX: usize = 1024;

/// Identificador de uma porta do switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Porta(pub usize);

struct PortaInfo {
    rotulo: String,
    fila: VecDeque<Vec<u8>>,
    ligada: bool,
    descartados: u64,
}

/// O switch.
#[derive(Default)]
pub struct Switch {
    portas: Vec<PortaInfo>,
    tabela: BTreeMap<Mac, Porta>,
}

impl Switch {
    pub fn nova_porta(&mut self, rotulo: &str) -> Porta {
        self.portas.push(PortaInfo {
            rotulo: rotulo.to_string(),
            fila: VecDeque::new(),
            ligada: true,
            descartados: 0,
        });
        Porta(self.portas.len() - 1)
    }

    pub fn rotulo(&self, p: Porta) -> &str {
        &self.portas[p.0].rotulo
    }

    /// Liga ou desliga a porta ("derrubar o Wi-Fi"). Desligada, não envia nem recebe.
    pub fn ligar(&mut self, p: Porta, ligada: bool) {
        self.portas[p.0].ligada = ligada;
        if !ligada {
            self.portas[p.0].fila.clear();
            self.tabela.retain(|_, q| *q != p);
        }
    }

    pub fn ligada(&self, p: Porta) -> bool {
        self.portas[p.0].ligada
    }

    /// Quantos quadros a porta perdeu por fila cheia.
    pub fn descartados(&self, p: Porta) -> u64 {
        self.portas[p.0].descartados
    }

    /// Porta onde o MAC foi visto por último.
    pub fn porta_do_mac(&self, mac: &Mac) -> Option<Porta> {
        self.tabela.get(mac).copied()
    }

    fn colocar(&mut self, p: Porta, quadro: &[u8]) {
        let info = &mut self.portas[p.0];
        if !info.ligada {
            return;
        }
        if info.fila.len() >= FILA_MAX {
            info.descartados += 1;
        } else {
            info.fila.push_back(quadro.to_vec());
        }
    }

    /// Um quadro entra pela porta `de`. Devolve as portas que o receberam.
    pub fn encaminhar(&mut self, de: Porta, quadro: &[u8]) -> Vec<Porta> {
        if !self.portas[de.0].ligada {
            return Vec::new();
        }
        let Some(eth) = Eth::ler(quadro) else {
            return Vec::new();
        };
        if !mac_de_grupo(&eth.origem) {
            self.tabela.insert(eth.origem, de);
        }
        let mut entregues = Vec::new();
        match self.tabela.get(&eth.destino).copied() {
            Some(p) if !mac_de_grupo(&eth.destino) => {
                if p != de {
                    self.colocar(p, quadro);
                    entregues.push(p);
                }
            }
            _ => {
                for i in 0..self.portas.len() {
                    let p = Porta(i);
                    if p != de && self.portas[i].ligada {
                        self.colocar(p, quadro);
                        entregues.push(p);
                    }
                }
            }
        }
        entregues
    }

    /// Entrega um quadro que veio de fora do switch (ponte) só a essa porta.
    pub fn entregar_direto(&mut self, p: Porta, quadro: &[u8]) {
        self.colocar(p, quadro);
    }

    pub fn receber(&mut self, p: Porta) -> Option<Vec<u8>> {
        self.portas[p.0].fila.pop_front()
    }

    pub fn pendentes(&self, p: Porta) -> usize {
        self.portas[p.0].fila.len()
    }

    pub fn total_pendentes(&self) -> usize {
        self.portas.iter().map(|p| p.fila.len()).sum()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::quadro::{montar_eth, BROADCAST};

    const A: Mac = [2, 0, 0, 0, 0, 1];
    const B: Mac = [2, 0, 0, 0, 0, 2];
    const C: Mac = [2, 0, 0, 0, 0, 3];

    #[test]
    fn broadcast_espalha_e_unicast_aprendido_vai_so_ao_destino() {
        let mut s = Switch::default();
        let (pa, pb, pc) = (s.nova_porta("a"), s.nova_porta("b"), s.nova_porta("c"));
        // A grita; B e C ouvem, A não ouve a si mesmo.
        let r = s.encaminhar(pa, &montar_eth(&BROADCAST, &A, 0x0800, b"x"));
        assert_eq!(r, vec![pb, pc]);
        assert!(s.receber(pa).is_none());
        // B responde para A: o switch já sabe onde A está.
        let r = s.encaminhar(pb, &montar_eth(&A, &B, 0x0800, b"y"));
        assert_eq!(r, vec![pa]);
        assert!(s.receber(pc).is_some()); // o broadcast de antes
        assert!(s.receber(pc).is_none()); // o unicast não vazou para C
                                          // destino desconhecido espalha
        let r = s.encaminhar(pa, &montar_eth(&C, &A, 0x0800, b"z"));
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn porta_desligada_nao_manda_nem_recebe() {
        let mut s = Switch::default();
        let (pa, pb) = (s.nova_porta("a"), s.nova_porta("b"));
        s.ligar(pb, false);
        assert!(s
            .encaminhar(pa, &montar_eth(&BROADCAST, &A, 0x0800, b"x"))
            .is_empty());
        assert!(s
            .encaminhar(pb, &montar_eth(&BROADCAST, &B, 0x0800, b"x"))
            .is_empty());
        s.ligar(pb, true);
        assert_eq!(
            s.encaminhar(pa, &montar_eth(&BROADCAST, &A, 0x0800, b"x")),
            vec![pb]
        );
    }

    #[test]
    fn fila_cheia_descarta_e_conta() {
        let mut s = Switch::default();
        let (pa, pb) = (s.nova_porta("a"), s.nova_porta("b"));
        for _ in 0..FILA_MAX + 3 {
            s.encaminhar(pa, &montar_eth(&BROADCAST, &A, 0x0800, b"x"));
        }
        assert_eq!(s.pendentes(pb), FILA_MAX);
        assert_eq!(s.descartados(pb), 3);
    }
}
