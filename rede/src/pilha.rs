//! Pilha TCP/IP em espaço de usuário (smoltcp, 0BSD) ligada a filas de quadros Ethernet.
//!
//! Cada host interno da rede virtual (roteador, broker, servidor HTTP, PC virtual) tem a sua:
//! quadros entram por `entrada` e saem de `poll`. Nada de socket do sistema aqui.

use crate::quadro::Mac;
use smoltcp::iface::{Config, Interface, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpCidr};
use std::collections::VecDeque;
use std::net::Ipv4Addr;

/// MTU Ethernet com cabeçalho (1500 de carga + 14).
const MTU: usize = 1514;
/// Quadros que cabem em cada fila antes de descartar (como um buffer de placa).
const FILA_MAX: usize = 512;

/// Dispositivo de camada 2 que só enfileira.
#[derive(Default)]
pub struct FilaDisp {
    rx: VecDeque<Vec<u8>>,
    tx: VecDeque<Vec<u8>>,
}

pub struct Rx(Vec<u8>);
pub struct Tx<'a>(&'a mut VecDeque<Vec<u8>>);

impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0u8; len];
        let r = f(&mut b);
        if self.0.len() < FILA_MAX {
            self.0.push_back(b);
        }
        r
    }
}

impl Device for FilaDisp {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _t: Instant) -> Option<(Rx, Tx<'_>)> {
        let q = self.rx.pop_front()?;
        Some((Rx(q), Tx(&mut self.tx)))
    }

    fn transmit(&mut self, _t: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.tx))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = MTU;
        c
    }
}

/// Instante do smoltcp a partir dos microssegundos da simulação.
pub fn instante(us: u64) -> Instant {
    Instant::from_micros(us as i64)
}

/// A pilha de um host.
pub struct Pilha {
    pub iface: Interface,
    pub disp: FilaDisp,
    pub sockets: SocketSet<'static>,
    pub mac: Mac,
}

impl Pilha {
    /// `ip` com o prefixo (24 = máscara /24). `rota_padrao` e `qualquer_ip` (aceitar pacotes
    /// para qualquer destino, usado pelo NAT) são opcionais.
    pub fn nova(
        mac: Mac,
        ip: Option<(Ipv4Addr, u8)>,
        rota_padrao: Option<Ipv4Addr>,
        qualquer_ip: bool,
        agora_us: u64,
    ) -> Self {
        let mut disp = FilaDisp::default();
        let mut cfg = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac)));
        // Semente fixa a partir do MAC: a simulação se repete igual.
        cfg.random_seed = mac.iter().fold(0x9e37_79b9_7f4a_7c15u64, |a, b| {
            a.rotate_left(8) ^ u64::from(*b)
        });
        let mut iface = Interface::new(cfg, &mut disp, instante(agora_us));
        if let Some((ip, prefixo)) = ip {
            iface.update_ip_addrs(|a| {
                let _ = a.push(IpCidr::new(ip.into(), prefixo));
            });
        }
        if let Some(r) = rota_padrao {
            let _ = iface.routes_mut().add_default_ipv4_route(r);
        }
        iface.set_any_ip(qualquer_ip);
        Pilha {
            iface,
            disp,
            sockets: SocketSet::new(Vec::new()),
            mac,
        }
    }

    /// Entrega um quadro Ethernet à pilha.
    pub fn entrada(&mut self, quadro: Vec<u8>) {
        if self.disp.rx.len() < FILA_MAX {
            self.disp.rx.push_back(quadro);
        }
    }

    /// Roda a pilha e devolve os quadros que ela quer enviar.
    pub fn poll(&mut self, agora_us: u64) -> Vec<Vec<u8>> {
        // Duas voltas: a segunda pega o que a primeira liberou (ACKs, janelas).
        for _ in 0..2 {
            self.iface
                .poll(instante(agora_us), &mut self.disp, &mut self.sockets);
        }
        self.disp.tx.drain(..).collect()
    }

    pub fn tem_quadro_pendente(&self) -> bool {
        !self.disp.rx.is_empty()
    }
}
