//! Servidor HTTP virtual (dispositivo `servidor-http` do Mapa): rotas estáticas ou um tratador.
//!
//! HTTP/1.1 simples: uma requisição por conexão, `Connection: close`. Serve para o ESP32 fazer
//! `GET`/`POST` sem internet e para o modo Simulação mostrar a conversa.

use crate::servico::{AppTcp, Saida};
use std::collections::BTreeMap;

const METODOS: [&str; 7] = ["GET", "POST", "PUT", "DELETE", "HEAD", "OPTIONS", "PATCH"];
/// Maior requisição aceita (cabeçalho + corpo).
const MAX_REQUISICAO: usize = 256 * 1024;

/// Primeira linha da requisição ou da resposta, se o texto parece HTTP.
pub fn resumo(carga: &[u8]) -> Option<String> {
    let fim = carga
        .iter()
        .position(|b| *b == b'\r' || *b == b'\n')
        .unwrap_or(carga.len())
        .min(80);
    let linha = std::str::from_utf8(&carga[..fim]).ok()?;
    let comeca = METODOS.iter().any(|m| {
        linha
            .strip_prefix(m)
            .is_some_and(|resto| resto.starts_with(' '))
    });
    (comeca || linha.starts_with("HTTP/1.")).then(|| linha.to_string())
}

/// Requisição recebida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requisicao {
    pub metodo: String,
    pub caminho: String,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Vec<u8>,
}

/// Resposta a enviar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resposta {
    pub status: u16,
    pub tipo: String,
    pub corpo: Vec<u8>,
}

impl Resposta {
    pub fn texto(status: u16, corpo: &str) -> Self {
        Resposta {
            status,
            tipo: "text/plain; charset=utf-8".into(),
            corpo: corpo.as_bytes().to_vec(),
        }
    }

    fn bytes(&self, so_cabecalho: bool) -> Vec<u8> {
        let motivo = match self.status {
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            301 => "Moved Permanently",
            302 => "Found",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            413 => "Payload Too Large",
            500 => "Internal Server Error",
            _ => "OK",
        };
        let mut b = format!(
            "HTTP/1.1 {} {motivo}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nServer: emulador-mcu\r\n\r\n",
            self.status,
            self.tipo,
            self.corpo.len()
        )
        .into_bytes();
        if !so_cabecalho {
            b.extend_from_slice(&self.corpo);
        }
        b
    }
}

type Tratador = Box<dyn FnMut(&Requisicao) -> Option<Resposta> + Send>;

/// Quantas requisições o servidor guarda em `requisicoes` (as mais recentes). O cliente pode ser
/// uma máquina da LAN numa porta publicada: o registro não pode crescer sem fim (EMU-SA-10).
pub const REGISTRO_MAX: usize = 256;

/// Servidor com rotas fixas e, opcionalmente, um tratador que decide primeiro.
pub struct ServidorHttp {
    rotas: BTreeMap<String, Resposta>,
    tratador: Option<Tratador>,
    parciais: BTreeMap<u64, Vec<u8>>,
    /// As últimas [`REGISTRO_MAX`] requisições, para o teste ou o painel conferir.
    pub requisicoes: Vec<Requisicao>,
}

impl Default for ServidorHttp {
    fn default() -> Self {
        Self::novo()
    }
}

impl ServidorHttp {
    pub fn novo() -> Self {
        ServidorHttp {
            rotas: BTreeMap::new(),
            tratador: None,
            parciais: BTreeMap::new(),
            requisicoes: Vec::new(),
        }
    }

    /// `GET caminho` responde 200 com `corpo`.
    pub fn rota(mut self, caminho: &str, tipo: &str, corpo: &[u8]) -> Self {
        self.rotas.insert(
            caminho.to_string(),
            Resposta {
                status: 200,
                tipo: tipo.to_string(),
                corpo: corpo.to_vec(),
            },
        );
        self
    }

    /// Tratador próprio (ex.: eco, contador). `None` cai nas rotas fixas.
    pub fn com_tratador(
        mut self,
        f: impl FnMut(&Requisicao) -> Option<Resposta> + Send + 'static,
    ) -> Self {
        self.tratador = Some(Box::new(f));
        self
    }

    fn responder(&mut self, req: &Requisicao) -> Resposta {
        if let Some(t) = self.tratador.as_mut() {
            if let Some(r) = t(req) {
                return r;
            }
        }
        let caminho = req.caminho.split('?').next().unwrap_or("/");
        match (req.metodo.as_str(), self.rotas.get(caminho)) {
            ("GET" | "HEAD", Some(r)) => r.clone(),
            (_, Some(_)) => Resposta::texto(405, "método não permitido\n"),
            _ => Resposta::texto(404, "não encontrado\n"),
        }
    }
}

/// Tenta ler uma requisição completa; `None` se ainda faltam bytes.
fn ler_requisicao(b: &[u8]) -> Option<Result<Requisicao, ()>> {
    let fim_cab = b.windows(4).position(|w| w == b"\r\n\r\n")?;
    let cab = match std::str::from_utf8(&b[..fim_cab]) {
        Ok(c) => c,
        Err(_) => return Some(Err(())),
    };
    let mut linhas = cab.split("\r\n");
    let primeira = linhas.next().unwrap_or("");
    let mut partes = primeira.split(' ');
    let (Some(metodo), Some(caminho), Some(versao)) = (partes.next(), partes.next(), partes.next())
    else {
        return Some(Err(()));
    };
    if !versao.starts_with("HTTP/1.") {
        return Some(Err(()));
    }
    let cabecalhos: Vec<(String, String)> = linhas
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let tam: usize = cabecalhos
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let inicio = fim_cab + 4;
    if b.len() < inicio + tam {
        return None;
    }
    Some(Ok(Requisicao {
        metodo: metodo.to_string(),
        caminho: caminho.to_string(),
        cabecalhos,
        corpo: b[inicio..inicio + tam].to_vec(),
    }))
}

impl AppTcp for ServidorHttp {
    fn dados(&mut self, conexao: u64, entrada: &[u8]) -> Vec<Saida> {
        let buf = self.parciais.entry(conexao).or_default();
        buf.extend_from_slice(entrada);
        if buf.len() > MAX_REQUISICAO {
            self.parciais.remove(&conexao);
            return vec![Saida {
                conexao,
                bytes: Resposta::texto(413, "grande demais\n").bytes(false),
                fechar: true,
            }];
        }
        match ler_requisicao(buf) {
            None => Vec::new(),
            Some(Err(())) => {
                self.parciais.remove(&conexao);
                vec![Saida {
                    conexao,
                    bytes: Resposta::texto(400, "requisição inválida\n").bytes(false),
                    fechar: true,
                }]
            }
            Some(Ok(req)) => {
                self.parciais.remove(&conexao);
                let resp = self.responder(&req);
                let head = req.metodo == "HEAD";
                if self.requisicoes.len() >= REGISTRO_MAX {
                    self.requisicoes.remove(0);
                }
                self.requisicoes.push(req);
                vec![Saida {
                    conexao,
                    bytes: resp.bytes(head),
                    fechar: true,
                }]
            }
        }
    }

    fn fechada(&mut self, conexao: u64) -> Vec<Saida> {
        self.parciais.remove(&conexao);
        Vec::new()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resume_requisicao_e_resposta() {
        assert_eq!(
            resumo(b"GET /a HTTP/1.1\r\nHost: x").unwrap(),
            "GET /a HTTP/1.1"
        );
        assert_eq!(resumo(b"HTTP/1.1 200 OK\r\n").unwrap(), "HTTP/1.1 200 OK");
        assert!(resumo(b"\x10\x0c\x00\x04MQTT").is_none());
        assert!(resumo(b"GETX /").is_none());
    }

    #[test]
    fn responde_rota_e_404_e_junta_pedaco() {
        let mut s = ServidorHttp::novo().rota("/", "text/plain", b"ola");
        assert!(s.dados(1, b"GET / HT").is_empty());
        let r = s.dados(1, b"TP/1.1\r\nHost: a\r\n\r\n");
        let txt = String::from_utf8(r[0].bytes.clone()).unwrap();
        assert!(txt.starts_with("HTTP/1.1 200 OK"));
        assert!(txt.ends_with("ola"));
        assert!(r[0].fechar);
        let r = s.dados(2, b"GET /x HTTP/1.1\r\n\r\n");
        assert!(String::from_utf8_lossy(&r[0].bytes).starts_with("HTTP/1.1 404"));
        assert_eq!(s.requisicoes.len(), 2);
    }

    /// Auditoria run-2 (EMU-SA-10): o registro de requisições tem teto (o cliente pode ser uma
    /// máquina da LAN numa porta publicada, ou o firmware).
    #[test]
    fn registro_de_requisicoes_tem_teto() {
        let mut s = ServidorHttp::novo().rota("/", "text/plain", b"ola");
        for c in 0..(REGISTRO_MAX as u64 + 100) {
            s.dados(c, b"GET / HTTP/1.1\r\n\r\n");
        }
        assert!(
            s.requisicoes.len() <= REGISTRO_MAX,
            "{}",
            s.requisicoes.len()
        );
    }

    #[test]
    fn post_espera_o_corpo() {
        let mut s = ServidorHttp::novo().com_tratador(|r| {
            (r.metodo == "POST").then(|| Resposta::texto(201, &format!("{}", r.corpo.len())))
        });
        assert!(s
            .dados(1, b"POST /d HTTP/1.1\r\nContent-Length: 5\r\n\r\nab")
            .is_empty());
        let r = s.dados(1, b"cde");
        assert!(String::from_utf8_lossy(&r[0].bytes).starts_with("HTTP/1.1 201"));
        assert_eq!(s.requisicoes[0].corpo, b"abcde");
    }
}
