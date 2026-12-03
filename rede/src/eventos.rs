//! Registro de eventos de pacote para o modo Simulação (D14): protocolo, origem, destino, instante.

use crate::quadro::{mac_texto, Eth, Ipv4, Tcp, Udp, ETH_ARP, ETH_IPV4};
use serde::Serialize;
use std::collections::VecDeque;

/// Protocolo mostrado ao usuário no modo Simulação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocolo {
    Arp,
    Dhcp,
    Dns,
    Icmp,
    Udp,
    Tcp,
    Http,
    Mqtt,
    EspNow,
    Outro,
}

impl Protocolo {
    pub fn nome(self) -> &'static str {
        match self {
            Protocolo::Arp => "ARP",
            Protocolo::Dhcp => "DHCP",
            Protocolo::Dns => "DNS",
            Protocolo::Icmp => "ICMP",
            Protocolo::Udp => "UDP",
            Protocolo::Tcp => "TCP",
            Protocolo::Http => "HTTP",
            Protocolo::Mqtt => "MQTT",
            Protocolo::EspNow => "ESP-NOW",
            Protocolo::Outro => "outro",
        }
    }
}

/// Um pacote que passou pelo switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoPacote {
    /// Instante da simulação, em microssegundos.
    pub instante_us: u64,
    pub protocolo: Protocolo,
    /// `ip:porta` quando há IP; senão o MAC.
    pub origem: String,
    pub destino: String,
    pub mac_origem: String,
    pub mac_destino: String,
    /// Bytes do quadro.
    pub tamanho: usize,
    /// Texto curto para a lista de eventos ("DHCP Offer", "GET /", "PUBLISH sala/temp").
    pub resumo: String,
}

/// Anel de eventos: guarda os últimos `capacidade` e conta os que saíram.
#[derive(Debug)]
pub struct Registro {
    eventos: VecDeque<EventoPacote>,
    capacidade: usize,
    descartados: u64,
    ligado: bool,
}

impl Registro {
    pub fn novo(capacidade: usize) -> Self {
        Registro {
            eventos: VecDeque::new(),
            capacidade: capacidade.max(1),
            descartados: 0,
            ligado: true,
        }
    }

    pub fn ligar(&mut self, ligado: bool) {
        self.ligado = ligado;
    }

    pub fn registrar(&mut self, evento: EventoPacote) {
        if !self.ligado {
            return;
        }
        if self.eventos.len() == self.capacidade {
            self.eventos.pop_front();
            self.descartados += 1;
        }
        self.eventos.push_back(evento);
    }

    pub fn eventos(&self) -> impl Iterator<Item = &EventoPacote> {
        self.eventos.iter()
    }

    pub fn len(&self) -> usize {
        self.eventos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.eventos.is_empty()
    }

    /// Quantos eventos antigos já saíram do anel.
    pub fn descartados(&self) -> u64 {
        self.descartados
    }

    /// Entrega e esvazia (para o modo Simulação consumir aos poucos).
    pub fn retirar(&mut self) -> Vec<EventoPacote> {
        self.eventos.drain(..).collect()
    }
}

/// Descreve um quadro Ethernet como evento; `None` se nem o cabeçalho cabe.
pub fn classificar(quadro: &[u8], instante_us: u64) -> Option<EventoPacote> {
    let eth = Eth::ler(quadro)?;
    let mac_o = mac_texto(&eth.origem);
    let mac_d = mac_texto(&eth.destino);
    let mut ev = EventoPacote {
        instante_us,
        protocolo: Protocolo::Outro,
        origem: mac_o.clone(),
        destino: mac_d.clone(),
        mac_origem: mac_o,
        mac_destino: mac_d,
        tamanho: quadro.len(),
        resumo: format!("ethertype 0x{:04x}", eth.tipo),
    };
    match eth.tipo {
        ETH_ARP if eth.carga.len() >= 28 => {
            let c = eth.carga;
            let pedido = u16::from_be_bytes([c[6], c[7]]) == 1;
            let ip_o = format!("{}.{}.{}.{}", c[14], c[15], c[16], c[17]);
            let ip_a = format!("{}.{}.{}.{}", c[24], c[25], c[26], c[27]);
            ev.protocolo = Protocolo::Arp;
            ev.resumo = if pedido {
                format!("quem tem {ip_a}? diga a {ip_o}")
            } else {
                format!("{ip_o} está em {}", mac_texto(&c[8..14]))
            };
        }
        ETH_IPV4 => {
            if let Some(ip) = Ipv4::ler(eth.carga) {
                ev.origem = ip.origem.to_string();
                ev.destino = ip.destino.to_string();
                match ip.protocolo {
                    1 => {
                        ev.protocolo = Protocolo::Icmp;
                        ev.resumo = match ip.carga.first() {
                            Some(8) => "ICMP echo (ping)".into(),
                            Some(0) => "ICMP echo reply".into(),
                            Some(t) => format!("ICMP tipo {t}"),
                            None => "ICMP".into(),
                        };
                    }
                    17 => {
                        if let Some(u) = Udp::ler(ip.carga) {
                            ev.origem = format!("{}:{}", ip.origem, u.porta_origem);
                            ev.destino = format!("{}:{}", ip.destino, u.porta_destino);
                            ev.protocolo = Protocolo::Udp;
                            ev.resumo = format!("UDP {} bytes", u.carga.len());
                            if u.porta_origem == 67
                                || u.porta_destino == 67
                                || u.porta_origem == 68
                                || u.porta_destino == 68
                            {
                                if let Some(t) = crate::dhcp::resumo(u.carga) {
                                    ev.protocolo = Protocolo::Dhcp;
                                    ev.resumo = t;
                                }
                            } else if u.porta_origem == 53 || u.porta_destino == 53 {
                                if let Some(t) = crate::dns::resumo(u.carga) {
                                    ev.protocolo = Protocolo::Dns;
                                    ev.resumo = t;
                                }
                            }
                        }
                    }
                    6 => {
                        if let Some(t) = Tcp::ler(ip.carga) {
                            ev.origem = format!("{}:{}", ip.origem, t.porta_origem);
                            ev.destino = format!("{}:{}", ip.destino, t.porta_destino);
                            ev.protocolo = Protocolo::Tcp;
                            ev.resumo = resumo_tcp(&t);
                            let mqtt = t.porta_origem == 1883 || t.porta_destino == 1883;
                            if !t.carga.is_empty() {
                                if mqtt {
                                    if let Some(r) = crate::mqtt::resumo(t.carga) {
                                        ev.protocolo = Protocolo::Mqtt;
                                        ev.resumo = r;
                                    }
                                } else if let Some(r) = crate::http::resumo(t.carga) {
                                    ev.protocolo = Protocolo::Http;
                                    ev.resumo = r;
                                }
                            }
                        }
                    }
                    p => ev.resumo = format!("IP protocolo {p}"),
                }
            }
        }
        _ => {}
    }
    Some(ev)
}

fn resumo_tcp(t: &Tcp) -> String {
    use crate::quadro::{TCP_ACK, TCP_FIN, TCP_RST, TCP_SYN};
    let mut f = Vec::new();
    for (bit, nome) in [
        (TCP_SYN, "SYN"),
        (TCP_ACK, "ACK"),
        (TCP_FIN, "FIN"),
        (TCP_RST, "RST"),
    ] {
        if t.flags & bit != 0 {
            f.push(nome);
        }
    }
    if t.carga.is_empty() {
        format!("TCP {}", f.join("+"))
    } else {
        format!("TCP {} bytes", t.carga.len())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::quadro::{quadro_arp, quadro_udp, BROADCAST};
    use std::net::Ipv4Addr;

    #[test]
    fn classifica_arp_e_udp() {
        let mac = [2, 0, 0, 0, 0, 1];
        let a = quadro_arp(
            1,
            &mac,
            Ipv4Addr::new(10, 0, 2, 15),
            &[0; 6],
            Ipv4Addr::new(10, 0, 2, 2),
        );
        let e = classificar(&a, 5).unwrap();
        assert_eq!(e.protocolo, Protocolo::Arp);
        assert_eq!(e.instante_us, 5);
        assert!(e.resumo.contains("10.0.2.2"));
        let u = quadro_udp(
            &BROADCAST,
            &mac,
            Ipv4Addr::new(10, 0, 2, 15),
            Ipv4Addr::new(10, 0, 2, 255),
            1000,
            2000,
            b"abc",
        );
        let e = classificar(&u, 9).unwrap();
        assert_eq!(e.protocolo, Protocolo::Udp);
        assert_eq!(e.origem, "10.0.2.15:1000");
        assert_eq!(e.destino, "10.0.2.255:2000");
    }

    #[test]
    fn anel_descarta_os_mais_antigos() {
        let mut r = Registro::novo(2);
        for i in 0..3u64 {
            r.registrar(EventoPacote {
                instante_us: i,
                protocolo: Protocolo::Udp,
                origem: String::new(),
                destino: String::new(),
                mac_origem: String::new(),
                mac_destino: String::new(),
                tamanho: 0,
                resumo: String::new(),
            });
        }
        assert_eq!(r.len(), 2);
        assert_eq!(r.descartados(), 1);
        assert_eq!(r.eventos().next().unwrap().instante_us, 1);
    }
}
