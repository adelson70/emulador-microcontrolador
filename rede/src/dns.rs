//! DNS do roteador virtual: tabela local de nomes + encaminhamento para o resolvedor do PC.
//!
//! O encaminhamento usa o resolvedor do sistema (`getaddrinfo`), em uma thread por consulta, e
//! responde ao dispositivo como se o roteador tivesse feito a consulta. Só registros A; AAAA
//! volta vazio (NOERROR), que é o que um roteador IPv4 faria.

use std::net::{Ipv4Addr, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver, Sender};

pub const TIPO_A: u16 = 1;
pub const TIPO_AAAA: u16 = 28;
pub const RCODE_OK: u8 = 0;
pub const RCODE_NXDOMAIN: u8 = 3;

/// Pergunta lida de uma consulta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pergunta {
    pub id: u16,
    pub nome: String,
    pub tipo: u16,
    /// Onde a seção de pergunta termina na mensagem.
    fim: usize,
}

/// Lê a primeira pergunta de uma consulta (não aceita compressão na pergunta).
pub fn pergunta(msg: &[u8]) -> Option<Pergunta> {
    if msg.len() < 17 {
        return None;
    }
    let qd = u16::from_be_bytes([msg[4], msg[5]]);
    if qd == 0 {
        return None;
    }
    let mut i = 12;
    let mut nome = String::new();
    loop {
        let n = usize::from(*msg.get(i)?);
        if n == 0 {
            i += 1;
            break;
        }
        if n & 0xc0 != 0 {
            return None;
        }
        let rotulo = msg.get(i + 1..i + 1 + n)?;
        if !nome.is_empty() {
            nome.push('.');
        }
        nome.push_str(&String::from_utf8_lossy(rotulo).to_ascii_lowercase());
        i += 1 + n;
    }
    let tipo = u16::from_be_bytes([*msg.get(i)?, *msg.get(i + 1)?]);
    Some(Pergunta {
        id: u16::from_be_bytes([msg[0], msg[1]]),
        nome,
        tipo,
        fim: i + 4,
    })
}

/// "DNS consulta nome" / "DNS resposta" para o registro de eventos.
pub fn resumo(carga: &[u8]) -> Option<String> {
    if carga.len() < 12 {
        return None;
    }
    let resposta = carga[2] & 0x80 != 0;
    let p = pergunta(carga)?;
    let tipo = match p.tipo {
        TIPO_A => "A",
        TIPO_AAAA => "AAAA",
        _ => "?",
    };
    if resposta {
        let n = u16::from_be_bytes([carga[6], carga[7]]);
        Some(format!("DNS resposta {} {tipo} ({n} registros)", p.nome))
    } else {
        Some(format!("DNS consulta {} {tipo}", p.nome))
    }
}

/// Monta uma consulta DNS (recursão desejada) para `nome`.
pub fn montar_consulta(id: u16, nome: &str, tipo: u16) -> Vec<u8> {
    let mut q = id.to_be_bytes().to_vec();
    q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for r in nome.split('.').filter(|r| !r.is_empty()) {
        q.push(r.len().min(63) as u8);
        q.extend_from_slice(&r.as_bytes()[..r.len().min(63)]);
    }
    q.push(0);
    q.extend_from_slice(&tipo.to_be_bytes());
    q.extend_from_slice(&[0, 1]);
    q
}

/// IPs de uma resposta DNS (só registros A, com ponteiro de nome comprimido ou não).
pub fn ips_da_resposta(msg: &[u8]) -> Vec<Ipv4Addr> {
    let mut v = Vec::new();
    let Some(p) = pergunta(msg) else { return v };
    let n = usize::from(u16::from_be_bytes([msg[6], msg[7]]));
    let mut i = p.fim;
    for _ in 0..n {
        // nome: ponteiro (2 bytes) ou rótulos até o zero
        while let Some(&b) = msg.get(i) {
            if b & 0xc0 == 0xc0 {
                i += 2;
                break;
            }
            i += 1;
            if b == 0 {
                break;
            }
            i += usize::from(b);
        }
        let Some(cab) = msg.get(i..i + 10) else { break };
        let tipo = u16::from_be_bytes([cab[0], cab[1]]);
        let tam = usize::from(u16::from_be_bytes([cab[8], cab[9]]));
        i += 10;
        if tipo == TIPO_A && tam == 4 {
            if let Some(d) = msg.get(i..i + 4) {
                v.push(Ipv4Addr::new(d[0], d[1], d[2], d[3]));
            }
        }
        i += tam;
    }
    v
}

/// Monta a resposta a `consulta`. `ips` vazio com `rcode` 0 = NOERROR sem registros.
pub fn responder(consulta: &[u8], p: &Pergunta, rcode: u8, ips: &[Ipv4Addr], ttl: u32) -> Vec<u8> {
    let mut r = Vec::with_capacity(p.fim + 16 * ips.len());
    r.extend_from_slice(&consulta[0..2]);
    let rd = consulta[2] & 1;
    r.push(0x80 | rd); // resposta, opcode 0
    r.push(0x80 | rcode); // recursão disponível
    r.extend_from_slice(&[0, 1]);
    r.extend_from_slice(&(ips.len() as u16).to_be_bytes());
    r.extend_from_slice(&[0, 0, 0, 0]);
    r.extend_from_slice(&consulta[12..p.fim]);
    for ip in ips {
        r.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1]);
        r.extend_from_slice(&ttl.to_be_bytes());
        r.extend_from_slice(&[0, 4]);
        r.extend_from_slice(&ip.octets());
    }
    r
}

/// Consultas ao resolvedor do PC em andamento.
pub struct Resolvedor {
    tx: Sender<(u64, Vec<Ipv4Addr>)>,
    rx: Receiver<(u64, Vec<Ipv4Addr>)>,
    proximo: u64,
    em_andamento: usize,
}

impl Default for Resolvedor {
    fn default() -> Self {
        Self::novo()
    }
}

impl Resolvedor {
    pub fn novo() -> Self {
        let (tx, rx) = channel();
        Resolvedor {
            tx,
            rx,
            proximo: 1,
            em_andamento: 0,
        }
    }

    pub fn em_andamento(&self) -> usize {
        self.em_andamento
    }

    /// Começa a resolver `nome`; devolve o número da consulta.
    pub fn iniciar(&mut self, nome: &str) -> u64 {
        let id = self.proximo;
        self.proximo += 1;
        self.em_andamento += 1;
        let tx = self.tx.clone();
        let nome = nome.to_string();
        std::thread::spawn(move || {
            let ips: Vec<Ipv4Addr> = (nome.as_str(), 0u16)
                .to_socket_addrs()
                .map(|it| {
                    it.filter_map(|a| match a.ip() {
                        std::net::IpAddr::V4(v4) => Some(v4),
                        _ => None,
                    })
                    .collect()
                })
                .unwrap_or_default();
            let _ = tx.send((id, ips));
        });
        id
    }

    /// Respostas que já chegaram.
    pub fn coletar(&mut self) -> Vec<(u64, Vec<Ipv4Addr>)> {
        let mut v = Vec::new();
        while let Ok(r) = self.rx.try_recv() {
            self.em_andamento = self.em_andamento.saturating_sub(1);
            v.push(r);
        }
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn consulta(nome: &str, tipo: u16) -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for r in nome.split('.') {
            q.push(r.len() as u8);
            q.extend_from_slice(r.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&tipo.to_be_bytes());
        q.extend_from_slice(&[0, 1]);
        q
    }

    #[test]
    fn le_pergunta_e_monta_resposta() {
        let q = consulta("Sensor.Lab", TIPO_A);
        let p = pergunta(&q).unwrap();
        assert_eq!(p.nome, "sensor.lab");
        assert_eq!(p.tipo, TIPO_A);
        let r = responder(&q, &p, RCODE_OK, &[Ipv4Addr::new(10, 0, 2, 20)], 60);
        assert_eq!(&r[0..2], &[0x12, 0x34]);
        assert_eq!(r[2] & 0x80, 0x80);
        assert_eq!(u16::from_be_bytes([r[6], r[7]]), 1);
        assert_eq!(&r[r.len() - 4..], &[10, 0, 2, 20]);
        assert!(resumo(&r).unwrap().contains("1 registros"));
        assert!(resumo(&q).unwrap().starts_with("DNS consulta sensor.lab"));
    }

    #[test]
    fn resolve_localhost_pelo_sistema() {
        let mut r = Resolvedor::novo();
        let id = r.iniciar("localhost");
        let mut achou = None;
        for _ in 0..200 {
            if let Some(x) = r.coletar().pop() {
                achou = Some(x);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let (i, ips) = achou.expect("resolveu");
        assert_eq!(i, id);
        assert!(ips.contains(&Ipv4Addr::LOCALHOST));
    }
}
