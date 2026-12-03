//! Servidor DHCP do roteador virtual (RFC 2131): responde Discover/Request/Release de verdade.
//!
//! Coerente com `laboratorio/src/rede.rs`: a sub-rede é `10.0.N`, o roteador é o `.2` e os
//! clientes ganham do `.15` em diante. Quem monta o laboratório pode reservar um IP por MAC
//! (`reservar`) para que o IP do Mapa seja o mesmo que o dispositivo recebe pelo DHCP.

use crate::quadro::Mac;
use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;

const MAGIA: [u8; 4] = [99, 130, 83, 99];
const OP_REQUEST: u8 = 1;
const OP_REPLY: u8 = 2;

pub const DISCOVER: u8 = 1;
pub const OFFER: u8 = 2;
pub const REQUEST: u8 = 3;
pub const DECLINE: u8 = 4;
pub const ACK: u8 = 5;
pub const NAK: u8 = 6;
pub const RELEASE: u8 = 7;

/// Parâmetros da sub-rede entregues aos clientes.
#[derive(Debug, Clone)]
pub struct ConfigDhcp {
    pub roteador: Ipv4Addr,
    pub dns: Ipv4Addr,
    pub mascara: Ipv4Addr,
    /// Três primeiros bytes da sub-rede (`[10, 0, 2]`).
    pub base: [u8; 3],
    pub primeiro_host: u8,
    pub ultimo_host: u8,
    pub tempo_s: u32,
}

impl ConfigDhcp {
    /// Layout do laboratório: `base.2` roteador e DNS, clientes de `.15` a `.254`.
    pub fn padrao(base: [u8; 3]) -> Self {
        let ip = |h| Ipv4Addr::new(base[0], base[1], base[2], h);
        ConfigDhcp {
            roteador: ip(2),
            dns: ip(2),
            mascara: Ipv4Addr::new(255, 255, 255, 0),
            base,
            primeiro_host: 15,
            ultimo_host: 254,
            tempo_s: 86_400,
        }
    }

    fn ip(&self, h: u8) -> Ipv4Addr {
        Ipv4Addr::new(self.base[0], self.base[1], self.base[2], h)
    }

    fn no_pool(&self, ip: Ipv4Addr) -> bool {
        let o = ip.octets();
        o[..3] == self.base && (self.primeiro_host..=self.ultimo_host).contains(&o[3])
    }
}

/// Mensagem DHCP lida.
#[derive(Debug)]
struct Mensagem<'a> {
    op: u8,
    xid: [u8; 4],
    flags: [u8; 2],
    ciaddr: Ipv4Addr,
    chaddr: Mac,
    tipo: u8,
    ip_pedido: Option<Ipv4Addr>,
    nome: Option<String>,
    _bruto: &'a [u8],
}

fn ler(b: &[u8]) -> Option<Mensagem<'_>> {
    if b.len() < 240 || b[236..240] != MAGIA {
        return None;
    }
    let mut m = Mensagem {
        op: b[0],
        xid: b[4..8].try_into().ok()?,
        flags: b[10..12].try_into().ok()?,
        ciaddr: Ipv4Addr::new(b[12], b[13], b[14], b[15]),
        chaddr: b[28..34].try_into().ok()?,
        tipo: 0,
        ip_pedido: None,
        nome: None,
        _bruto: b,
    };
    let mut i = 240;
    while i < b.len() {
        let cod = b[i];
        if cod == 255 {
            break;
        }
        if cod == 0 {
            i += 1;
            continue;
        }
        let tam = usize::from(*b.get(i + 1)?);
        let val = b.get(i + 2..i + 2 + tam)?;
        match cod {
            53 if tam == 1 => m.tipo = val[0],
            50 if tam == 4 => m.ip_pedido = Some(Ipv4Addr::new(val[0], val[1], val[2], val[3])),
            12 => m.nome = Some(String::from_utf8_lossy(val).into_owned()),
            _ => {}
        }
        i += 2 + tam;
    }
    Some(m)
}

/// Texto curto ("DHCP Offer") para o registro de eventos; `None` se não for DHCP.
pub fn resumo(carga_udp: &[u8]) -> Option<String> {
    let m = ler(carga_udp)?;
    let nome = match m.tipo {
        DISCOVER => "Discover",
        OFFER => "Offer",
        REQUEST => "Request",
        DECLINE => "Decline",
        ACK => "Ack",
        NAK => "Nak",
        RELEASE => "Release",
        _ => "mensagem",
    };
    Some(format!("DHCP {nome}"))
}

/// Servidor com tabela de concessões.
#[derive(Debug)]
pub struct ServidorDhcp {
    pub config: ConfigDhcp,
    concessoes: BTreeMap<Mac, Ipv4Addr>,
    reservas: BTreeMap<Mac, Ipv4Addr>,
    /// IPs fixos de outros dispositivos (serviços): nunca entregues.
    ocupados: BTreeSet<Ipv4Addr>,
    nomes: BTreeMap<Mac, String>,
    pub ofertas: u64,
    pub confirmacoes: u64,
}

impl ServidorDhcp {
    pub fn novo(config: ConfigDhcp) -> Self {
        ServidorDhcp {
            config,
            concessoes: BTreeMap::new(),
            reservas: BTreeMap::new(),
            ocupados: BTreeSet::new(),
            nomes: BTreeMap::new(),
            ofertas: 0,
            confirmacoes: 0,
        }
    }

    /// Esse MAC sempre recebe esse IP (que deve estar dentro da sub-rede).
    pub fn reservar(&mut self, mac: Mac, ip: Ipv4Addr) {
        self.reservas.insert(mac, ip);
    }

    /// Host de IP fixo (serviço): o MAC tem esse IP sempre, sem passar pelo DHCP, mas o roteador
    /// o conhece (para publicar portas e para o DNS).
    pub fn fixar(&mut self, mac: Mac, ip: Ipv4Addr) {
        self.reservas.insert(mac, ip);
        self.concessoes.insert(mac, ip);
    }

    /// Marca um IP como usado por alguém com IP fixo.
    pub fn ocupar(&mut self, ip: Ipv4Addr) {
        self.ocupados.insert(ip);
    }

    /// IP atual do MAC (concessão ou reserva já confirmada).
    pub fn ip_de(&self, mac: &Mac) -> Option<Ipv4Addr> {
        self.concessoes.get(mac).copied()
    }

    /// MAC que tem esse IP concedido.
    pub fn mac_de(&self, ip: Ipv4Addr) -> Option<Mac> {
        self.concessoes
            .iter()
            .find(|(_, i)| **i == ip)
            .map(|(m, _)| *m)
    }

    /// Nome (opção 12) informado pelo cliente.
    pub fn nome_de(&self, mac: &Mac) -> Option<&str> {
        self.nomes.get(mac).map(String::as_str)
    }

    pub fn concessoes(&self) -> impl Iterator<Item = (&Mac, &Ipv4Addr)> {
        self.concessoes.iter()
    }

    fn usado_por_outro(&self, mac: &Mac, ip: Ipv4Addr) -> bool {
        self.ocupados.contains(&ip)
            || ip == self.config.roteador
            || self.concessoes.iter().any(|(m, i)| *i == ip && m != mac)
            || self.reservas.iter().any(|(m, i)| *i == ip && m != mac)
    }

    fn escolher(&self, mac: &Mac, pedido: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
        if let Some(ip) = self.reservas.get(mac) {
            return Some(*ip);
        }
        if let Some(ip) = self.concessoes.get(mac) {
            return Some(*ip);
        }
        if let Some(ip) = pedido {
            if self.config.no_pool(ip) && !self.usado_por_outro(mac, ip) {
                return Some(ip);
            }
        }
        (self.config.primeiro_host..=self.config.ultimo_host)
            .map(|h| self.config.ip(h))
            .find(|ip| !self.usado_por_outro(mac, *ip))
    }

    /// Trata uma mensagem DHCP do cliente (carga UDP). Devolve a carga UDP da resposta.
    pub fn tratar(&mut self, carga: &[u8]) -> Option<Vec<u8>> {
        let m = ler(carga)?;
        if m.op != OP_REQUEST {
            return None;
        }
        if let Some(n) = &m.nome {
            self.nomes.insert(m.chaddr, n.clone());
        }
        match m.tipo {
            DISCOVER => {
                let ip = self.escolher(&m.chaddr, m.ip_pedido)?;
                self.ofertas += 1;
                Some(self.resposta(&m, OFFER, ip))
            }
            REQUEST => {
                let pedido = m
                    .ip_pedido
                    .or_else(|| (!m.ciaddr.is_unspecified()).then_some(m.ciaddr))?;
                match self.escolher(&m.chaddr, Some(pedido)) {
                    Some(ip) if ip == pedido => {
                        self.concessoes.insert(m.chaddr, ip);
                        self.confirmacoes += 1;
                        Some(self.resposta(&m, ACK, ip))
                    }
                    _ => Some(self.resposta(&m, NAK, Ipv4Addr::UNSPECIFIED)),
                }
            }
            RELEASE | DECLINE => {
                self.concessoes.remove(&m.chaddr);
                None
            }
            _ => None,
        }
    }

    fn resposta(&self, m: &Mensagem, tipo: u8, ip: Ipv4Addr) -> Vec<u8> {
        let mut r = vec![0u8; 236];
        r[0] = OP_REPLY;
        r[1] = 1; // Ethernet
        r[2] = 6;
        r[4..8].copy_from_slice(&m.xid);
        r[10..12].copy_from_slice(&m.flags);
        if tipo == ACK {
            r[12..16].copy_from_slice(&m.ciaddr.octets());
        }
        r[16..20].copy_from_slice(&ip.octets());
        r[20..24].copy_from_slice(&self.config.roteador.octets());
        r[28..34].copy_from_slice(&m.chaddr);
        r.extend_from_slice(&MAGIA);
        r.extend_from_slice(&[53, 1, tipo]);
        r.extend_from_slice(&[54, 4]);
        r.extend_from_slice(&self.config.roteador.octets());
        if tipo != NAK {
            r.extend_from_slice(&[51, 4]);
            r.extend_from_slice(&self.config.tempo_s.to_be_bytes());
            r.extend_from_slice(&[58, 4]);
            r.extend_from_slice(&(self.config.tempo_s / 2).to_be_bytes());
            r.extend_from_slice(&[59, 4]);
            r.extend_from_slice(&(self.config.tempo_s / 8 * 7).to_be_bytes());
            r.extend_from_slice(&[1, 4]);
            r.extend_from_slice(&self.config.mascara.octets());
            r.extend_from_slice(&[3, 4]);
            r.extend_from_slice(&self.config.roteador.octets());
            r.extend_from_slice(&[6, 4]);
            r.extend_from_slice(&self.config.dns.octets());
            let b = Ipv4Addr::new(
                self.config.base[0],
                self.config.base[1],
                self.config.base[2],
                255,
            );
            r.extend_from_slice(&[28, 4]);
            r.extend_from_slice(&b.octets());
        }
        r.push(255);
        while r.len() < 300 {
            r.push(0);
        }
        r
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pedido(tipo: u8, mac: Mac, ip: Option<Ipv4Addr>) -> Vec<u8> {
        let mut r = vec![0u8; 236];
        r[0] = 1;
        r[1] = 1;
        r[2] = 6;
        r[4..8].copy_from_slice(&[1, 2, 3, 4]);
        r[28..34].copy_from_slice(&mac);
        r.extend_from_slice(&MAGIA);
        r.extend_from_slice(&[53, 1, tipo]);
        if let Some(ip) = ip {
            r.extend_from_slice(&[50, 4]);
            r.extend_from_slice(&ip.octets());
        }
        r.extend_from_slice(&[12, 3, b'e', b's', b'p', 255]);
        r
    }

    #[test]
    fn discover_offer_request_ack() {
        let mut s = ServidorDhcp::novo(ConfigDhcp::padrao([10, 0, 2]));
        let mac = [2, 0, 0, 0, 0, 9];
        let o = s.tratar(&pedido(DISCOVER, mac, None)).unwrap();
        assert_eq!(resumo(&o).unwrap(), "DHCP Offer");
        let m = ler(&o).unwrap();
        assert_eq!(m.op, OP_REPLY);
        let oferecido = Ipv4Addr::new(o[16], o[17], o[18], o[19]);
        assert_eq!(oferecido, Ipv4Addr::new(10, 0, 2, 15));
        let a = s.tratar(&pedido(REQUEST, mac, Some(oferecido))).unwrap();
        assert_eq!(resumo(&a).unwrap(), "DHCP Ack");
        assert_eq!(s.ip_de(&mac), Some(oferecido));
        assert_eq!(s.nome_de(&mac), Some("esp"));
    }

    #[test]
    fn segundo_cliente_ganha_outro_ip_e_reserva_vale() {
        let mut s = ServidorDhcp::novo(ConfigDhcp::padrao([10, 0, 2]));
        let (a, b) = ([2, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2]);
        s.reservar(b, Ipv4Addr::new(10, 0, 2, 40));
        let oa = s.tratar(&pedido(DISCOVER, a, None)).unwrap();
        s.tratar(&pedido(REQUEST, a, Some(Ipv4Addr::new(10, 0, 2, 15))));
        assert_eq!(&oa[16..20], &[10, 0, 2, 15]);
        let ob = s.tratar(&pedido(DISCOVER, b, None)).unwrap();
        assert_eq!(&ob[16..20], &[10, 0, 2, 40]);
    }

    #[test]
    fn ip_de_outro_leva_nak_e_release_libera() {
        let mut s = ServidorDhcp::novo(ConfigDhcp::padrao([10, 0, 2]));
        let (a, b) = ([2, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2]);
        s.tratar(&pedido(REQUEST, a, Some(Ipv4Addr::new(10, 0, 2, 20))));
        let r = s
            .tratar(&pedido(REQUEST, b, Some(Ipv4Addr::new(10, 0, 2, 20))))
            .unwrap();
        assert_eq!(resumo(&r).unwrap(), "DHCP Nak");
        s.tratar(&pedido(RELEASE, a, None));
        assert!(s.ip_de(&a).is_none());
        let r = s
            .tratar(&pedido(REQUEST, b, Some(Ipv4Addr::new(10, 0, 2, 20))))
            .unwrap();
        assert_eq!(resumo(&r).unwrap(), "DHCP Ack");
    }

    #[test]
    fn lixo_nao_e_dhcp() {
        let mut s = ServidorDhcp::novo(ConfigDhcp::padrao([10, 0, 2]));
        assert!(s.tratar(&[0; 20]).is_none());
        assert!(resumo(&[1; 300]).is_none());
    }
}
