//! Broker MQTT 3.1.1 virtual (dispositivo `broker-mqtt` do Mapa).
//!
//! Simples de propósito: aceita qualquer cliente (sem usuário/senha), tópicos com `+` e `#`,
//! mensagens retidas, vontade (will) e QoS 0/1/2 do lado de quem publica. A entrega aos
//! assinantes é sempre QoS 0 (permitido: é no máximo o QoS concedido). Sem persistência de
//! sessão: `clean session` é sempre assumido.

use crate::servico::{AppTcp, Saida};
use std::collections::BTreeMap;

const CONNECT: u8 = 1;
const PUBLISH: u8 = 3;
const PUBREL: u8 = 6;
const SUBSCRIBE: u8 = 8;
const UNSUBSCRIBE: u8 = 10;
const PINGREQ: u8 = 12;
const DISCONNECT: u8 = 14;
/// Maior pacote aceito (MQTT chega a 256 MB; aqui 1 MB basta no laboratório).
const MAX_PACOTE: usize = 1 << 20;
/// Tetos de memória do broker (EMU-SA-10): publicações guardadas (as mais recentes), tópicos
/// com mensagem retida e filtros por cliente. Quem publica pode ser o firmware ou a LAN.
pub const REGISTRO_MAX: usize = 256;
pub const RETIDAS_MAX: usize = 1024;
pub const FILTROS_MAX: usize = 64;

/// Lê o tamanho restante (varint de até 4 bytes). `None` = faltam bytes; `Some(Err)` = inválido.
fn ler_tamanho(b: &[u8]) -> Option<Result<(usize, usize), ()>> {
    let mut valor = 0usize;
    for i in 0..4 {
        let byte = *b.get(i)?;
        valor |= usize::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some(Ok((valor, i + 1)));
        }
    }
    Some(Err(()))
}

fn escrever_tamanho(mut n: usize, saida: &mut Vec<u8>) {
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n > 0 {
            b |= 0x80;
        }
        saida.push(b);
        if n == 0 {
            break;
        }
    }
}

fn ler_bloco<'a>(b: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let n = usize::from(u16::from_be_bytes([*b.get(*pos)?, *b.get(*pos + 1)?]));
    let r = b.get(*pos + 2..*pos + 2 + n)?;
    *pos += 2 + n;
    Some(r)
}

/// Nome do pacote (e tópico, no PUBLISH) para a lista de eventos.
pub fn resumo(carga: &[u8]) -> Option<String> {
    let tipo = carga.first()? >> 4;
    let nome = match tipo {
        CONNECT => "CONNECT",
        2 => "CONNACK",
        PUBLISH => "PUBLISH",
        4 => "PUBACK",
        5 => "PUBREC",
        PUBREL => "PUBREL",
        7 => "PUBCOMP",
        SUBSCRIBE => "SUBSCRIBE",
        9 => "SUBACK",
        UNSUBSCRIBE => "UNSUBSCRIBE",
        11 => "UNSUBACK",
        PINGREQ => "PINGREQ",
        13 => "PINGRESP",
        DISCONNECT => "DISCONNECT",
        _ => return None,
    };
    if tipo == PUBLISH {
        if let Some(Ok((_, usados))) = ler_tamanho(&carga[1..]) {
            let mut pos = 1 + usados;
            if let Some(t) = ler_bloco(carga, &mut pos) {
                return Some(format!("PUBLISH {}", String::from_utf8_lossy(t)));
            }
        }
    }
    Some(nome.to_string())
}

/// O filtro (com `+`/`#`) casa com o tópico?
pub fn topico_casa(filtro: &str, topico: &str) -> bool {
    if topico.starts_with('$') && (filtro.starts_with('#') || filtro.starts_with('+')) {
        return false;
    }
    let mut f = filtro.split('/');
    let mut t = topico.split('/');
    loop {
        match (f.next(), t.next()) {
            (Some("#"), _) => return true,
            (Some("+"), Some(_)) => {}
            (Some(a), Some(b)) if a == b => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

fn pacote(cabecalho: u8, corpo: &[u8]) -> Vec<u8> {
    let mut p = vec![cabecalho];
    escrever_tamanho(corpo.len(), &mut p);
    p.extend_from_slice(corpo);
    p
}

fn publish(topico: &str, carga: &[u8], retida: bool) -> Vec<u8> {
    let mut c = Vec::with_capacity(2 + topico.len() + carga.len());
    c.extend_from_slice(&(topico.len() as u16).to_be_bytes());
    c.extend_from_slice(topico.as_bytes());
    c.extend_from_slice(carga);
    pacote(0x30 | u8::from(retida), &c)
}

#[derive(Default)]
struct Cliente {
    id: String,
    conectado: bool,
    buf: Vec<u8>,
    filtros: Vec<String>,
    vontade: Option<(String, Vec<u8>, bool)>,
    saiu_limpo: bool,
}

/// Uma publicação que passou pelo broker (para conferir em teste ou no painel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publicacao {
    pub de: String,
    pub topico: String,
    pub carga: Vec<u8>,
    pub retida: bool,
}

/// O broker.
#[derive(Default)]
pub struct Broker {
    clientes: BTreeMap<u64, Cliente>,
    retidas: BTreeMap<String, Vec<u8>>,
    pub publicacoes: Vec<Publicacao>,
    sequencia: u32,
}

impl Broker {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Ids dos clientes conectados.
    pub fn clientes_conectados(&self) -> Vec<String> {
        self.clientes
            .values()
            .filter(|c| c.conectado)
            .map(|c| c.id.clone())
            .collect()
    }

    fn entregar(&mut self, de: &str, topico: &str, carga: &[u8], retida: bool) -> Vec<Saida> {
        if retida {
            if carga.is_empty() {
                self.retidas.remove(topico);
            } else if self.retidas.len() < RETIDAS_MAX || self.retidas.contains_key(topico) {
                self.retidas.insert(topico.to_string(), carga.to_vec());
            }
        }
        if self.publicacoes.len() >= REGISTRO_MAX {
            self.publicacoes.remove(0);
        }
        self.publicacoes.push(Publicacao {
            de: de.to_string(),
            topico: topico.to_string(),
            carga: carga.to_vec(),
            retida,
        });
        let bytes = publish(topico, carga, false);
        self.clientes
            .iter()
            .filter(|(_, c)| c.conectado && c.filtros.iter().any(|f| topico_casa(f, topico)))
            .map(|(id, _)| Saida {
                conexao: *id,
                bytes: bytes.clone(),
                fechar: false,
            })
            .collect()
    }

    fn tratar(&mut self, con: u64, tipo: u8, flags: u8, corpo: &[u8]) -> Result<Vec<Saida>, ()> {
        let conectado = self.clientes.get(&con).is_some_and(|c| c.conectado);
        if tipo != CONNECT && !conectado {
            return Err(());
        }
        let responder = |bytes: Vec<u8>| {
            vec![Saida {
                conexao: con,
                bytes,
                fechar: false,
            }]
        };
        match tipo {
            CONNECT => {
                let mut pos = 0;
                let nome = ler_bloco(corpo, &mut pos).ok_or(())?;
                let nivel = *corpo.get(pos).ok_or(())?;
                let flags_con = *corpo.get(pos + 1).ok_or(())?;
                pos += 4; // nível, flags e keepalive
                if !(nome == b"MQTT" || nome == b"MQIsdp") {
                    return Err(());
                }
                if nivel != 4 && nivel != 3 {
                    return Ok(vec![Saida {
                        conexao: con,
                        bytes: vec![0x20, 2, 0, 1],
                        fechar: true,
                    }]);
                }
                let mut id = String::from_utf8_lossy(ler_bloco(corpo, &mut pos).ok_or(())?).into();
                if String::as_str(&id).is_empty() {
                    self.sequencia += 1;
                    id = format!("auto-{}", self.sequencia);
                }
                let vontade = if flags_con & 0x04 != 0 {
                    let t = String::from_utf8_lossy(ler_bloco(corpo, &mut pos).ok_or(())?).into();
                    let m = ler_bloco(corpo, &mut pos).ok_or(())?.to_vec();
                    Some((t, m, flags_con & 0x20 != 0))
                } else {
                    None
                };
                // Outro cliente com o mesmo id derruba o antigo (regra do MQTT).
                let mut saidas: Vec<Saida> = self
                    .clientes
                    .iter_mut()
                    .filter(|(k, c)| **k != con && c.conectado && c.id == id)
                    .map(|(k, c)| {
                        c.saiu_limpo = true;
                        c.conectado = false;
                        Saida {
                            conexao: *k,
                            bytes: Vec::new(),
                            fechar: true,
                        }
                    })
                    .collect();
                let c = self.clientes.entry(con).or_default();
                c.id = id;
                c.conectado = true;
                c.vontade = vontade;
                saidas.push(Saida {
                    conexao: con,
                    bytes: vec![0x20, 2, 0, 0],
                    fechar: false,
                });
                Ok(saidas)
            }
            PUBLISH => {
                let qos = (flags >> 1) & 3;
                let retida = flags & 1 != 0;
                let mut pos = 0;
                let topico =
                    String::from_utf8_lossy(ler_bloco(corpo, &mut pos).ok_or(())?).into_owned();
                let id_pacote = if qos > 0 {
                    let id = corpo.get(pos..pos + 2).ok_or(())?.to_vec();
                    pos += 2;
                    Some(id)
                } else {
                    None
                };
                if topico.is_empty() || topico.contains(['+', '#']) {
                    return Err(());
                }
                let de = self.clientes[&con].id.clone();
                let mut saidas = self.entregar(&de, &topico, &corpo[pos..], retida);
                match (qos, id_pacote) {
                    (1, Some(id)) => saidas.extend(responder(pacote(0x40, &id))),
                    (2, Some(id)) => saidas.extend(responder(pacote(0x50, &id))),
                    _ => {}
                }
                Ok(saidas)
            }
            PUBREL => {
                let id = corpo.get(..2).ok_or(())?;
                Ok(responder(pacote(0x70, id)))
            }
            SUBSCRIBE => {
                if corpo.len() < 5 {
                    return Err(());
                }
                let id = corpo[..2].to_vec();
                let mut pos = 2;
                let mut concedidos = Vec::new();
                let mut novos = Vec::new();
                while pos < corpo.len() {
                    let f =
                        String::from_utf8_lossy(ler_bloco(corpo, &mut pos).ok_or(())?).into_owned();
                    let q = *corpo.get(pos).ok_or(())?;
                    pos += 1;
                    concedidos.push(q.min(1));
                    novos.push(f);
                }
                let mut saidas = Vec::new();
                let mut resposta = id;
                resposta.extend_from_slice(&concedidos);
                saidas.extend(responder(pacote(0x90, &resposta)));
                for f in &novos {
                    for (t, c) in self.retidas.iter().filter(|(t, _)| topico_casa(f, t)) {
                        saidas.push(Saida {
                            conexao: con,
                            bytes: publish(t, c, true),
                            fechar: false,
                        });
                    }
                }
                let cli = self.clientes.get_mut(&con).ok_or(())?;
                for f in novos {
                    if !cli.filtros.contains(&f) && cli.filtros.len() < FILTROS_MAX {
                        cli.filtros.push(f);
                    }
                }
                Ok(saidas)
            }
            UNSUBSCRIBE => {
                if corpo.len() < 2 {
                    return Err(());
                }
                let mut pos = 2;
                let cli = self.clientes.get_mut(&con).ok_or(())?;
                while pos < corpo.len() {
                    let f =
                        String::from_utf8_lossy(ler_bloco(corpo, &mut pos).ok_or(())?).into_owned();
                    cli.filtros.retain(|x| *x != f);
                }
                Ok(responder(pacote(0xB0, &corpo[..2])))
            }
            PINGREQ => Ok(responder(vec![0xD0, 0])),
            DISCONNECT => {
                if let Some(c) = self.clientes.get_mut(&con) {
                    c.saiu_limpo = true;
                    c.vontade = None;
                }
                Ok(vec![Saida {
                    conexao: con,
                    bytes: Vec::new(),
                    fechar: true,
                }])
            }
            // PUBACK, PUBREC, PUBCOMP: o broker entrega em QoS 0, não espera nada.
            4 | 5 | 7 => Ok(Vec::new()),
            _ => Err(()),
        }
    }
}

impl AppTcp for Broker {
    fn dados(&mut self, conexao: u64, entrada: &[u8]) -> Vec<Saida> {
        let cli = self.clientes.entry(conexao).or_default();
        cli.buf.extend_from_slice(entrada);
        let mut saidas = Vec::new();
        while let Some(cli) = self.clientes.get(&conexao) {
            let buf = &cli.buf;
            if buf.is_empty() {
                break;
            }
            let (tam, usados) = match ler_tamanho(&buf[1..]) {
                None => break,
                Some(Err(())) => {
                    saidas.push(Saida {
                        conexao,
                        bytes: Vec::new(),
                        fechar: true,
                    });
                    break;
                }
                Some(Ok(x)) => x,
            };
            if tam > MAX_PACOTE {
                saidas.push(Saida {
                    conexao,
                    bytes: Vec::new(),
                    fechar: true,
                });
                break;
            }
            let total = 1 + usados + tam;
            if buf.len() < total {
                break;
            }
            let (tipo, flags) = (buf[0] >> 4, buf[0] & 0x0f);
            let corpo = buf[1 + usados..total].to_vec();
            let cli = self.clientes.get_mut(&conexao).unwrap();
            cli.buf.drain(..total);
            match self.tratar(conexao, tipo, flags, &corpo) {
                Ok(s) => saidas.extend(s),
                Err(()) => {
                    saidas.push(Saida {
                        conexao,
                        bytes: Vec::new(),
                        fechar: true,
                    });
                    break;
                }
            }
        }
        saidas
    }

    fn fechada(&mut self, conexao: u64) -> Vec<Saida> {
        let Some(cli) = self.clientes.remove(&conexao) else {
            return Vec::new();
        };
        match cli.vontade {
            Some((t, m, retida)) if !cli.saiu_limpo && cli.conectado => {
                self.entregar(&cli.id, &t, &m, retida)
            }
            _ => Vec::new(),
        }
    }
}

/// Monta pacotes de cliente para os testes e para quem quiser falar com o broker.
pub mod cliente {
    use super::pacote;

    fn bloco(s: &[u8], saida: &mut Vec<u8>) {
        saida.extend_from_slice(&(s.len() as u16).to_be_bytes());
        saida.extend_from_slice(s);
    }

    pub fn connect(id: &str, vontade: Option<(&str, &[u8])>) -> Vec<u8> {
        let mut c = Vec::new();
        bloco(b"MQTT", &mut c);
        c.push(4);
        c.push(if vontade.is_some() { 0x06 } else { 0x02 });
        c.extend_from_slice(&[0, 60]);
        bloco(id.as_bytes(), &mut c);
        if let Some((t, m)) = vontade {
            bloco(t.as_bytes(), &mut c);
            bloco(m, &mut c);
        }
        pacote(0x10, &c)
    }

    pub fn subscribe(id_pacote: u16, filtro: &str) -> Vec<u8> {
        let mut c = id_pacote.to_be_bytes().to_vec();
        bloco(filtro.as_bytes(), &mut c);
        c.push(0);
        pacote(0x82, &c)
    }

    pub fn publish_qos0(topico: &str, carga: &[u8], retida: bool) -> Vec<u8> {
        let mut c = Vec::new();
        bloco(topico.as_bytes(), &mut c);
        c.extend_from_slice(carga);
        pacote(0x30 | u8::from(retida), &c)
    }

    pub fn publish_qos1(id_pacote: u16, topico: &str, carga: &[u8]) -> Vec<u8> {
        let mut c = Vec::new();
        bloco(topico.as_bytes(), &mut c);
        c.extend_from_slice(&id_pacote.to_be_bytes());
        c.extend_from_slice(carga);
        pacote(0x32, &c)
    }

    pub fn disconnect() -> Vec<u8> {
        vec![0xE0, 0]
    }

    pub fn ping() -> Vec<u8> {
        vec![0xC0, 0]
    }

    /// Lê pacotes completos de um fluxo de bytes: `(tipo, flags, corpo)`.
    pub fn ler_pacotes(mut b: &[u8]) -> Vec<(u8, u8, Vec<u8>)> {
        let mut v = Vec::new();
        while b.len() >= 2 {
            let Some(Ok((tam, usados))) = super::ler_tamanho(&b[1..]) else {
                break;
            };
            let total = 1 + usados + tam;
            if b.len() < total {
                break;
            }
            v.push((b[0] >> 4, b[0] & 0xf, b[1 + usados..total].to_vec()));
            b = &b[total..];
        }
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tipos(s: &[Saida], con: u64) -> Vec<(u8, Vec<u8>)> {
        s.iter()
            .filter(|x| x.conexao == con)
            .flat_map(|x| cliente::ler_pacotes(&x.bytes))
            .map(|(t, _, c)| (t, c))
            .collect()
    }

    #[test]
    fn filtros_com_curinga() {
        assert!(topico_casa("sala/temp", "sala/temp"));
        assert!(topico_casa("sala/+", "sala/temp"));
        assert!(!topico_casa("sala/+", "sala/a/b"));
        assert!(topico_casa("sala/#", "sala/a/b"));
        assert!(topico_casa("#", "x/y"));
        assert!(!topico_casa("#", "$SYS/x"));
        assert!(!topico_casa("sala", "sala/temp"));
        assert!(topico_casa("sala/#", "sala"));
    }

    #[test]
    fn publicacao_chega_ao_assinante_e_retida_vale_depois() {
        let mut b = Broker::novo();
        assert_eq!(tipos(&b.dados(1, &cliente::connect("a", None)), 1)[0].0, 2);
        assert_eq!(tipos(&b.dados(2, &cliente::connect("b", None)), 2)[0].0, 2);
        let s = b.dados(2, &cliente::subscribe(7, "sala/+"));
        let suback = tipos(&s, 2);
        assert_eq!(suback[0].0, 9);
        assert_eq!(suback[0].1, vec![0, 7, 0]);
        let s = b.dados(1, &cliente::publish_qos0("sala/temp", b"21", true));
        let p = tipos(&s, 2);
        assert_eq!(p[0].0, PUBLISH);
        assert!(String::from_utf8_lossy(&p[0].1).ends_with("21"));
        // quem assina depois recebe a retida
        b.dados(3, &cliente::connect("c", None));
        let s = b.dados(3, &cliente::subscribe(1, "sala/#"));
        assert!(tipos(&s, 3).iter().any(|(t, _)| *t == PUBLISH));
        assert_eq!(b.publicacoes.len(), 1);
    }

    /// Auditoria run-2 (EMU-SA-10): publicações guardadas, retidas e filtros têm teto.
    #[test]
    fn broker_tem_teto_de_memoria() {
        let mut b = Broker::novo();
        b.dados(1, &cliente::connect("a", None));
        for i in 0..(RETIDAS_MAX + 100) {
            b.dados(1, &cliente::publish_qos0(&format!("t/{i}"), b"x", true));
            b.dados(1, &cliente::subscribe(1, &format!("f/{i}")));
        }
        assert!(
            b.publicacoes.len() <= REGISTRO_MAX,
            "{}",
            b.publicacoes.len()
        );
        assert!(b.retidas.len() <= RETIDAS_MAX, "{}", b.retidas.len());
        assert!(b.clientes[&1].filtros.len() <= FILTROS_MAX);
    }

    #[test]
    fn qos1_recebe_puback_e_pacote_picado_funciona() {
        let mut b = Broker::novo();
        let conn = cliente::connect("a", None);
        let (p1, p2) = conn.split_at(5);
        assert!(b.dados(1, p1).is_empty());
        assert_eq!(tipos(&b.dados(1, p2), 1)[0].0, 2);
        let s = b.dados(1, &cliente::publish_qos1(9, "t", b"x"));
        let r = tipos(&s, 1);
        assert_eq!(r[0], (4, vec![0, 9]));
        assert_eq!(tipos(&b.dados(1, &cliente::ping()), 1)[0].0, 13);
    }

    #[test]
    fn vontade_sai_quando_a_conexao_cai_sem_disconnect() {
        let mut b = Broker::novo();
        b.dados(1, &cliente::connect("amigo", None));
        b.dados(1, &cliente::subscribe(1, "status/#"));
        b.dados(
            2,
            &cliente::connect("sensor", Some(("status/sensor", b"offline"))),
        );
        let s = b.fechada(2);
        assert!(tipos(&s, 1).iter().any(|(t, _)| *t == PUBLISH));
        // com DISCONNECT a vontade não sai
        b.dados(
            3,
            &cliente::connect("limpo", Some(("status/limpo", b"offline"))),
        );
        b.dados(3, &cliente::disconnect());
        assert!(b.fechada(3).is_empty());
    }

    #[test]
    fn sem_connect_primeiro_derruba() {
        let mut b = Broker::novo();
        let s = b.dados(1, &cliente::subscribe(1, "a"));
        assert!(s[0].fechar);
    }
}
