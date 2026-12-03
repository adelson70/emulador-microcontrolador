//! O roteador virtual: DHCP, DNS, NAT para a internet pelos sockets do PC e portas publicadas.
//!
//! Tem MAC e IP próprios (`base.2`, como em `laboratorio/src/rede.rs`) e uma pilha smoltcp com
//! "qualquer IP": um SYN para qualquer destino cai num socket que escuta naquela porta, e a
//! conexão é refeita para o destino real pelo PC (`Relay`). UDP vai direto por sockets do PC.
//!
//! Como no QEMU, o IP do roteador (`10.0.N.2`) dentro do laboratório é o próprio PC: um
//! dispositivo que abre `10.0.2.2:8080` fala com `127.0.0.1:8080` do PC.

use crate::dhcp::{ConfigDhcp, ServidorDhcp};
use crate::dns::{self, Resolvedor};
use crate::pilha::Pilha;
use crate::quadro::{quadro_udp, Eth, Ipv4, Mac, Tcp, Udp, BROADCAST, ETH_ARP, ETH_IPV4};
use crate::relay::Relay;
use smoltcp::iface::SocketHandle;
use smoltcp::socket::tcp::{Socket as TcpSocket, SocketBuffer, State};
use smoltcp::wire::{IpAddress, IpEndpoint, IpListenEndpoint};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, UdpSocket};

const BUFFER_TCP: usize = 32 * 1024;
const MAX_FLUXOS_TCP: usize = 128;
const MAX_FLUXOS_UDP: usize = 128;
const MAX_DNS_PENDENTES: usize = 32;
/// Remetentes distintos por porta UDP publicada. Acima disso, remetente novo é ignorado: no modo
/// Publicada a LAN manda UDP com qualquer origem e o mapa cresceria sem fim (EMU-SA-03).
pub const MAX_REMETENTES_UDP: usize = 256;
const UDP_OCIOSO_US: u64 = 60_000_000;
const PRIMEIRA_PORTA_GW: u16 = 40_000;

/// Quem pode abrir a porta publicada no PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alcance {
    /// Só o próprio PC (`127.0.0.1`).
    Local,
    /// Qualquer um na LAN (`0.0.0.0`). Só no modo Publicada.
    Lan,
}

/// Identificador de uma publicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IdPublicacao(pub u32);

struct PublicacaoTcp {
    alcance: Alcance,
    mac_alvo: Mac,
    porta_alvo: u16,
    escuta: TcpListener,
}

struct PublicacaoUdp {
    alcance: Alcance,
    mac_alvo: Mac,
    porta_alvo: u16,
    socket: UdpSocket,
    /// Remetente do PC -> porta do roteador usada para falar com o dispositivo.
    por_remetente: BTreeMap<SocketAddr, u16>,
    por_porta: BTreeMap<u16, SocketAddr>,
}

struct FluxoUdp {
    socket: UdpSocket,
    mac: Mac,
    ip: Ipv4Addr,
    porta: u16,
    destino: Ipv4Addr,
    porta_destino: u16,
    ultimo_us: u64,
}

struct ConsultaDns {
    mac: Mac,
    ip: Ipv4Addr,
    porta: u16,
    consulta: Vec<u8>,
    pergunta: dns::Pergunta,
}

/// Contadores para o painel e os testes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EstatisticasGateway {
    pub dhcp_ofertas: u64,
    pub dhcp_confirmacoes: u64,
    pub dns_respostas: u64,
    pub tcp_fluxos: u64,
    pub udp_fluxos: u64,
    pub publicadas_aceitas: u64,
}

/// Configuração do roteador.
#[derive(Debug, Clone)]
pub struct ConfigGateway {
    pub mac: Mac,
    pub base: [u8; 3],
    /// NAT, DNS encaminhado e publicação ligados (falso = rede Isolada).
    pub nat: bool,
    /// O IP do roteador alcança o `127.0.0.1` do PC (como o 10.0.2.2 do QEMU).
    pub pc_acessivel: bool,
    /// Portas do PC que o IP do roteador não alcança (a da API do próprio emulador).
    pub portas_pc_bloqueadas: Vec<u16>,
}

pub struct Gateway {
    pub ip: Ipv4Addr,
    pub mac: Mac,
    base: [u8; 3],
    nat: bool,
    pc_acessivel: bool,
    portas_pc_bloqueadas: Vec<u16>,
    pub dhcp: ServidorDhcp,
    pilha: Pilha,
    nomes: BTreeMap<String, Ipv4Addr>,
    resolvedor: Resolvedor,
    consultas: BTreeMap<u64, ConsultaDns>,
    saida: Vec<Vec<u8>>,
    ouvintes: BTreeSet<SocketHandle>,
    fluxos_tcp: BTreeMap<SocketHandle, Relay>,
    fluxos_udp: Vec<FluxoUdp>,
    pub_tcp: BTreeMap<IdPublicacao, PublicacaoTcp>,
    pub_udp: BTreeMap<IdPublicacao, PublicacaoUdp>,
    proxima_pub: u32,
    proxima_porta: u16,
    pub estatisticas: EstatisticasGateway,
}

fn novo_tcp() -> TcpSocket<'static> {
    TcpSocket::new(
        SocketBuffer::new(vec![0u8; BUFFER_TCP]),
        SocketBuffer::new(vec![0u8; BUFFER_TCP]),
    )
}

impl Gateway {
    pub fn novo(cfg: ConfigGateway, agora_us: u64) -> Self {
        let ip = Ipv4Addr::new(cfg.base[0], cfg.base[1], cfg.base[2], 2);
        Gateway {
            ip,
            mac: cfg.mac,
            base: cfg.base,
            nat: cfg.nat,
            pc_acessivel: cfg.pc_acessivel,
            portas_pc_bloqueadas: cfg.portas_pc_bloqueadas,
            dhcp: ServidorDhcp::novo(ConfigDhcp::padrao(cfg.base)),
            pilha: Pilha::nova(cfg.mac, Some((ip, 24)), Some(ip), cfg.nat, agora_us),
            nomes: BTreeMap::new(),
            resolvedor: Resolvedor::novo(),
            consultas: BTreeMap::new(),
            saida: Vec::new(),
            ouvintes: BTreeSet::new(),
            fluxos_tcp: BTreeMap::new(),
            fluxos_udp: Vec::new(),
            pub_tcp: BTreeMap::new(),
            pub_udp: BTreeMap::new(),
            proxima_pub: 1,
            proxima_porta: PRIMEIRA_PORTA_GW,
            estatisticas: EstatisticasGateway::default(),
        }
    }

    pub fn nat_ligado(&self) -> bool {
        self.nat
    }

    /// Liga ou desliga o NAT e o DNS encaminhado (rede Isolada = desligado).
    pub fn definir_nat(&mut self, ligado: bool) {
        self.nat = ligado;
        self.pilha.iface.set_any_ip(ligado);
    }

    /// Fecha as portas publicadas para a LAN (ao sair do modo Publicada). Devolve quantas.
    pub fn fechar_publicacoes_lan(&mut self) -> usize {
        let antes = self.publicacoes();
        self.pub_tcp.retain(|_, p| p.alcance != Alcance::Lan);
        self.pub_udp.retain(|_, p| p.alcance != Alcance::Lan);
        antes - self.publicacoes()
    }

    /// Fecha todas as portas publicadas.
    pub fn fechar_publicacoes(&mut self) {
        self.pub_tcp.clear();
        self.pub_udp.clear();
    }

    /// Nome local resolvido pelo DNS do roteador (além dos nomes que o DHCP aprendeu).
    pub fn registrar_nome(&mut self, nome: &str, ip: Ipv4Addr) {
        self.nomes.insert(nome.to_ascii_lowercase(), ip);
    }

    fn na_sub_rede(&self, ip: Ipv4Addr) -> bool {
        ip.octets()[..3] == self.base
    }

    fn nome_local(&self, nome: &str) -> Option<Ipv4Addr> {
        if let Some(ip) = self.nomes.get(nome) {
            return Some(*ip);
        }
        let curto = nome.strip_suffix(".local").unwrap_or(nome);
        self.dhcp
            .concessoes()
            .find(|(mac, _)| {
                self.dhcp
                    .nome_de(mac)
                    .is_some_and(|n| n.eq_ignore_ascii_case(curto))
            })
            .map(|(_, ip)| *ip)
    }

    fn proxima_porta_gw(&mut self) -> u16 {
        let p = self.proxima_porta;
        self.proxima_porta = if p == u16::MAX {
            PRIMEIRA_PORTA_GW
        } else {
            p + 1
        };
        p
    }

    /// Bloqueia mais uma porta do PC para o IP do roteador (a da API do app).
    pub fn bloquear_porta_pc(&mut self, porta: u16) {
        if !self.portas_pc_bloqueadas.contains(&porta) {
            self.portas_pc_bloqueadas.push(porta);
        }
    }

    /// IP do PC que vale para o destino `ip:porta` visto pelo dispositivo.
    ///
    /// Segurança (docs/seguranca/auditoria-03-12-2026.md, EMU-SA-01): o `127.0.0.1` do PC só é
    /// alcançado pelo IP do roteador, com `pc_acessivel` e fora das portas bloqueadas (a API do
    /// emulador). Um destino `127.x` vindo do dispositivo é descartado: no fio ele não existe e
    /// seria um atalho para o loopback do PC que ignora essas duas regras.
    fn destino_real(&self, ip: Ipv4Addr, porta: u16) -> Option<Ipv4Addr> {
        if ip == self.ip {
            (self.pc_acessivel && !self.portas_pc_bloqueadas.contains(&porta))
                .then_some(Ipv4Addr::LOCALHOST)
        } else if self.na_sub_rede(ip)
            || ip.is_loopback()
            || ip.is_broadcast()
            || ip.is_multicast()
            || ip.is_unspecified()
        {
            None
        } else {
            Some(ip)
        }
    }

    // ------------------------------------------------------------------ entrada

    /// Um quadro chegou pelo switch.
    pub fn entrada(&mut self, quadro: Vec<u8>, agora_us: u64) {
        let Some(eth) = Eth::ler(&quadro) else { return };
        let para_mim = eth.destino == self.mac || eth.destino == BROADCAST;
        if !para_mim {
            return;
        }
        // A pilha aceita "qualquer IP" (para o NAT), mas não pode responder ARP por um vizinho
        // da própria sub-rede: o dispositivo dono do IP responde (o roteador ganharia a corrida e
        // roubaria o tráfego entre dispositivos).
        if eth.tipo == ETH_ARP && eth.carga.len() >= 28 {
            let alvo = Ipv4Addr::new(eth.carga[24], eth.carga[25], eth.carga[26], eth.carga[27]);
            if alvo != self.ip && alvo.octets()[..3] == self.ip.octets()[..3] {
                return;
            }
        }
        if eth.tipo == ETH_IPV4 {
            if let Some(ip) = Ipv4::ler(eth.carga) {
                match ip.protocolo {
                    17 => {
                        if let Some(u) = Udp::ler(ip.carga) {
                            if self.udp(&eth, &ip, &u, agora_us) {
                                return;
                            }
                        }
                    }
                    6 if eth.destino == self.mac => {
                        if let Some(t) = Tcp::ler(ip.carga) {
                            self.preparar_syn(&ip, &t);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.pilha.entrada(quadro);
        self.saida.extend(self.pilha.poll(agora_us));
    }

    /// `true` quando o quadro foi tratado aqui e não vai para a pilha.
    fn udp(&mut self, eth: &Eth, ip: &Ipv4, u: &Udp, agora_us: u64) -> bool {
        if u.porta_destino == 67 {
            if let Some(resp) = self.dhcp.tratar(u.carga) {
                self.estatisticas.dhcp_ofertas = self.dhcp.ofertas;
                self.estatisticas.dhcp_confirmacoes = self.dhcp.confirmacoes;
                // O cliente ainda não tem IP: a resposta vai por broadcast, como o DHCP pede.
                self.saida.push(quadro_udp(
                    &BROADCAST,
                    &self.mac,
                    self.ip,
                    Ipv4Addr::BROADCAST,
                    67,
                    68,
                    &resp,
                ));
            }
            return true;
        }
        if eth.destino != self.mac {
            return true; // broadcast UDP que não é DHCP: o switch já espalhou aos outros
        }
        if ip.destino == self.ip && u.porta_destino == 53 {
            self.dns(eth, ip, u);
            return true;
        }
        if ip.destino == self.ip && self.udp_publicado_resposta(u.porta_destino, u.carga) {
            return true;
        }
        if self.nat {
            self.udp_nat(eth, ip, u, agora_us);
            return true;
        }
        true
    }

    fn preparar_syn(&mut self, ip: &Ipv4, t: &Tcp) {
        if !t.e_syn() || !self.nat {
            return;
        }
        if self.destino_real(ip.destino, t.porta_destino).is_none() {
            return;
        }
        if self.fluxos_tcp.len() + self.ouvintes.len() >= MAX_FLUXOS_TCP {
            return;
        }
        // Cada SYN novo precisa de um socket seu: abre um ouvinte nessa porta (a pilha anda a
        // cada quadro, então o ouvinte anterior já saiu de `Listen` se pegou o SYN anterior).
        let porta = t.porta_destino;
        let ja_ouve = self.ouvintes.iter().any(|h| {
            let s = self.pilha.sockets.get::<TcpSocket>(*h);
            s.state() == State::Listen && s.listen_endpoint().port == porta
        });
        if ja_ouve {
            return;
        }
        let mut s = novo_tcp();
        if s.listen(IpListenEndpoint {
            addr: None,
            port: t.porta_destino,
        })
        .is_ok()
        {
            let h = self.pilha.sockets.add(s);
            self.ouvintes.insert(h);
        }
    }

    // ---------------------------------------------------------------------- DNS

    fn dns(&mut self, eth: &Eth, ip: &Ipv4, u: &Udp) {
        let Some(p) = dns::pergunta(u.carga) else {
            return;
        };
        let (mac, ip_c, porta) = (eth.origem, ip.origem, u.porta_origem);
        if p.tipo == dns::TIPO_A {
            if let Some(ip_nome) = self.nome_local(&p.nome) {
                self.responder_dns(mac, ip_c, porta, u.carga, &p, dns::RCODE_OK, &[ip_nome]);
                return;
            }
            if self.nat && self.consultas.len() < MAX_DNS_PENDENTES {
                let id = self.resolvedor.iniciar(&p.nome);
                self.consultas.insert(
                    id,
                    ConsultaDns {
                        mac,
                        ip: ip_c,
                        porta,
                        consulta: u.carga.to_vec(),
                        pergunta: p,
                    },
                );
                return;
            }
            self.responder_dns(mac, ip_c, porta, u.carga, &p, dns::RCODE_NXDOMAIN, &[]);
        } else {
            // AAAA e o resto: sem registros, sem erro.
            let rcode = if self.nome_local(&p.nome).is_some() || self.nat {
                dns::RCODE_OK
            } else {
                dns::RCODE_NXDOMAIN
            };
            self.responder_dns(mac, ip_c, porta, u.carga, &p, rcode, &[]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn responder_dns(
        &mut self,
        mac: Mac,
        ip: Ipv4Addr,
        porta: u16,
        consulta: &[u8],
        p: &dns::Pergunta,
        rcode: u8,
        ips: &[Ipv4Addr],
    ) {
        let r = dns::responder(consulta, p, rcode, ips, 60);
        self.estatisticas.dns_respostas += 1;
        self.saida
            .push(quadro_udp(&mac, &self.mac, self.ip, ip, 53, porta, &r));
    }

    // ------------------------------------------------------------------ UDP NAT

    fn udp_nat(&mut self, eth: &Eth, ip: &Ipv4, u: &Udp, agora_us: u64) {
        let Some(real) = self.destino_real(ip.destino, u.porta_destino) else {
            return;
        };
        let achou = self.fluxos_udp.iter().position(|f| {
            f.mac == eth.origem
                && f.porta == u.porta_origem
                && f.destino == ip.destino
                && f.porta_destino == u.porta_destino
        });
        let i = match achou {
            Some(i) => i,
            None => {
                if self.fluxos_udp.len() >= MAX_FLUXOS_UDP {
                    return;
                }
                let Ok(s) = UdpSocket::bind("0.0.0.0:0") else {
                    return;
                };
                if s.set_nonblocking(true).is_err() {
                    return;
                }
                self.estatisticas.udp_fluxos += 1;
                self.fluxos_udp.push(FluxoUdp {
                    socket: s,
                    mac: eth.origem,
                    ip: ip.origem,
                    porta: u.porta_origem,
                    destino: ip.destino,
                    porta_destino: u.porta_destino,
                    ultimo_us: agora_us,
                });
                self.fluxos_udp.len() - 1
            }
        };
        let f = &mut self.fluxos_udp[i];
        f.ultimo_us = agora_us;
        let _ = f.socket.send_to(
            u.carga,
            SocketAddr::V4(SocketAddrV4::new(real, u.porta_destino)),
        );
    }

    // ------------------------------------------------------------- publicação

    /// Publica uma porta TCP do PC que leva ao dispositivo `mac_alvo:porta_alvo`.
    /// `porta_pc` 0 escolhe uma livre. Devolve o id e a porta de fato aberta.
    pub fn publicar_tcp(
        &mut self,
        mac_alvo: Mac,
        porta_alvo: u16,
        porta_pc: u16,
        alcance: Alcance,
    ) -> std::io::Result<(IdPublicacao, u16)> {
        let ip = match alcance {
            Alcance::Local => Ipv4Addr::LOCALHOST,
            Alcance::Lan => Ipv4Addr::UNSPECIFIED,
        };
        let escuta = TcpListener::bind((ip, porta_pc))?;
        escuta.set_nonblocking(true)?;
        let porta = escuta.local_addr()?.port();
        let id = IdPublicacao(self.proxima_pub);
        self.proxima_pub += 1;
        self.pub_tcp.insert(
            id,
            PublicacaoTcp {
                alcance,
                mac_alvo,
                porta_alvo,
                escuta,
            },
        );
        Ok((id, porta))
    }

    /// Como `publicar_tcp`, para UDP.
    pub fn publicar_udp(
        &mut self,
        mac_alvo: Mac,
        porta_alvo: u16,
        porta_pc: u16,
        alcance: Alcance,
    ) -> std::io::Result<(IdPublicacao, u16)> {
        let ip = match alcance {
            Alcance::Local => Ipv4Addr::LOCALHOST,
            Alcance::Lan => Ipv4Addr::UNSPECIFIED,
        };
        let socket = UdpSocket::bind((ip, porta_pc))?;
        socket.set_nonblocking(true)?;
        let porta = socket.local_addr()?.port();
        let id = IdPublicacao(self.proxima_pub);
        self.proxima_pub += 1;
        self.pub_udp.insert(
            id,
            PublicacaoUdp {
                alcance,
                mac_alvo,
                porta_alvo,
                socket,
                por_remetente: BTreeMap::new(),
                por_porta: BTreeMap::new(),
            },
        );
        Ok((id, porta))
    }

    /// Fecha a publicação (TCP ou UDP).
    pub fn despublicar(&mut self, id: IdPublicacao) -> bool {
        self.pub_tcp.remove(&id).is_some() | self.pub_udp.remove(&id).is_some()
    }

    pub fn publicacoes(&self) -> usize {
        self.pub_tcp.len() + self.pub_udp.len()
    }

    /// A resposta do dispositivo a uma publicação UDP volta para quem perguntou, no PC.
    fn udp_publicado_resposta(&mut self, porta_gw: u16, carga: &[u8]) -> bool {
        for p in self.pub_udp.values_mut() {
            if let Some(dest) = p.por_porta.get(&porta_gw).copied() {
                let _ = p.socket.send_to(carga, dest);
                return true;
            }
        }
        false
    }

    // --------------------------------------------------------------------- poll

    /// Avança tudo que depende do PC (sockets, DNS) e da pilha. Devolve quadros para o switch.
    pub fn poll(&mut self, agora_us: u64) -> Vec<Vec<u8>> {
        self.poll_dns();
        self.poll_udp_nat(agora_us);
        self.poll_publicacoes();
        self.poll_tcp();
        self.saida.extend(self.pilha.poll(agora_us));
        // Uma segunda volta leva adiante o que o relay acabou de colocar nos sockets.
        self.poll_tcp();
        self.saida.extend(self.pilha.poll(agora_us));
        std::mem::take(&mut self.saida)
    }

    /// Destinos reais das conexões TCP em andamento.
    pub fn destinos_tcp(&self) -> Vec<String> {
        self.fluxos_tcp
            .values()
            .map(|r| r.destino().to_string())
            .collect()
    }

    /// Há trabalho que só termina com tempo real (conexão ou consulta em andamento)?
    pub fn ocupado(&self) -> bool {
        !self.consultas.is_empty() || !self.fluxos_tcp.is_empty()
    }

    fn poll_dns(&mut self) {
        for (id, ips) in self.resolvedor.coletar() {
            if let Some(c) = self.consultas.remove(&id) {
                let rcode = if ips.is_empty() {
                    dns::RCODE_NXDOMAIN
                } else {
                    dns::RCODE_OK
                };
                self.responder_dns(c.mac, c.ip, c.porta, &c.consulta, &c.pergunta, rcode, &ips);
            }
        }
    }

    fn poll_udp_nat(&mut self, agora_us: u64) {
        let mut respostas = Vec::new();
        for f in &self.fluxos_udp {
            let mut buf = [0u8; 2048];
            loop {
                match f.socket.recv_from(&mut buf) {
                    Ok((n, _)) => respostas.push(quadro_udp(
                        &f.mac,
                        &self.mac,
                        f.destino,
                        f.ip,
                        f.porta_destino,
                        f.porta,
                        &buf[..n],
                    )),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
        self.saida.extend(respostas);
        self.fluxos_udp
            .retain(|f| agora_us.saturating_sub(f.ultimo_us) < UDP_OCIOSO_US);

        // Publicações UDP: o que chegou do PC vai para o dispositivo.
        let (mac_gw, ip_gw) = (self.mac, self.ip);
        let mut novos = Vec::new();
        let ids: Vec<IdPublicacao> = self.pub_udp.keys().copied().collect();
        for id in ids {
            let (mac_alvo, porta_alvo) = {
                let p = &self.pub_udp[&id];
                (p.mac_alvo, p.porta_alvo)
            };
            let Some(ip_alvo) = self.dhcp.ip_de(&mac_alvo) else {
                continue;
            };
            let mut buf = [0u8; 2048];
            loop {
                let p = self.pub_udp.get_mut(&id).unwrap();
                match p.socket.recv_from(&mut buf) {
                    Ok((n, de)) => {
                        if !p.por_remetente.contains_key(&de)
                            && p.por_remetente.len() >= MAX_REMETENTES_UDP
                        {
                            continue;
                        }
                        let porta_gw = match p.por_remetente.get(&de) {
                            Some(x) => *x,
                            None => {
                                let x = self.proxima_porta;
                                self.proxima_porta = if x == u16::MAX {
                                    PRIMEIRA_PORTA_GW
                                } else {
                                    x + 1
                                };
                                let p = self.pub_udp.get_mut(&id).unwrap();
                                p.por_remetente.insert(de, x);
                                p.por_porta.insert(x, de);
                                x
                            }
                        };
                        novos.push(quadro_udp(
                            &mac_alvo,
                            &mac_gw,
                            ip_gw,
                            ip_alvo,
                            porta_gw,
                            porta_alvo,
                            &buf[..n],
                        ));
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
        self.saida.extend(novos);
    }

    fn poll_publicacoes(&mut self) {
        let ids: Vec<IdPublicacao> = self.pub_tcp.keys().copied().collect();
        for id in ids {
            loop {
                let (res, mac_alvo, porta_alvo) = {
                    let p = &self.pub_tcp[&id];
                    (p.escuta.accept(), p.mac_alvo, p.porta_alvo)
                };
                match res {
                    Ok((stream, de)) => {
                        self.estatisticas.publicadas_aceitas += 1;
                        let Some(ip_alvo) = self.dhcp.ip_de(&mac_alvo) else {
                            continue; // dispositivo sem IP: a conexão cai
                        };
                        if self.fluxos_tcp.len() >= MAX_FLUXOS_TCP {
                            continue;
                        }
                        let Ok(relay) = Relay::aberta(stream, format!("{de}")) else {
                            continue;
                        };
                        let mut s = novo_tcp();
                        let local = self.proxima_porta_gw();
                        let ok = s
                            .connect(
                                self.pilha.iface.context(),
                                IpEndpoint::new(IpAddress::Ipv4(ip_alvo), porta_alvo),
                                local,
                            )
                            .is_ok();
                        if ok {
                            let h = self.pilha.sockets.add(s);
                            self.fluxos_tcp.insert(h, relay);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
    }

    fn poll_tcp(&mut self) {
        // Ouvintes que receberam um SYN viram fluxos NAT.
        let ouvintes: Vec<SocketHandle> = self.ouvintes.iter().copied().collect();
        for h in ouvintes {
            let (estado, local) = {
                let s = self.pilha.sockets.get_mut::<TcpSocket>(h);
                (s.state(), s.local_endpoint())
            };
            match estado {
                State::Listen | State::SynReceived => {}
                State::Closed => {
                    self.ouvintes.remove(&h);
                    self.pilha.sockets.remove(h);
                }
                _ => {
                    self.ouvintes.remove(&h);
                    let real = match local {
                        Some(IpEndpoint {
                            addr: IpAddress::Ipv4(dst),
                            port,
                        }) => self
                            .destino_real(dst, port)
                            .map(|r| SocketAddr::V4(SocketAddrV4::new(r, port))),
                        _ => None,
                    };
                    match real {
                        Some(destino) => {
                            self.estatisticas.tcp_fluxos += 1;
                            self.fluxos_tcp.insert(h, Relay::conectando(destino));
                        }
                        None => self.pilha.sockets.get_mut::<TcpSocket>(h).abort(),
                    }
                }
            }
        }
        // Anda cada fluxo.
        let mut acabados = Vec::new();
        for (h, r) in self.fluxos_tcp.iter_mut() {
            let s = self.pilha.sockets.get_mut::<TcpSocket>(*h);
            if r.avancar(s) {
                acabados.push(*h);
            }
        }
        for h in acabados {
            self.fluxos_tcp.remove(&h);
            self.pilha.sockets.remove(h);
        }
    }
}
