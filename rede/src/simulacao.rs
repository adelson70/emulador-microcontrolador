//! Modo Simulação (D14, estilo Packet Tracer): a rede segura cada quadro que passa no filtro de
//! protocolo numa fila, e só o entrega quando alguém pede um **passo**. Quadros fora do filtro
//! passam direto (acontecem, mas não aparecem na lista), como no Packet Tracer.
//!
//! A fila mora dentro da `Rede` porque é o switch que segura o quadro: `Rede::injetar` pergunta
//! aqui se deve reter. Quem para o relógio dos dispositivos é a camada de cima (`execucao`).

use crate::eventos::{EventoPacote, Protocolo};
use crate::switch::Porta;
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};

/// Quantos quadros a fila segura; passou disso, o mais antigo é solto sozinho (estado `solto`).
pub const LIMITE_FILA: usize = 1000;
/// Quantos eventos já entregues ficam para a lista.
pub const LIMITE_ENTREGUES: usize = 500;

/// Onde o evento está na simulação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoEvento {
    /// Na fila, esperando o passo.
    Retido,
    /// Entregue por um passo.
    Entregue,
    /// Solto sem passo (fila cheia ou modo desligado).
    Solto,
}

/// Um quadro do modo Simulação, com número próprio (cresce sempre).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoSimulacao {
    pub id: u64,
    pub estado: EstadoEvento,
    #[serde(flatten)]
    pub evento: EventoPacote,
}

#[derive(Debug)]
pub(crate) struct Retido {
    pub id: u64,
    pub porta: Porta,
    pub quadro: Vec<u8>,
    pub evento: EventoPacote,
}

/// Estado do modo Simulação de uma rede.
#[derive(Debug, Default)]
pub struct Simulacao {
    ativa: bool,
    /// `None` = todos os protocolos.
    filtro: Option<BTreeSet<Protocolo>>,
    pub(crate) fila: VecDeque<Retido>,
    entregues: VecDeque<EventoSimulacao>,
    proximo_id: u64,
}

impl Simulacao {
    pub fn ativa(&self) -> bool {
        self.ativa
    }

    pub fn filtro(&self) -> Option<Vec<Protocolo>> {
        self.filtro.as_ref().map(|f| f.iter().copied().collect())
    }

    pub(crate) fn ligar(&mut self, ativa: bool) {
        self.ativa = ativa;
    }

    pub(crate) fn definir_filtro(&mut self, filtro: Option<Vec<Protocolo>>) {
        self.filtro = filtro.map(|v| v.into_iter().collect());
    }

    /// O quadro deste protocolo fica na fila?
    pub(crate) fn retem(&self, p: Protocolo) -> bool {
        self.ativa && self.filtro.as_ref().is_none_or(|f| f.contains(&p))
    }

    /// Põe o quadro na fila. Devolve o que saiu por fila cheia (para o chamador entregar).
    pub(crate) fn reter(
        &mut self,
        porta: Porta,
        quadro: &[u8],
        evento: EventoPacote,
    ) -> Option<Retido> {
        self.proximo_id += 1;
        self.fila.push_back(Retido {
            id: self.proximo_id,
            porta,
            quadro: quadro.to_vec(),
            evento,
        });
        if self.fila.len() > LIMITE_FILA {
            let r = self.fila.pop_front()?;
            self.anotar(&r, EstadoEvento::Solto);
            return Some(r);
        }
        None
    }

    pub(crate) fn anotar(&mut self, r: &Retido, estado: EstadoEvento) -> EventoSimulacao {
        let ev = EventoSimulacao {
            id: r.id,
            estado,
            evento: r.evento.clone(),
        };
        if self.entregues.len() == LIMITE_ENTREGUES {
            self.entregues.pop_front();
        }
        self.entregues.push_back(ev.clone());
        ev
    }

    /// Quadros esperando o passo, do mais antigo ao mais novo.
    pub fn retidos(&self) -> Vec<EventoSimulacao> {
        self.fila
            .iter()
            .map(|r| EventoSimulacao {
                id: r.id,
                estado: EstadoEvento::Retido,
                evento: r.evento.clone(),
            })
            .collect()
    }

    /// Últimos eventos já entregues (ou soltos).
    pub fn entregues(&self) -> Vec<EventoSimulacao> {
        self.entregues.iter().cloned().collect()
    }
}

/// Lê o nome de um protocolo como o usuário escreve ("mqtt", "ESP-NOW", "espnow"…).
pub fn protocolo_de_nome(nome: &str) -> Option<Protocolo> {
    let n: String = nome
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    Some(match n.as_str() {
        "arp" => Protocolo::Arp,
        "dhcp" => Protocolo::Dhcp,
        "dns" => Protocolo::Dns,
        "icmp" | "ping" => Protocolo::Icmp,
        "udp" => Protocolo::Udp,
        "tcp" => Protocolo::Tcp,
        "http" => Protocolo::Http,
        "mqtt" => Protocolo::Mqtt,
        "espnow" => Protocolo::EspNow,
        "outro" | "outros" => Protocolo::Outro,
        _ => return None,
    })
}
