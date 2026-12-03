//! Estação: um host cliente com pilha TCP/IP de verdade (smoltcp) e cliente DHCP.
//!
//! É o "PC virtual" do laboratório e também o jeito de testar a rede sem um ESP32: pega IP por
//! DHCP, manda UDP, abre TCP. O ESP32 emulado usa o mesmo caminho de quadros pela `Porta`.

use crate::pilha::Pilha;
use crate::quadro::Mac;
use smoltcp::iface::SocketHandle;
use smoltcp::socket::{dhcpv4, tcp, udp};
use smoltcp::wire::{IpAddress, IpCidr, IpEndpoint};
use std::net::Ipv4Addr;

const PRIMEIRA_PORTA_EFEMERA: u16 = 49_152;

pub struct Estacao {
    pub nome: String,
    pub pilha: Pilha,
    dhcp: SocketHandle,
    ip: Option<Ipv4Addr>,
    roteador: Option<Ipv4Addr>,
    dns: Option<Ipv4Addr>,
    proxima_porta: u16,
}

impl Estacao {
    pub fn nova(nome: &str, mac: Mac, agora_us: u64) -> Self {
        let mut pilha = Pilha::nova(mac, None, None, false, agora_us);
        let dhcp = pilha.sockets.add(dhcpv4::Socket::new());
        Estacao {
            nome: nome.to_string(),
            pilha,
            dhcp,
            ip: None,
            roteador: None,
            dns: None,
            proxima_porta: PRIMEIRA_PORTA_EFEMERA,
        }
    }

    pub fn mac(&self) -> Mac {
        self.pilha.mac
    }

    /// IP recebido por DHCP (ou `None`).
    pub fn ip(&self) -> Option<Ipv4Addr> {
        self.ip
    }

    pub fn roteador(&self) -> Option<Ipv4Addr> {
        self.roteador
    }

    pub fn dns(&self) -> Option<Ipv4Addr> {
        self.dns
    }

    pub fn entrada(&mut self, quadro: Vec<u8>) {
        self.pilha.entrada(quadro);
    }

    pub fn poll(&mut self, agora_us: u64) -> Vec<Vec<u8>> {
        let mut quadros = self.pilha.poll(agora_us);
        let evento = self
            .pilha
            .sockets
            .get_mut::<dhcpv4::Socket>(self.dhcp)
            .poll();
        match evento {
            Some(dhcpv4::Event::Configured(c)) => {
                self.ip = Some(c.address.address());
                self.roteador = c.router;
                self.dns = c.dns_servers.first().copied();
                let cidr = IpCidr::Ipv4(c.address);
                self.pilha.iface.update_ip_addrs(|a| {
                    a.clear();
                    let _ = a.push(cidr);
                });
                match c.router {
                    Some(r) => {
                        let _ = self.pilha.iface.routes_mut().add_default_ipv4_route(r);
                    }
                    None => {
                        self.pilha.iface.routes_mut().remove_default_ipv4_route();
                    }
                }
            }
            Some(dhcpv4::Event::Deconfigured) => {
                self.ip = None;
                self.roteador = None;
                self.pilha.iface.update_ip_addrs(|a| a.clear());
                self.pilha.iface.routes_mut().remove_default_ipv4_route();
            }
            None => {}
        }
        quadros.extend(self.pilha.poll(agora_us));
        quadros
    }

    // --- UDP ---

    pub fn udp_abrir(&mut self, porta: u16) -> SocketHandle {
        let mut s = udp::Socket::new(
            udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 8192]),
            udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 8192]),
        );
        let _ = s.bind(porta);
        self.pilha.sockets.add(s)
    }

    pub fn udp_enviar(&mut self, h: SocketHandle, ip: Ipv4Addr, porta: u16, dados: &[u8]) -> bool {
        let s = self.pilha.sockets.get_mut::<udp::Socket>(h);
        s.send_slice(dados, IpEndpoint::new(IpAddress::Ipv4(ip), porta))
            .is_ok()
    }

    /// Próximo datagrama recebido: `(ip, porta, dados)`.
    pub fn udp_receber(&mut self, h: SocketHandle) -> Option<(Ipv4Addr, u16, Vec<u8>)> {
        let s = self.pilha.sockets.get_mut::<udp::Socket>(h);
        let (dados, meta) = s.recv().ok()?;
        let IpAddress::Ipv4(ip) = meta.endpoint.addr;
        Some((ip, meta.endpoint.port, dados.to_vec()))
    }

    // --- TCP ---

    /// Abre conexão para `ip:porta`.
    pub fn tcp_conectar(&mut self, ip: Ipv4Addr, porta: u16) -> Result<SocketHandle, String> {
        let local = self.proxima_porta;
        self.proxima_porta = if local == u16::MAX {
            PRIMEIRA_PORTA_EFEMERA
        } else {
            local + 1
        };
        let mut s = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; 16 * 1024]),
            tcp::SocketBuffer::new(vec![0; 16 * 1024]),
        );
        s.connect(
            self.pilha.iface.context(),
            (IpAddress::Ipv4(ip), porta),
            local,
        )
        .map_err(|e| format!("{e:?}"))?;
        Ok(self.pilha.sockets.add(s))
    }

    /// Conexão estabelecida e pronta para enviar.
    pub fn tcp_aberta(&mut self, h: SocketHandle) -> bool {
        self.pilha.sockets.get_mut::<tcp::Socket>(h).state() == tcp::State::Established
    }

    /// Conexão acabou (fechada ou resetada).
    pub fn tcp_encerrada(&mut self, h: SocketHandle) -> bool {
        matches!(
            self.pilha.sockets.get_mut::<tcp::Socket>(h).state(),
            tcp::State::Closed | tcp::State::TimeWait
        )
    }

    pub fn tcp_enviar(&mut self, h: SocketHandle, dados: &[u8]) -> usize {
        self.pilha
            .sockets
            .get_mut::<tcp::Socket>(h)
            .send_slice(dados)
            .unwrap_or(0)
    }

    /// Tudo que já chegou.
    pub fn tcp_ler(&mut self, h: SocketHandle) -> Vec<u8> {
        let s = self.pilha.sockets.get_mut::<tcp::Socket>(h);
        let mut tudo = Vec::new();
        let mut buf = [0u8; 2048];
        while s.can_recv() {
            match s.recv_slice(&mut buf) {
                Ok(n) if n > 0 => tudo.extend_from_slice(&buf[..n]),
                _ => break,
            }
        }
        tudo
    }

    /// O outro lado já fechou e não há mais nada para ler.
    pub fn tcp_fim_de_dados(&mut self, h: SocketHandle) -> bool {
        let s = self.pilha.sockets.get_mut::<tcp::Socket>(h);
        !s.may_recv() && !s.can_recv()
    }

    pub fn tcp_fechar(&mut self, h: SocketHandle) {
        self.pilha.sockets.get_mut::<tcp::Socket>(h).close();
    }
}
