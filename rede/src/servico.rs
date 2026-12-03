//! Hosts de serviço da rede virtual: um servidor TCP em uma porta, com a aplicação (HTTP,
//! MQTT…) plugada por um trait. Cada servidor tem MAC e IP próprios, como uma placa de verdade.

use crate::pilha::Pilha;
use crate::quadro::{Eth, Ipv4, Mac, Tcp, ETH_IPV4};
use smoltcp::iface::SocketHandle;
use smoltcp::socket::tcp::{Socket, SocketBuffer, State};
use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::net::Ipv4Addr;

const BUFFER: usize = 16 * 1024;
const MAX_CONEXOES: usize = 64;

/// O que a aplicação manda fazer: escrever em uma conexão e/ou fechá-la.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saida {
    pub conexao: u64,
    pub bytes: Vec<u8>,
    pub fechar: bool,
}

/// Aplicação sobre TCP (o servidor cuida de sockets, ela só vê bytes por conexão).
pub trait AppTcp: Send + Any {
    /// Conexão aberta.
    fn nova(&mut self, _conexao: u64) -> Vec<Saida> {
        Vec::new()
    }
    /// Bytes chegaram (podem vir picados).
    fn dados(&mut self, conexao: u64, entrada: &[u8]) -> Vec<Saida>;
    /// A conexão acabou (fechada por qualquer lado ou derrubada).
    fn fechada(&mut self, _conexao: u64) -> Vec<Saida> {
        Vec::new()
    }
}

impl dyn AppTcp {
    /// Acesso à aplicação concreta (ex.: `Broker`) para conferir estado.
    pub fn como<T: AppTcp>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut::<T>()
    }
}

struct Conexao {
    id: u64,
    pendente: VecDeque<u8>,
    fechar: bool,
    encerrada: bool,
}

/// Servidor TCP em `ip:porta`.
pub struct ServidorTcp {
    pub nome: String,
    pub ip: Ipv4Addr,
    pub porta: u16,
    pub pilha: Pilha,
    app: Box<dyn AppTcp>,
    conexoes: BTreeMap<SocketHandle, Conexao>,
    proximo_id: u64,
    saida: Vec<Vec<u8>>,
}

fn novo_socket() -> Socket<'static> {
    Socket::new(
        SocketBuffer::new(vec![0u8; BUFFER]),
        SocketBuffer::new(vec![0u8; BUFFER]),
    )
}

impl ServidorTcp {
    pub fn novo(
        nome: &str,
        mac: Mac,
        ip: Ipv4Addr,
        roteador: Ipv4Addr,
        porta: u16,
        app: Box<dyn AppTcp>,
        agora_us: u64,
    ) -> Self {
        ServidorTcp {
            nome: nome.to_string(),
            ip,
            porta,
            pilha: Pilha::nova(mac, Some((ip, 24)), Some(roteador), false, agora_us),
            app,
            conexoes: BTreeMap::new(),
            proximo_id: 1,
            saida: Vec::new(),
        }
    }

    pub fn mac(&self) -> Mac {
        self.pilha.mac
    }

    pub fn app(&mut self) -> &mut dyn AppTcp {
        self.app.as_mut()
    }

    pub fn conexoes_abertas(&self) -> usize {
        self.conexoes.values().filter(|c| !c.encerrada).count()
    }

    fn ha_ouvinte(&self) -> bool {
        self.pilha.sockets.iter().any(
            |(_, s)| matches!(s, smoltcp::socket::Socket::Tcp(t) if t.state() == State::Listen),
        )
    }

    fn abrir_ouvinte(&mut self) {
        if self.conexoes.len() < MAX_CONEXOES {
            let mut s = novo_socket();
            let _ = s.listen(self.porta);
            self.pilha.sockets.add(s);
        }
    }

    /// Um quadro chegou. Cada SYN novo precisa de um socket ouvindo, então a pilha anda a cada
    /// quadro (vários clientes ao mesmo tempo não se atropelam).
    pub fn entrada(&mut self, quadro: Vec<u8>, agora_us: u64) {
        let syn = Eth::ler(&quadro)
            .filter(|e| e.tipo == ETH_IPV4)
            .and_then(|e| Ipv4::ler(e.carga).filter(|i| i.protocolo == 6 && i.destino == self.ip))
            .and_then(|i| Tcp::ler(i.carga).filter(|t| t.e_syn() && t.porta_destino == self.porta));
        if syn.is_some() && !self.ha_ouvinte() {
            self.abrir_ouvinte();
        }
        self.pilha.entrada(quadro);
        self.saida.extend(self.pilha.poll(agora_us));
    }

    fn aplicar(&mut self, saidas: Vec<Saida>) {
        for s in saidas {
            if let Some(c) = self.conexoes.values_mut().find(|c| c.id == s.conexao) {
                c.pendente.extend(s.bytes);
                c.fechar |= s.fechar;
            }
        }
    }

    /// Roda a pilha e a aplicação; devolve os quadros para o switch.
    pub fn poll(&mut self, agora_us: u64) -> Vec<Vec<u8>> {
        let mut quadros = std::mem::take(&mut self.saida);
        for _ in 0..6 {
            quadros.extend(self.pilha.poll(agora_us));
            if !self.trabalhar() {
                break;
            }
        }
        quadros.extend(self.pilha.poll(agora_us));
        quadros
    }

    /// Passa os bytes entre sockets e aplicação. `true` se algo mudou (vale outra volta).
    fn trabalhar(&mut self) -> bool {
        let mut mudou = false;
        // Sempre há um socket ouvindo (enquanto couber).
        if !self.ha_ouvinte() {
            self.abrir_ouvinte();
        }
        let handles: Vec<SocketHandle> = self.pilha.sockets.iter().map(|(h, _)| h).collect();
        let mut saidas = Vec::new();
        for h in handles {
            let s = self.pilha.sockets.get_mut::<Socket>(h);
            let estado = s.state();
            let ativa = matches!(estado, State::Established | State::CloseWait);
            if ativa && !self.conexoes.contains_key(&h) {
                let id = self.proximo_id;
                self.proximo_id += 1;
                self.conexoes.insert(
                    h,
                    Conexao {
                        id,
                        pendente: VecDeque::new(),
                        fechar: false,
                        encerrada: false,
                    },
                );
                saidas.extend(self.app.nova(id));
                mudou = true;
            }
            let Some(c) = self.conexoes.get_mut(&h) else {
                if estado == State::Closed {
                    self.pilha.sockets.remove(h);
                }
                continue;
            };
            let s = self.pilha.sockets.get_mut::<Socket>(h);
            // Entrada.
            while s.can_recv() {
                let mut buf = [0u8; 2048];
                match s.recv_slice(&mut buf) {
                    Ok(n) if n > 0 => {
                        saidas.extend(self.app.dados(c.id, &buf[..n]));
                        mudou = true;
                    }
                    _ => break,
                }
            }
            // O outro lado fechou: fecha o nosso quando o que falta sair tiver saído.
            if estado == State::CloseWait && c.pendente.is_empty() {
                s.close();
                mudou = true;
            }
            // Fim da conexão.
            if !ativa && !c.encerrada && !matches!(estado, State::Listen | State::SynReceived) {
                c.encerrada = true;
                saidas.extend(self.app.fechada(c.id));
                mudou = true;
            }
            if estado == State::Closed {
                self.conexoes.remove(&h);
                self.pilha.sockets.remove(h);
            }
        }
        self.aplicar(saidas);
        // Saída.
        for (h, c) in self.conexoes.iter_mut() {
            let s = self.pilha.sockets.get_mut::<Socket>(*h);
            while !c.pendente.is_empty() && s.can_send() {
                let (a, _) = c.pendente.as_slices();
                match s.send_slice(a) {
                    Ok(n) if n > 0 => {
                        c.pendente.drain(..n);
                        mudou = true;
                    }
                    _ => break,
                }
            }
            if c.fechar && c.pendente.is_empty() && !c.encerrada && s.is_open() && s.may_send() {
                s.close();
                mudou = true;
            }
        }
        mudou
    }
}
