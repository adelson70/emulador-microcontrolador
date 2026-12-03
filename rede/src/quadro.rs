//! Quadros Ethernet/IPv4/UDP/TCP: leitura e montagem sem alocação desnecessária.
//!
//! Só o que a rede do laboratório precisa. O resto (TCP de verdade) fica com o smoltcp.

use std::net::Ipv4Addr;

/// Endereço MAC de 6 bytes.
pub type Mac = [u8; 6];

/// MAC de broadcast.
pub const BROADCAST: Mac = [0xff; 6];
/// EtherType do IPv4.
pub const ETH_IPV4: u16 = 0x0800;
/// EtherType do ARP.
pub const ETH_ARP: u16 = 0x0806;

/// Texto `aa:bb:cc:dd:ee:ff`.
pub fn mac_texto(mac: &[u8]) -> String {
    mac.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Lê `aa:bb:cc:dd:ee:ff` (ou com `-`).
pub fn mac_de_texto(texto: &str) -> Option<Mac> {
    let partes: Vec<&str> = texto.split([':', '-']).collect();
    if partes.len() != 6 {
        return None;
    }
    let mut mac = [0u8; 6];
    for (i, p) in partes.iter().enumerate() {
        mac[i] = u8::from_str_radix(p, 16).ok()?;
    }
    Some(mac)
}

/// É broadcast ou multicast (bit menos significativo do primeiro byte).
pub fn mac_de_grupo(mac: &Mac) -> bool {
    mac[0] & 1 == 1
}

/// Quadro Ethernet II lido (sem FCS).
#[derive(Debug, Clone, Copy)]
pub struct Eth<'a> {
    pub destino: Mac,
    pub origem: Mac,
    pub tipo: u16,
    pub carga: &'a [u8],
}

impl<'a> Eth<'a> {
    pub fn ler(quadro: &'a [u8]) -> Option<Self> {
        if quadro.len() < 14 {
            return None;
        }
        Some(Eth {
            destino: quadro[0..6].try_into().ok()?,
            origem: quadro[6..12].try_into().ok()?,
            tipo: u16::from_be_bytes([quadro[12], quadro[13]]),
            carga: &quadro[14..],
        })
    }
}

/// Pacote IPv4 lido.
#[derive(Debug, Clone, Copy)]
pub struct Ipv4<'a> {
    pub origem: Ipv4Addr,
    pub destino: Ipv4Addr,
    pub protocolo: u8,
    pub carga: &'a [u8],
}

impl<'a> Ipv4<'a> {
    /// Lê o cabeçalho; ignora fragmentos (não usamos).
    pub fn ler(pacote: &'a [u8]) -> Option<Self> {
        if pacote.len() < 20 || pacote[0] >> 4 != 4 {
            return None;
        }
        let ihl = usize::from(pacote[0] & 0xf) * 4;
        let total = usize::from(u16::from_be_bytes([pacote[2], pacote[3]]));
        if ihl < 20 || total < ihl || total > pacote.len() {
            return None;
        }
        if u16::from_be_bytes([pacote[6], pacote[7]]) & 0x3fff != 0 {
            return None;
        }
        Some(Ipv4 {
            origem: Ipv4Addr::new(pacote[12], pacote[13], pacote[14], pacote[15]),
            destino: Ipv4Addr::new(pacote[16], pacote[17], pacote[18], pacote[19]),
            protocolo: pacote[9],
            carga: &pacote[ihl..total],
        })
    }
}

/// Datagrama UDP lido.
#[derive(Debug, Clone, Copy)]
pub struct Udp<'a> {
    pub porta_origem: u16,
    pub porta_destino: u16,
    pub carga: &'a [u8],
}

impl<'a> Udp<'a> {
    pub fn ler(carga_ip: &'a [u8]) -> Option<Self> {
        if carga_ip.len() < 8 {
            return None;
        }
        let tam = usize::from(u16::from_be_bytes([carga_ip[4], carga_ip[5]]));
        if tam < 8 || tam > carga_ip.len() {
            return None;
        }
        Some(Udp {
            porta_origem: u16::from_be_bytes([carga_ip[0], carga_ip[1]]),
            porta_destino: u16::from_be_bytes([carga_ip[2], carga_ip[3]]),
            carga: &carga_ip[8..tam],
        })
    }
}

/// Segmento TCP lido (só o que o classificador e o NAT precisam).
#[derive(Debug, Clone, Copy)]
pub struct Tcp<'a> {
    pub porta_origem: u16,
    pub porta_destino: u16,
    pub flags: u8,
    pub carga: &'a [u8],
}

pub const TCP_FIN: u8 = 0x01;
pub const TCP_SYN: u8 = 0x02;
pub const TCP_RST: u8 = 0x04;
pub const TCP_ACK: u8 = 0x10;

impl<'a> Tcp<'a> {
    pub fn ler(carga_ip: &'a [u8]) -> Option<Self> {
        if carga_ip.len() < 20 {
            return None;
        }
        let desloc = usize::from(carga_ip[12] >> 4) * 4;
        if desloc < 20 || desloc > carga_ip.len() {
            return None;
        }
        Some(Tcp {
            porta_origem: u16::from_be_bytes([carga_ip[0], carga_ip[1]]),
            porta_destino: u16::from_be_bytes([carga_ip[2], carga_ip[3]]),
            flags: carga_ip[13],
            carga: &carga_ip[desloc..],
        })
    }

    /// SYN puro (abertura de conexão).
    pub fn e_syn(&self) -> bool {
        self.flags & TCP_SYN != 0 && self.flags & TCP_ACK == 0
    }
}

/// Soma de verificação da Internet (RFC 1071) sobre `dados`, com `inicial` já somado.
pub fn soma_internet(dados: &[u8], inicial: u32) -> u16 {
    let mut soma = inicial;
    let mut pares = dados.chunks_exact(2);
    for p in &mut pares {
        soma += u32::from(u16::from_be_bytes([p[0], p[1]]));
    }
    if let [ultimo] = pares.remainder() {
        soma += u32::from(*ultimo) << 8;
    }
    while soma >> 16 != 0 {
        soma = (soma & 0xffff) + (soma >> 16);
    }
    !(soma as u16)
}

/// Monta um quadro Ethernet.
pub fn montar_eth(destino: &Mac, origem: &Mac, tipo: u16, carga: &[u8]) -> Vec<u8> {
    let mut q = Vec::with_capacity(14 + carga.len());
    q.extend_from_slice(destino);
    q.extend_from_slice(origem);
    q.extend_from_slice(&tipo.to_be_bytes());
    q.extend_from_slice(carga);
    q
}

/// Monta um pacote IPv4 (sem opções, TTL 64, sem fragmentação).
pub fn montar_ipv4(protocolo: u8, origem: Ipv4Addr, destino: Ipv4Addr, carga: &[u8]) -> Vec<u8> {
    let total = 20 + carga.len();
    let mut p = Vec::with_capacity(total);
    p.extend_from_slice(&[0x45, 0]);
    p.extend_from_slice(&(total as u16).to_be_bytes());
    p.extend_from_slice(&[0, 0, 0x40, 0, 64, protocolo, 0, 0]);
    p.extend_from_slice(&origem.octets());
    p.extend_from_slice(&destino.octets());
    let c = soma_internet(&p[..20], 0).to_be_bytes();
    p[10] = c[0];
    p[11] = c[1];
    p.extend_from_slice(carga);
    p
}

/// Monta um datagrama UDP com checksum.
pub fn montar_udp(
    origem: Ipv4Addr,
    destino: Ipv4Addr,
    porta_origem: u16,
    porta_destino: u16,
    carga: &[u8],
) -> Vec<u8> {
    let tam = (8 + carga.len()) as u16;
    let mut u = Vec::with_capacity(usize::from(tam));
    u.extend_from_slice(&porta_origem.to_be_bytes());
    u.extend_from_slice(&porta_destino.to_be_bytes());
    u.extend_from_slice(&tam.to_be_bytes());
    u.extend_from_slice(&[0, 0]);
    u.extend_from_slice(carga);
    let mut pseudo = Vec::with_capacity(12);
    pseudo.extend_from_slice(&origem.octets());
    pseudo.extend_from_slice(&destino.octets());
    pseudo.extend_from_slice(&[0, 17]);
    pseudo.extend_from_slice(&tam.to_be_bytes());
    let inicial: u32 = pseudo
        .chunks_exact(2)
        .map(|p| u32::from(u16::from_be_bytes([p[0], p[1]])))
        .sum();
    let mut c = soma_internet(&u, inicial);
    if c == 0 {
        c = 0xffff;
    }
    u[6..8].copy_from_slice(&c.to_be_bytes());
    u
}

/// Quadro Ethernet completo com um datagrama UDP dentro.
#[allow(clippy::too_many_arguments)]
pub fn quadro_udp(
    mac_destino: &Mac,
    mac_origem: &Mac,
    ip_origem: Ipv4Addr,
    ip_destino: Ipv4Addr,
    porta_origem: u16,
    porta_destino: u16,
    carga: &[u8],
) -> Vec<u8> {
    let udp = montar_udp(ip_origem, ip_destino, porta_origem, porta_destino, carga);
    let ip = montar_ipv4(17, ip_origem, ip_destino, &udp);
    montar_eth(mac_destino, mac_origem, ETH_IPV4, &ip)
}

/// Quadro ARP (`operacao` 1 = pedido, 2 = resposta).
pub fn quadro_arp(
    operacao: u16,
    mac_origem: &Mac,
    ip_origem: Ipv4Addr,
    mac_alvo: &Mac,
    ip_alvo: Ipv4Addr,
) -> Vec<u8> {
    let mut a = Vec::with_capacity(28);
    a.extend_from_slice(&[0, 1, 8, 0, 6, 4]);
    a.extend_from_slice(&operacao.to_be_bytes());
    a.extend_from_slice(mac_origem);
    a.extend_from_slice(&ip_origem.octets());
    a.extend_from_slice(mac_alvo);
    a.extend_from_slice(&ip_alvo.octets());
    let destino = if operacao == 1 { BROADCAST } else { *mac_alvo };
    montar_eth(&destino, mac_origem, ETH_ARP, &a)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mac_vai_e_volta_do_texto() {
        let m = [0x24, 0x0a, 0xc4, 0, 0, 1];
        assert_eq!(mac_texto(&m), "24:0a:c4:00:00:01");
        assert_eq!(mac_de_texto("24:0A:C4:00:00:01"), Some(m));
        assert_eq!(mac_de_texto("24:0a"), None);
    }

    #[test]
    fn udp_montado_e_lido() {
        let q = quadro_udp(
            &BROADCAST,
            &[2, 0, 0, 0, 0, 1],
            Ipv4Addr::new(10, 0, 2, 15),
            Ipv4Addr::new(10, 0, 2, 16),
            1234,
            5678,
            b"oi",
        );
        let eth = Eth::ler(&q).unwrap();
        assert_eq!(eth.tipo, ETH_IPV4);
        let ip = Ipv4::ler(eth.carga).unwrap();
        assert_eq!(ip.protocolo, 17);
        assert_eq!(ip.destino, Ipv4Addr::new(10, 0, 2, 16));
        // checksum do cabeçalho IPv4 fecha em zero
        assert_eq!(soma_internet(&eth.carga[..20], 0), 0);
        let udp = Udp::ler(ip.carga).unwrap();
        assert_eq!((udp.porta_origem, udp.porta_destino), (1234, 5678));
        assert_eq!(udp.carga, b"oi");
    }

    #[test]
    fn quadro_curto_ou_ip_torto_nao_quebra() {
        assert!(Eth::ler(&[0; 5]).is_none());
        assert!(Ipv4::ler(&[0x45; 10]).is_none());
        assert!(Udp::ler(&[0; 4]).is_none());
        assert!(Tcp::ler(&[0; 4]).is_none());
    }
}
