//! Ponte entre um socket TCP do smoltcp (lado do dispositivo) e um `TcpStream` do PC.
//!
//! Serve ao NAT (o dispositivo abre conexão para fora) e à publicação de portas (alguém no PC ou
//! na LAN abre conexão para o dispositivo). Tudo não bloqueante: quem chama roda `avancar` a cada
//! volta do laço da simulação.

use smoltcp::socket::tcp::{Socket, State};
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

/// Quanto cada sentido guarda antes de segurar a leitura (contrapressão).
const LIMITE: usize = 32 * 1024;
const TEMPO_CONEXAO: Duration = Duration::from_secs(5);

enum Ligacao {
    Conectando(Receiver<io::Result<TcpStream>>),
    Aberta(TcpStream),
    Morta,
}

/// Uma conexão em trânsito.
pub struct Relay {
    ligacao: Ligacao,
    para_pc: Vec<u8>,
    para_dispositivo: VecDeque<u8>,
    pc_fechou: bool,
    shutdown_feito: bool,
    destino: String,
}

impl Relay {
    pub fn destino(&self) -> &str {
        &self.destino
    }

    /// Conecta ao PC em uma thread (o `connect` bloqueia).
    pub fn conectando(destino: SocketAddr) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(TcpStream::connect_timeout(&destino, TEMPO_CONEXAO));
        });
        Relay {
            ligacao: Ligacao::Conectando(rx),
            para_pc: Vec::new(),
            para_dispositivo: VecDeque::new(),
            pc_fechou: false,
            shutdown_feito: false,
            destino: destino.to_string(),
        }
    }

    /// Conexão que o PC já aceitou (porta publicada).
    pub fn aberta(stream: TcpStream, destino: String) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        Ok(Relay {
            ligacao: Ligacao::Aberta(stream),
            para_pc: Vec::new(),
            para_dispositivo: VecDeque::new(),
            pc_fechou: false,
            shutdown_feito: false,
            destino,
        })
    }

    /// Anda um passo. Devolve `true` quando acabou e o socket pode ser removido.
    pub fn avancar(&mut self, sock: &mut Socket) -> bool {
        match sock.state() {
            State::Closed => return true,
            State::Listen | State::SynReceived | State::SynSent => return false,
            _ => {}
        }
        if let Ligacao::Conectando(rx) = &self.ligacao {
            match rx.try_recv() {
                Ok(Ok(st)) => {
                    let _ = st.set_nonblocking(true);
                    let _ = st.set_nodelay(true);
                    self.ligacao = Ligacao::Aberta(st);
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    // Não alcançou o destino: o dispositivo recebe RST.
                    sock.abort();
                    self.ligacao = Ligacao::Morta;
                    return false;
                }
                Err(TryRecvError::Empty) => return false,
            }
        }
        let Ligacao::Aberta(st) = &mut self.ligacao else {
            return false;
        };
        let mut morreu = false;
        // dispositivo -> PC
        let mut tmp = [0u8; 4096];
        while self.para_pc.len() < LIMITE && sock.can_recv() {
            match sock.recv_slice(&mut tmp) {
                Ok(n) if n > 0 => self.para_pc.extend_from_slice(&tmp[..n]),
                _ => break,
            }
        }
        while !self.para_pc.is_empty() {
            match st.write(&self.para_pc) {
                Ok(0) => break,
                Ok(n) => {
                    self.para_pc.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => {
                    morreu = true;
                    break;
                }
            }
        }
        if !morreu
            && self.para_pc.is_empty()
            && !sock.may_recv()
            && !sock.can_recv()
            && !self.shutdown_feito
        {
            let _ = st.shutdown(Shutdown::Write);
            self.shutdown_feito = true;
        }
        // PC -> dispositivo
        while !morreu && !self.pc_fechou && self.para_dispositivo.len() < LIMITE {
            match st.read(&mut tmp) {
                Ok(0) => self.pc_fechou = true,
                Ok(n) => self.para_dispositivo.extend(&tmp[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => morreu = true,
            }
        }
        while !morreu && !self.para_dispositivo.is_empty() && sock.can_send() {
            let (a, _) = self.para_dispositivo.as_slices();
            match sock.send_slice(a) {
                Ok(n) if n > 0 => {
                    self.para_dispositivo.drain(..n);
                }
                _ => break,
            }
        }
        if morreu {
            sock.abort();
            self.ligacao = Ligacao::Morta;
        } else if self.pc_fechou && self.para_dispositivo.is_empty() && sock.may_send() {
            sock.close();
        }
        false
    }
}
