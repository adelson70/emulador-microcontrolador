//! Modo Ponte: quadros do dispositivo saem pela placa de rede real do PC (docs/12, modo 4).
//!
//! **Atrás da feature `ponte`, desligada por padrão.** Mexe na LAN real e precisa de privilégio
//! (Npcap no Windows, `CAP_NET_RAW` no Linux). Nesta fase o código só é compilado: não foi
//! executado contra uma rede de verdade. Antes de usar, ler a seção "Segurança" do docs/12.
//!
//! Wi-Fi do PC exige MAC-NAT (a placa não aceita MAC alheio): ainda não feito. Em cabo funciona
//! como switch.

use std::io;

/// Uma porta que leva quadros Ethernet para fora do laboratório (placa real ou, nos testes,
/// uma fila em memória).
pub trait PortaExterna: Send {
    /// Envia um quadro Ethernet sem FCS.
    fn enviar(&mut self, quadro: &[u8]) -> io::Result<()>;
    /// Próximo quadro recebido, sem bloquear.
    fn receber(&mut self) -> Option<Vec<u8>>;
}

#[cfg(feature = "ponte")]
pub use real::{listar_interfaces, PonteReal};

#[cfg(feature = "ponte")]
#[allow(unsafe_code)]
mod real {
    use super::PortaExterna;
    use std::io;

    /// Quem pede a ponte confirma que sabe que o dispositivo vai aparecer na LAN real.
    fn exigir_confirmacao(confirmado: bool) -> io::Result<()> {
        if confirmado {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "a ponte coloca o dispositivo na LAN real: confirme explicitamente",
            ))
        }
    }

    // ---------------------------------------------------------------- Windows (Npcap)
    #[cfg(windows)]
    mod sistema {
        use libloading::{Library, Symbol};
        use std::ffi::{c_char, c_int, c_uchar, c_void, CStr, CString};
        use std::io;

        #[repr(C)]
        struct Cabecalho {
            seg: i32,
            useg: i32,
            caplen: u32,
            len: u32,
        }

        #[repr(C)]
        struct Interface {
            proxima: *mut Interface,
            nome: *mut c_char,
            descricao: *mut c_char,
            enderecos: *mut c_void,
            flags: u32,
        }

        type AbrirVivo =
            unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> *mut c_void;
        type Enviar = unsafe extern "C" fn(*mut c_void, *const c_uchar, c_int) -> c_int;
        type Proximo =
            unsafe extern "C" fn(*mut c_void, *mut *mut Cabecalho, *mut *const c_uchar) -> c_int;
        type Fechar = unsafe extern "C" fn(*mut c_void);
        type Listar = unsafe extern "C" fn(*mut *mut Interface, *mut c_char) -> c_int;
        type LiberarLista = unsafe extern "C" fn(*mut Interface);

        /// Carrega o `wpcap.dll` do Npcap (o app não o embute: licença do Npcap).
        fn carregar() -> io::Result<Library> {
            // Só caminhos absolutos do sistema: um "wpcap.dll" solto seria procurado primeiro na
            // pasta do executável (ex.: Downloads), onde outra DLL com esse nome rodaria no lugar.
            let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            let caminhos = [
                format!("{raiz}\\System32\\Npcap\\wpcap.dll"),
                format!("{raiz}\\System32\\wpcap.dll"),
            ];
            let mut ultimo = None;
            for c in &caminhos {
                // SAFETY: carregar uma DLL executa o código de inicialização dela; é o Npcap
                // instalado pelo usuário, que é o objetivo desta função.
                match unsafe { Library::new(c) } {
                    Ok(l) => return Ok(l),
                    Err(e) => ultimo = Some(e),
                }
            }
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "Npcap não encontrado ({}). Instale em https://npcap.com",
                    ultimo.map(|e| e.to_string()).unwrap_or_default()
                ),
            ))
        }

        pub fn listar() -> io::Result<Vec<(String, String)>> {
            let lib = carregar()?;
            // SAFETY: assinaturas conforme a API do libpcap/Npcap.
            unsafe {
                let listar: Symbol<Listar> =
                    lib.get(b"pcap_findalldevs\0").map_err(io::Error::other)?;
                let liberar: Symbol<LiberarLista> =
                    lib.get(b"pcap_freealldevs\0").map_err(io::Error::other)?;
                let mut erro = [0 as c_char; 256];
                let mut lista: *mut Interface = std::ptr::null_mut();
                if listar(&mut lista, erro.as_mut_ptr()) != 0 {
                    return Err(io::Error::other(
                        CStr::from_ptr(erro.as_ptr()).to_string_lossy().into_owned(),
                    ));
                }
                let mut v = Vec::new();
                let mut p = lista;
                while !p.is_null() {
                    let nome = CStr::from_ptr((*p).nome).to_string_lossy().into_owned();
                    let desc = if (*p).descricao.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr((*p).descricao)
                            .to_string_lossy()
                            .into_owned()
                    };
                    v.push((nome, desc));
                    p = (*p).proxima;
                }
                liberar(lista);
                Ok(v)
            }
        }

        pub struct Canal {
            _lib: Library,
            pcap: *mut c_void,
            enviar: Enviar,
            proximo: Proximo,
            fechar: Fechar,
        }

        // SAFETY: o handle do pcap só é usado por quem tem `&mut Canal`.
        unsafe impl Send for Canal {}

        impl Canal {
            pub fn abrir(interface: &str) -> io::Result<Self> {
                let lib = carregar()?;
                let nome = CString::new(interface).map_err(io::Error::other)?;
                // SAFETY: símbolos e assinaturas do libpcap; ponteiros válidos durante a chamada.
                unsafe {
                    let abrir: Symbol<AbrirVivo> =
                        lib.get(b"pcap_open_live\0").map_err(io::Error::other)?;
                    let enviar: Symbol<Enviar> =
                        lib.get(b"pcap_sendpacket\0").map_err(io::Error::other)?;
                    let proximo: Symbol<Proximo> =
                        lib.get(b"pcap_next_ex\0").map_err(io::Error::other)?;
                    let fechar: Symbol<Fechar> =
                        lib.get(b"pcap_close\0").map_err(io::Error::other)?;
                    let (enviar, proximo, fechar) = (*enviar, *proximo, *fechar);
                    let mut erro = [0 as c_char; 256];
                    // promíscuo (1): precisamos ouvir quadros para o MAC do dispositivo; 1 ms de
                    // espera na leitura, para `pcap_next_ex` não bloquear o laço.
                    let pcap = abrir(nome.as_ptr(), 65_535, 1, 1, erro.as_mut_ptr());
                    if pcap.is_null() {
                        return Err(io::Error::other(
                            CStr::from_ptr(erro.as_ptr()).to_string_lossy().into_owned(),
                        ));
                    }
                    Ok(Canal {
                        _lib: lib,
                        pcap,
                        enviar,
                        proximo,
                        fechar,
                    })
                }
            }

            pub fn enviar(&mut self, q: &[u8]) -> io::Result<()> {
                // SAFETY: `pcap` aberto por `abrir`; `q` vale durante a chamada.
                let r = unsafe { (self.enviar)(self.pcap, q.as_ptr(), q.len() as c_int) };
                if r == 0 {
                    Ok(())
                } else {
                    Err(io::Error::other("pcap_sendpacket falhou"))
                }
            }

            pub fn receber(&mut self) -> Option<Vec<u8>> {
                let mut cab: *mut Cabecalho = std::ptr::null_mut();
                let mut dados: *const c_uchar = std::ptr::null();
                // SAFETY: após retorno 1, `cab` e `dados` valem até a próxima chamada; copiamos já.
                unsafe {
                    if (self.proximo)(self.pcap, &mut cab, &mut dados) != 1
                        || cab.is_null()
                        || dados.is_null()
                    {
                        return None;
                    }
                    Some(std::slice::from_raw_parts(dados, (*cab).caplen as usize).to_vec())
                }
            }
        }

        impl Drop for Canal {
            fn drop(&mut self) {
                // SAFETY: `pcap` é nosso e só é fechado aqui.
                unsafe { (self.fechar)(self.pcap) }
            }
        }
    }

    // ---------------------------------------------------------------- Linux (AF_PACKET)
    #[cfg(target_os = "linux")]
    mod sistema {
        use std::ffi::CString;
        use std::io;

        pub fn listar() -> io::Result<Vec<(String, String)>> {
            let mut v = Vec::new();
            for e in std::fs::read_dir("/sys/class/net")? {
                let n = e?.file_name().to_string_lossy().into_owned();
                v.push((n.clone(), n));
            }
            Ok(v)
        }

        pub struct Canal {
            fd: libc::c_int,
        }

        impl Canal {
            pub fn abrir(interface: &str) -> io::Result<Self> {
                let nome = CString::new(interface).map_err(io::Error::other)?;
                // SAFETY: chamadas de socket com argumentos válidos; o fd é fechado no Drop.
                unsafe {
                    let indice = libc::if_nametoindex(nome.as_ptr());
                    if indice == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    let proto = (libc::ETH_P_ALL as u16).to_be() as libc::c_int;
                    let fd =
                        libc::socket(libc::AF_PACKET, libc::SOCK_RAW | libc::SOCK_NONBLOCK, proto);
                    if fd < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    let mut fim: libc::sockaddr_ll = std::mem::zeroed();
                    fim.sll_family = libc::AF_PACKET as u16;
                    fim.sll_protocol = (libc::ETH_P_ALL as u16).to_be();
                    fim.sll_ifindex = indice as i32;
                    if libc::bind(
                        fd,
                        &fim as *const _ as *const libc::sockaddr,
                        std::mem::size_of::<libc::sockaddr_ll>() as u32,
                    ) < 0
                    {
                        let e = io::Error::last_os_error();
                        libc::close(fd);
                        return Err(e);
                    }
                    let mut mr: libc::packet_mreq = std::mem::zeroed();
                    mr.mr_ifindex = indice as i32;
                    mr.mr_type = libc::PACKET_MR_PROMISC as u16;
                    libc::setsockopt(
                        fd,
                        libc::SOL_PACKET,
                        libc::PACKET_ADD_MEMBERSHIP,
                        &mr as *const _ as *const libc::c_void,
                        std::mem::size_of::<libc::packet_mreq>() as u32,
                    );
                    Ok(Canal { fd })
                }
            }

            pub fn enviar(&mut self, q: &[u8]) -> io::Result<()> {
                // SAFETY: `fd` aberto; `q` vale durante a chamada.
                let r =
                    unsafe { libc::send(self.fd, q.as_ptr() as *const libc::c_void, q.len(), 0) };
                if r < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            }

            pub fn receber(&mut self) -> Option<Vec<u8>> {
                let mut buf = vec![0u8; 2048];
                // SAFETY: `buf` tem 2048 bytes; `sll` recebe o tipo de pacote (para ignorar os
                // que nós mesmos enviamos).
                unsafe {
                    let mut sll: libc::sockaddr_ll = std::mem::zeroed();
                    let mut tam = std::mem::size_of::<libc::sockaddr_ll>() as u32;
                    let n = libc::recvfrom(
                        self.fd,
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                        0,
                        &mut sll as *mut _ as *mut libc::sockaddr,
                        &mut tam,
                    );
                    if n <= 0 || sll.sll_pkttype == libc::PACKET_OUTGOING as u8 {
                        return None;
                    }
                    buf.truncate(n as usize);
                    Some(buf)
                }
            }
        }

        impl Drop for Canal {
            fn drop(&mut self) {
                // SAFETY: `fd` é nosso e só é fechado aqui.
                unsafe {
                    libc::close(self.fd);
                }
            }
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    mod sistema {
        use std::io;
        pub fn listar() -> io::Result<Vec<(String, String)>> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "ponte só em Windows e Linux",
            ))
        }
        pub struct Canal;
        impl Canal {
            pub fn abrir(_: &str) -> io::Result<Self> {
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "ponte só em Windows e Linux",
                ))
            }
            pub fn enviar(&mut self, _: &[u8]) -> io::Result<()> {
                Ok(())
            }
            pub fn receber(&mut self) -> Option<Vec<u8>> {
                None
            }
        }
    }

    /// Interfaces que a ponte pode usar: `(nome, descrição)`.
    pub fn listar_interfaces() -> io::Result<Vec<(String, String)>> {
        sistema::listar()
    }

    /// A placa de rede real do PC.
    pub struct PonteReal {
        canal: sistema::Canal,
    }

    impl PonteReal {
        /// Abre a interface. `confirmado` precisa ser `true`: o dispositivo aparece na LAN real.
        pub fn abrir(interface: &str, confirmado: bool) -> io::Result<Self> {
            exigir_confirmacao(confirmado)?;
            Ok(PonteReal {
                canal: sistema::Canal::abrir(interface)?,
            })
        }
    }

    impl PortaExterna for PonteReal {
        fn enviar(&mut self, quadro: &[u8]) -> io::Result<()> {
            self.canal.enviar(quadro)
        }
        fn receber(&mut self) -> Option<Vec<u8>> {
            self.canal.receber()
        }
    }
}
