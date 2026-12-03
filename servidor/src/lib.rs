//! Servidor local do app: guarda o laboratório (com desfazer e salvamento), serve a interface e
//! transmite cada mudança ao vivo por WebSocket. Quando quem age é o agente (MCP), espera a
//! interface terminar a animação do cursor antes de responder — assim o usuário vê o agente
//! trabalhar em tempo real.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use laboratorio::{aplicar, estado_publico, Comando, Laboratorio};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, Mutex};

mod aula;
mod exec;
mod rede_lab;
pub mod sessao;

const INDEX: &str = include_str!("../../app/ui/index.html");
const APP_JS: &str = include_str!("../../app/ui/app.js");
const EXECUCAO_JS: &str = include_str!("../../app/ui/execucao.js");
const EDITOR_JS: &str = include_str!("../../app/ui/editor.js");
const ESTILO: &str = include_str!("../../app/ui/estilo.css");
const SIMULACAO_JS: &str = include_str!("../../app/ui/simulacao.js");

/// Quanto o agente espera, no máximo, a interface terminar uma animação.
const ESPERA_ANIMACAO: Duration = Duration::from_secs(20);
const MAX_HISTORICO: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ator {
    Agente,
    Usuario,
}

impl Ator {
    pub fn nome(self) -> &'static str {
        match self {
            Ator::Agente => "agente",
            Ator::Usuario => "usuario",
        }
    }
}

struct Interno {
    lab: Laboratorio,
    historico: Vec<Laboratorio>,
    arquivo: Option<PathBuf>,
    /// Aula aberta, gravação em andamento e último firmware de cada dispositivo.
    aula: aula::EstadoAula,
}

pub struct App {
    interno: Mutex<Interno>,
    tx: broadcast::Sender<String>,
    sessoes: Arc<exec::Sessoes>,
    acks: std::sync::Mutex<HashMap<u64, oneshot::Sender<()>>>,
    clientes: AtomicUsize,
    seq: AtomicU64,
    porta: u16,
    /// Segredo desta sessão (EMU-SA-02): exigido em `/api/*` e `/ws`.
    chave: String,
}

/// Lê um laboratório de um arquivo JSON.
pub async fn ler_arquivo(caminho: &std::path::Path) -> Result<Laboratorio, String> {
    if eh_zip(caminho) {
        let tam = tokio::fs::metadata(caminho)
            .await
            .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?
            .len();
        if tam > importar::projeto::MAXIMO_ZIP as u64 {
            return Err(format!("{} passa do limite de 64 MiB", caminho.display()));
        }
        let bytes = tokio::fs::read(caminho)
            .await
            .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
        return tokio::task::spawn_blocking(move || importar::projeto::desempacotar(&bytes))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{}: {e}", caminho.display()));
    }
    let tam = tokio::fs::metadata(caminho)
        .await
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?
        .len();
    if tam > MAXIMO_JSON {
        return Err(format!("{} passa do limite de 16 MiB", caminho.display()));
    }
    let txt = tokio::fs::read_to_string(caminho)
        .await
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    let lab: Laboratorio = serde_json::from_str(&txt)
        .map_err(|e| format!("{} não é um laboratório válido: {e}", caminho.display()))?;
    lab.validar_arquivo()
        .map_err(|e| format!("{}: {e}", caminho.display()))?;
    Ok(lab)
}

/// Teto do laboratório em JSON (o mesmo do `laboratorio.json` dentro do .zip).
const MAXIMO_JSON: u64 = 16 << 20;

fn eh_zip(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Caminho do arquivo do laboratório: `.zip` fica `.zip` (projeto empacotado); o resto vira `.json`.
fn caminho_lab(c: &str) -> PathBuf {
    let mut p = PathBuf::from(c);
    if !eh_zip(&p) && p.extension().and_then(|e| e.to_str()) != Some("json") {
        p.set_extension("json");
    }
    p
}

/// Conteúdo do arquivo do laboratório, no formato pedido pela extensão.
fn conteudo_lab(lab: &Laboratorio, destino: &std::path::Path) -> Result<Vec<u8>, String> {
    if eh_zip(destino) {
        importar::projeto::empacotar(lab)
    } else {
        serde_json::to_vec_pretty(lab).map_err(|e| e.to_string())
    }
}

/// Onde gravar a exportação: o caminho dado, ou `<dispositivo>.<extensão>` dentro da pasta dada.
fn destino_exportacao(c: &str, exp: &importar::exportar::Exportado) -> PathBuf {
    let p = PathBuf::from(c);
    if p.is_dir() {
        p.join(format!("{}.{}", exp.dispositivo, exp.extensao))
    } else {
        p
    }
}

impl App {
    pub fn novo(lab: Laboratorio, arquivo: Option<PathBuf>, porta: u16) -> Arc<App> {
        let (tx, _) = broadcast::channel(256);
        let sessoes = Arc::new(exec::Sessoes::default());
        // O firmware chega ao 127.0.0.1 do PC pelo IP do roteador (como no QEMU), mas não à
        // API deste app: ela grava e lê arquivos do PC (EMU-SA-01, docs/seguranca).
        sessoes.rede.bloquear_porta_do_pc(porta);
        // Sem gerador aleatório do sistema não há como proteger a API: melhor não abrir.
        let chave = sessao::gerar().expect("segredo da sessão");
        Arc::new(App {
            interno: Mutex::new(Interno {
                lab,
                historico: vec![],
                arquivo,
                aula: Default::default(),
            }),
            tx,
            sessoes,
            acks: std::sync::Mutex::new(HashMap::new()),
            clientes: AtomicUsize::new(0),
            seq: AtomicU64::new(1),
            porta,
            chave,
        })
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.porta)
    }

    /// Segredo desta sessão. Quem o tem comanda o app: não registre nem mostre a terceiros.
    pub fn chave(&self) -> &str {
        &self.chave
    }

    /// URL que abre a interface já com a chave (o servidor troca por cookie e tira da URL).
    pub fn url_com_chave(&self) -> String {
        url_com_chave(self.porta, &self.chave)
    }

    fn cookie(&self) -> String {
        nome_cookie(self.porta)
    }

    pub fn clientes(&self) -> usize {
        self.clientes.load(Ordering::SeqCst)
    }

    pub async fn estado(&self) -> Value {
        self.garantir_rede().await;
        let mut v = estado_publico(&self.interno.lock().await.lab);
        v["execucao"] = self.execucoes_json();
        v["rede"] = self.sessoes.rede.estado_json();
        v
    }

    fn ack(&self, seq: u64) {
        if let Some(tx) = self.acks.lock().unwrap().remove(&seq) {
            let _ = tx.send(());
        }
    }

    /// Executa um comando (JSON com `acao`). Devolve `{mensagem, dados}`.
    pub async fn executar(&self, ator: Ator, valor: Value) -> Result<Value, String> {
        self.garantir_rede().await;
        let acao_txt = valor.get("acao").and_then(Value::as_str).unwrap_or("");
        let eh_rede = rede_lab::ACOES.contains(&acao_txt);
        // Aula e gravação de sessão: tratadas aqui (crate `sessao`).
        if aula::ACOES.contains(&acao_txt) {
            let (mensagem, dados) = self.executar_aula(valor).await?;
            return Ok(json!({ "mensagem": mensagem, "dados": dados }));
        }
        self.anotar_comando(&valor, eh_rede).await;
        // Rede e modo Simulação: tratados aqui, sem passar pelo comando do laboratório.
        if eh_rede {
            let (mensagem, dados) = self.executar_rede(valor).await?;
            return Ok(json!({ "mensagem": mensagem, "dados": dados }));
        }
        let eh_wifi = acao_txt == "rede_wifi";
        let mut valor = valor;
        // `rede_wifi` com senha nula = rede aberta (no comando, ausente = manter a senha).
        if eh_wifi && valor.get("senha").is_some_and(Value::is_null) {
            valor["senha"] = json!("");
        }
        let mut cmd: Comando =
            serde_json::from_value(valor).map_err(|e| format!("comando inválido: {e}"))?;
        let acao = cmd.nome();
        // Sem firmware rodando, ajustar uma peça é editar a propriedade dela no laboratório.
        if let Comando::PecaAjustar {
            peca,
            propriedade,
            valor,
        } = &cmd
        {
            if !self.peca_em_execucao(peca).await {
                let mut props = serde_json::Map::new();
                props.insert(propriedade.clone(), valor.clone());
                cmd = Comando::PecaEditar {
                    id: peca.clone(),
                    x: None,
                    y: None,
                    rotacao: None,
                    encaixe: None,
                    propriedades: Some(props),
                };
            }
        }
        if cmd.eh_execucao() {
            let alvo = self.alvo_execucao(&cmd).await;
            let (mensagem, dados) = self.executar_execucao(cmd).await?;
            if let Some((alvo, pedido)) = alvo {
                // Ações que mudam a execução viram evento: a interface anima o cursor do agente
                // no botão (ou na peça) e registra na Atividade.
                let disp = dados
                    .get("dispositivo")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or(pedido)
                    .or_else(|| self.dispositivo_unico_em_execucao());
                let foco = match &disp {
                    Some(d) => json!({"vista":"bancada","dispositivo":d,"alvo":alvo}),
                    None => json!({"vista":"atual","dispositivo":null,"alvo":alvo}),
                };
                let estado = estado_publico(&self.interno.lock().await.lab);
                self.transmitir(ator, acao, &mensagem, foco, estado).await;
            }
            return Ok(json!({ "mensagem": mensagem, "dados": dados }));
        }
        let mut lab_novo: Option<Laboratorio> = None;
        let (mensagem, dados, foco, estado) = {
            let mut i = self.interno.lock().await;
            let (mensagem, dados, foco) = match cmd {
                Comando::Desfazer => {
                    let anterior = i.historico.pop().ok_or("não há nada para desfazer")?;
                    i.lab = anterior;
                    lab_novo = Some(i.lab.clone());
                    salvar_auto(&i).await;
                    (
                        "última ação desfeita".to_string(),
                        json!({}),
                        Some(json!({"vista":"atual","dispositivo":null,"alvo":{"tipo":"nenhum"}})),
                    )
                }
                Comando::LaboratorioSalvar { caminho } => {
                    let destino = match caminho {
                        Some(c) => caminho_lab(&c),
                        None => i
                            .arquivo
                            .clone()
                            .ok_or("informe o caminho (ainda não há arquivo aberto)")?,
                    };
                    let txt = conteudo_lab(&i.lab, &destino)?;
                    tokio::fs::write(&destino, txt).await.map_err(|e| {
                        format!("não consegui salvar em {}: {e}", destino.display())
                    })?;
                    let msg = format!("salvo em {}", destino.display());
                    i.arquivo = Some(destino.clone());
                    (msg, json!({ "arquivo": destino }), None)
                }
                Comando::LaboratorioAbrir { caminho } => {
                    let origem = caminho_lab(&caminho);
                    let novo = ler_arquivo(&origem).await?;
                    let antigo = std::mem::replace(&mut i.lab, novo);
                    empilhar(&mut i.historico, antigo);
                    i.arquivo = Some(origem.clone());
                    lab_novo = Some(i.lab.clone());
                    (
                        format!("aberto {}", origem.display()),
                        json!({ "arquivo": origem }),
                        Some(json!({"vista":"mapa","dispositivo":null,"alvo":{"tipo":"nenhum"}})),
                    )
                }
                Comando::LaboratorioImportar {
                    formato,
                    caminho,
                    conteudo,
                } => {
                    // Lê fora do executor assíncrono (pode ser zip ou pasta) e converte numa cópia:
                    // se der erro, o laboratório não muda. Adiciona um ESP32 novo; não substitui.
                    let fonte = tokio::task::spawn_blocking(move || {
                        importar::ler(
                            formato.as_deref().unwrap_or("auto"),
                            caminho.as_deref().map(std::path::Path::new),
                            conteudo.as_deref(),
                        )
                    })
                    .await
                    .map_err(|e| format!("falha ao ler a origem: {e}"))??;
                    let mut novo = i.lab.clone();
                    let rel = importar::importar(&mut novo, fonte)?;
                    let antigo = std::mem::replace(&mut i.lab, novo);
                    empilhar(&mut i.historico, antigo);
                    lab_novo = Some(i.lab.clone());
                    salvar_auto(&i).await;
                    let disp = rel.dispositivo.clone();
                    (
                        rel.mensagem(),
                        serde_json::to_value(&rel).map_err(|e| e.to_string())?,
                        Some(
                            json!({"vista":"bancada","dispositivo":disp,"alvo":{"tipo":"nenhum"}}),
                        ),
                    )
                }
                Comando::LaboratorioExportar {
                    formato,
                    dispositivo,
                    caminho,
                } if matches!(formato.trim().to_lowercase().as_str(), "projeto" | "zip") => {
                    // O laboratório inteiro empacotado (.zip com o código do editor). Volta em
                    // base64 para a interface baixar; com `caminho`, também é gravado.
                    let _ = dispositivo;
                    let bytes = importar::projeto::empacotar(&i.lab)?;
                    let mut dados = json!({
                        "formato": "projeto",
                        "extensao": "zip",
                        "bytes": bytes.len(),
                        "base64": execucao::base64::codificar(&bytes),
                    });
                    let mut msg =
                        format!("projeto empacotado ({} KiB)", bytes.len().div_ceil(1024));
                    if let Some(c) = caminho.as_deref().filter(|c| !c.trim().is_empty()) {
                        let mut destino = PathBuf::from(c);
                        if destino.is_dir() {
                            destino.push("laboratorio.zip");
                        } else if !eh_zip(&destino) {
                            destino.set_extension("zip");
                        }
                        tokio::fs::write(&destino, &bytes).await.map_err(|e| {
                            format!("não consegui gravar {}: {e}", destino.display())
                        })?;
                        msg += &format!(". Gravado em {}", destino.display());
                        dados["arquivo"] = json!(destino);
                    }
                    (msg, dados, None)
                }
                Comando::LaboratorioExportar {
                    formato,
                    dispositivo,
                    caminho,
                } => {
                    // Só lê: não muda o laboratório, não entra no histórico e não gera evento.
                    let exp =
                        importar::exportar::exportar(&i.lab, &formato, dispositivo.as_deref())?;
                    let mut dados = serde_json::to_value(&exp).map_err(|e| e.to_string())?;
                    let mut msg = exp.mensagem();
                    if let Some(c) = caminho.as_deref().filter(|c| !c.trim().is_empty()) {
                        let destino = destino_exportacao(c, &exp);
                        tokio::fs::write(&destino, &exp.conteudo)
                            .await
                            .map_err(|e| {
                                format!("não consegui gravar {}: {e}", destino.display())
                            })?;
                        msg += &format!(". Gravado em {}", destino.display());
                        dados["arquivo"] = json!(destino);
                    }
                    (msg, dados, None)
                }
                outro => {
                    let antes = i.lab.clone();
                    let r = aplicar(&mut i.lab, outro)?;
                    if r.mudou {
                        empilhar(&mut i.historico, antes);
                        lab_novo = Some(i.lab.clone());
                        salvar_auto(&i).await;
                    }
                    let mut dados = r.dados;
                    if acao == "laboratorio_estado" {
                        dados["execucao"] = self.execucoes_json();
                    }
                    (
                        r.mensagem,
                        dados,
                        r.foco.map(|f| serde_json::to_value(f).unwrap()),
                    )
                }
            };
            let estado = foco.as_ref().map(|_| estado_publico(&i.lab));
            (mensagem, dados, foco, estado)
        };

        if let Some(lab) = lab_novo {
            if matches!(acao, "laboratorio_abrir" | "laboratorio_novo") {
                // Laboratório trocado: publicações do anterior não passam ao novo (EMU-SA-05).
                self.sessoes.rede.esquecer_publicacoes();
            }
            self.atualizar_sessoes(&lab).await;
        }
        if let (Some(foco), Some(estado)) = (foco, estado) {
            self.transmitir(ator, acao, &mensagem, foco, estado).await;
        }
        Ok(json!({ "mensagem": mensagem, "dados": dados }))
    }

    /// Manda o evento a todas as interfaces. Se quem agiu foi o agente e há interface aberta,
    /// espera o `ack` do fim da animação (no máximo `ESPERA_ANIMACAO`).
    async fn transmitir(&self, ator: Ator, acao: &str, mensagem: &str, foco: Value, estado: Value) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst);
        let evento = json!({
            "tipo": "evento", "seq": seq, "ator": ator.nome(), "acao": acao,
            "mensagem": mensagem, "foco": foco, "estado": estado,
        })
        .to_string();
        let espera = if ator == Ator::Agente && self.clientes() > 0 {
            let (tx, rx) = oneshot::channel();
            self.acks.lock().unwrap().insert(seq, tx);
            Some(rx)
        } else {
            None
        };
        let _ = self.tx.send(evento);
        if let Some(rx) = espera {
            let _ = tokio::time::timeout(ESPERA_ANIMACAO, rx).await;
            self.acks.lock().unwrap().remove(&seq);
        }
    }
}

fn empilhar(h: &mut Vec<Laboratorio>, lab: Laboratorio) {
    h.push(lab);
    if h.len() > MAX_HISTORICO {
        h.remove(0);
    }
}

async fn salvar_auto(i: &Interno) {
    if let Some(arq) = &i.arquivo {
        if let Ok(txt) = conteudo_lab(&i.lab, arq) {
            if let Err(e) = tokio::fs::write(arq, txt).await {
                eprintln!(
                    "aviso: salvamento automático falhou em {}: {e}",
                    arq.display()
                );
            }
        }
    }
}

/// Aceita só requisições do próprio app: Host local e, se houver, Origin local (bloqueia sites
/// abertos no navegador e DNS rebinding).
fn origem_local(headers: &HeaderMap, porta: u16) -> bool {
    let locais = [format!("127.0.0.1:{porta}"), format!("localhost:{porta}")];
    let host_ok = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|h| locais.iter().any(|l| l == h));
    let origem_ok = match headers.get(header::ORIGIN).and_then(|h| h.to_str().ok()) {
        None => true,
        Some(o) => locais.iter().any(|l| o == format!("http://{l}")),
    };
    host_ok && origem_ok
}

fn proibido() -> Response {
    (StatusCode::FORBIDDEN, "origem não permitida").into_response()
}

/// URL da interface com a chave da sessão.
pub fn url_com_chave(porta: u16, chave: &str) -> String {
    format!("http://127.0.0.1:{porta}/?chave={chave}")
}

/// Nome do cookie da sessão. Leva a porta porque cookie não separa portas: dois emuladores
/// abertos no mesmo PC não se atropelam.
fn nome_cookie(porta: u16) -> String {
    format!("emu_sessao_{porta}")
}

/// A requisição traz o segredo da sessão: cookie da interface ou `Authorization: Bearer`.
fn autorizado(headers: &HeaderMap, app: &App) -> bool {
    let bearer = headers
        .get_all(header::AUTHORIZATION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.strip_prefix("Bearer "))
        .any(|c| sessao::iguais(c.trim(), &app.chave));
    if bearer {
        return true;
    }
    let nome = app.cookie();
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|par| par.trim().split_once('='))
        .any(|(n, valor)| n == nome && sessao::iguais(valor, &app.chave))
}

fn sem_chave() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::CACHE_CONTROL, "no-store")],
        "sem a chave da sessão (abra pelo `emulador-mcu abrir`)",
    )
        .into_response()
}

/// Página de quem chega sem chave nem cookie válido.
const PAGINA_SEM_CHAVE: &str = "<!DOCTYPE html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
<title>Emulador de microcontroladores</title></head><body style=\"font-family:sans-serif;\
max-width:40em;margin:4em auto;line-height:1.5\"><h1>Abra pelo emulador</h1><p>Esta página \
precisa da chave da sessão. Abra o emulador com <code>emulador-mcu abrir</code>: ele abre o \
navegador já com a chave. Com <code>--sem-navegador</code>, use o endereço que ele mostra no \
terminal.</p></body></html>";

/// Protege `/api/*` e `/ws`: Host/Origin locais e o segredo da sessão.
async fn exigir_chave(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    if !origem_local(req.headers(), app.porta) {
        return proibido();
    }
    if !autorizado(req.headers(), &app) {
        return sem_chave();
    }
    next.run(req).await
}

/// `/`: troca `?chave=` válida por cookie e tira a chave da URL; com cookie válido, a interface.
async fn raiz(
    State(app): State<Arc<App>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !origem_local(&headers, app.porta) {
        return proibido();
    }
    if let Some(c) = q.get("chave") {
        if !sessao::iguais(c, &app.chave) {
            return (StatusCode::UNAUTHORIZED, Html(PAGINA_SEM_CHAVE)).into_response();
        }
        let cookie = format!(
            "{}={}; HttpOnly; SameSite=Strict; Path=/",
            app.cookie(),
            app.chave
        );
        return (
            StatusCode::SEE_OTHER,
            [
                (header::SET_COOKIE, cookie),
                (header::LOCATION, "/".to_string()),
                (header::CACHE_CONTROL, "no-store".to_string()),
                (header::REFERRER_POLICY, "no-referrer".to_string()),
            ],
        )
            .into_response();
    }
    if autorizado(&headers, &app) {
        ([(header::CACHE_CONTROL, "no-store")], Html(INDEX)).into_response()
    } else {
        (StatusCode::UNAUTHORIZED, Html(PAGINA_SEM_CHAVE)).into_response()
    }
}

/// `GET /api/prova?desafio=<64 hex>`: o app prova que conhece a chave da sessão sem revelá-la
/// (EMU-SA-12). Não exige a chave: é o MCP Remoto conferindo quem ouve na porta antes de mandá-la.
async fn api_prova(
    State(app): State<Arc<App>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !origem_local(&headers, app.porta) {
        return proibido();
    }
    match q.get("desafio") {
        Some(d) if sessao::desafio_valido(d) => (
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "prova": sessao::prova(&app.chave, d) })),
        )
            .into_response(),
        _ => (StatusCode::BAD_REQUEST, "desafio inválido").into_response(),
    }
}

pub fn rotas(app: Arc<App>) -> Router {
    let protegidas = Router::new()
        .route("/api/estado", get(api_estado))
        .route(
            "/api/catalogo",
            get(|| async { Json(laboratorio::catalogo::catalogo_json()) }),
        )
        .route("/api/comando", post(api_comando))
        .route("/ws", get(api_ws))
        .route_layer(middleware::from_fn_with_state(app.clone(), exigir_chave));
    Router::new()
        .route("/", get(raiz))
        .route("/api/prova", get(api_prova))
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    APP_JS,
                )
            }),
        )
        .route(
            "/execucao.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    EXECUCAO_JS,
                )
            }),
        )
        .route(
            "/editor.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    EDITOR_JS,
                )
            }),
        )
        .route(
            "/simulacao.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    SIMULACAO_JS,
                )
            }),
        )
        .route(
            "/estilo.css",
            get(|| async { ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], ESTILO) }),
        )
        .merge(protegidas)
        .with_state(app)
}

/// Serve o app no listener dado (normalmente 127.0.0.1:4810). Antes, grava o segredo da sessão
/// no arquivo só do usuário (para o MCP Remoto); o arquivo é apagado quando este futuro termina
/// ou é descartado.
pub async fn servir(app: Arc<App>, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    let porta = listener.local_addr()?.port();
    let _arquivo = match sessao::pasta_do_usuario()
        .and_then(|p| sessao::ArquivoChave::gravar(&p, porta, &app.chave))
    {
        Ok(a) => Some(a),
        Err(e) => {
            eprintln!("aviso: o MCP Remoto não vai achar a chave da sessão: {e}");
            None
        }
    };
    servir_sem_arquivo(app, listener).await
}

/// Serve o app sem gravar o arquivo da chave (testes e quem passa a chave por outro meio).
pub async fn servir_sem_arquivo(
    app: Arc<App>,
    listener: tokio::net::TcpListener,
) -> std::io::Result<()> {
    axum::serve(listener, rotas(app)).await
}

async fn api_estado(State(app): State<Arc<App>>) -> Response {
    Json(app.estado().await).into_response()
}

/// Corpo: `{"ator": "agente"|"usuario", "comando": {"acao": ..., ...}}`.
async fn api_comando(State(app): State<Arc<App>>, Json(corpo): Json<Value>) -> Response {
    let ator = if corpo.get("ator").and_then(Value::as_str) == Some("usuario") {
        Ator::Usuario
    } else {
        Ator::Agente
    };
    let comando = corpo.get("comando").cloned().unwrap_or(Value::Null);
    match app.executar(ator, comando).await {
        Ok(r) => Json(json!({ "ok": true, "resultado": r })).into_response(),
        Err(e) => Json(json!({ "ok": false, "erro": e })).into_response(),
    }
}

async fn api_ws(State(app): State<Arc<App>>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |s| cliente(s, app))
}

async fn cliente(socket: WebSocket, app: Arc<App>) {
    app.clientes.fetch_add(1, Ordering::SeqCst);
    let (mut saida, mut entrada) = socket.split();
    let mut eventos = app.tx.subscribe();
    let (tx_privado, mut rx_privado) = mpsc::unbounded_channel::<String>();
    let inicial = json!({ "tipo": "estado", "estado": app.estado().await }).to_string();
    let _ = tx_privado.send(inicial);

    let app_envio = app.clone();
    let envio = tokio::spawn(async move {
        loop {
            let texto = tokio::select! {
                m = eventos.recv() => match m {
                    Ok(t) => t,
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        json!({ "tipo": "estado", "estado": app_envio.estado().await }).to_string()
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                Some(t) = rx_privado.recv() => t,
            };
            if saida.send(Message::Text(texto.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = entrada.next().await {
        let Message::Text(texto) = msg else { continue };
        let Ok(v) = serde_json::from_str::<Value>(texto.as_str()) else {
            continue;
        };
        match v.get("tipo").and_then(Value::as_str) {
            Some("ack") => {
                if let Some(seq) = v.get("seq").and_then(Value::as_u64) {
                    app.ack(seq);
                }
            }
            Some("comando") => {
                let comando = v.get("comando").cloned().unwrap_or(Value::Null);
                let (app2, tx) = (app.clone(), tx_privado.clone());
                tokio::spawn(async move {
                    if let Err(e) = app2.executar(Ator::Usuario, comando).await {
                        let _ = tx.send(json!({ "tipo": "erro", "mensagem": e }).to_string());
                    }
                });
            }
            _ => {}
        }
    }
    envio.abort();
    app.clientes.fetch_sub(1, Ordering::SeqCst);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_aceita_origem_local() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "127.0.0.1:4810".parse().unwrap());
        assert!(origem_local(&h, 4810));
        h.insert(header::ORIGIN, "http://127.0.0.1:4810".parse().unwrap());
        assert!(origem_local(&h, 4810));
        h.insert(
            header::ORIGIN,
            "https://site-malicioso.com".parse().unwrap(),
        );
        assert!(!origem_local(&h, 4810));
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "evil.com:4810".parse().unwrap());
        assert!(!origem_local(&h, 4810));
    }

    #[tokio::test]
    async fn a_rede_do_lab_bloqueia_a_porta_da_api() {
        let app = App::novo(Laboratorio::novo("t"), None, 4810);
        assert_eq!(app.sessoes.rede.portas_pc_bloqueadas(), vec![4810]);
    }

    #[tokio::test]
    async fn importar_wokwi_adiciona_esp32_e_desfaz() {
        let app = App::novo(Laboratorio::novo("t"), None, 4810);
        let diagrama = json!({
            "version": 1,
            "parts": [
                { "type": "wokwi-esp32-devkit-v1", "id": "esp" },
                { "type": "wokwi-led", "id": "led1", "attrs": { "color": "red" } }
            ],
            "connections": [ [ "esp:D2", "led1:A", "green", [] ] ]
        })
        .to_string();
        let r = app
            .executar(
                Ator::Agente,
                json!({"acao":"laboratorio_importar","formato":"wokwi","conteudo":diagrama}),
            )
            .await
            .unwrap();
        assert_eq!(r["dados"]["dispositivo"], "esp32-1");
        let est = app.estado().await;
        assert_eq!(est["pecas"].as_array().unwrap().len(), 1);
        assert_eq!(est["fios"][0]["de"], "placa:GPIO2");
        app.executar(Ator::Agente, json!({"acao":"desfazer"}))
            .await
            .unwrap();
        assert!(app.estado().await["dispositivos"]
            .as_array()
            .unwrap()
            .is_empty());
        // Erro não muda nada nem entra no histórico.
        assert!(app
            .executar(
                Ator::Agente,
                json!({"acao":"laboratorio_importar","conteudo":"{}"}),
            )
            .await
            .is_err());
    }

    #[tokio::test]
    async fn exportar_wokwi_e_kicad_sem_mudar_o_laboratorio() {
        let app = App::novo(Laboratorio::novo("t"), None, 4810);
        let diagrama = json!({
            "version": 1,
            "parts": [
                { "type": "wokwi-esp32-devkit-v1", "id": "esp" },
                { "type": "wokwi-led", "id": "led1", "attrs": { "color": "red" } }
            ],
            "connections": [ [ "esp:D2", "led1:A", "green", [] ] ]
        })
        .to_string();
        app.executar(
            Ator::Agente,
            json!({"acao":"laboratorio_importar","formato":"wokwi","conteudo":diagrama}),
        )
        .await
        .unwrap();
        let antes = app.estado().await;
        let r = app
            .executar(
                Ator::Agente,
                json!({"acao":"laboratorio_exportar","formato":"wokwi"}),
            )
            .await
            .unwrap();
        assert_eq!(r["dados"]["extensao"], "json");
        assert!(r["dados"]["conteudo"]
            .as_str()
            .unwrap()
            .contains("wokwi-led"));
        let r = app
            .executar(
                Ator::Agente,
                json!({"acao":"laboratorio_exportar","formato":"kicad","dispositivo":"esp32-1"}),
            )
            .await
            .unwrap();
        assert!(r["dados"]["conteudo"]
            .as_str()
            .unwrap()
            .starts_with("(export"));
        assert_eq!(app.estado().await, antes);
        // Formato ruim e lab sem ESP32 dão erro.
        assert!(app
            .executar(
                Ator::Agente,
                json!({"acao":"laboratorio_exportar","formato":"xyz"})
            )
            .await
            .is_err());
        // Desfazer continua desfazendo a importação (a exportação não entrou no histórico).
        app.executar(Ator::Agente, json!({"acao":"desfazer"}))
            .await
            .unwrap();
        assert!(app.estado().await["dispositivos"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn desfazer_volta_o_estado() {
        let app = App::novo(Laboratorio::novo("t"), None, 4810);
        app.executar(
            Ator::Agente,
            json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"}),
        )
        .await
        .unwrap();
        assert_eq!(
            app.estado().await["dispositivos"].as_array().unwrap().len(),
            1
        );
        app.executar(Ator::Agente, json!({"acao":"desfazer"}))
            .await
            .unwrap();
        assert_eq!(
            app.estado().await["dispositivos"].as_array().unwrap().len(),
            0
        );
        assert!(app
            .executar(Ator::Agente, json!({"acao":"desfazer"}))
            .await
            .is_err());
    }
    #[tokio::test]
    async fn execucao_manda_mensagens_pelo_websocket_e_aparece_no_estado() {
        let app = App::novo(Laboratorio::novo("t"), None, 4814);
        let mut ouvinte = app.tx.subscribe();
        app.executar(
            Ator::Usuario,
            json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
        )
        .await
        .unwrap();
        // `rjmp .` num laço sem fim, em Intel HEX
        let hex = ":02000000FFCF30\n:00000001FF\n";
        let b64 = execucao::base64::codificar(hex.as_bytes());
        let r = app
            .executar(
                Ator::Usuario,
                json!({"acao":"firmware_carregar","base64":b64}),
            )
            .await
            .unwrap();
        assert_eq!(r["dados"]["estado"], "pausado");
        app.executar(Ator::Usuario, json!({"acao":"executar","velocidade":0}))
            .await
            .unwrap();
        // chega ao menos uma mensagem `execucao` com o estado rodando
        let achou = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let t = ouvinte.recv().await.unwrap();
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["tipo"] == "execucao" && v["execucao"]["estado"] == "rodando" {
                    return v;
                }
            }
        })
        .await
        .expect("mensagem de execução no WebSocket");
        assert_eq!(achou["dispositivo"], "arduino-1");
        // o estado do laboratório já traz a execução
        let e = app.estado().await;
        assert_eq!(e["execucao"]["arduino-1"]["chip"], "atmega328p");
        app.executar(Ator::Usuario, json!({"acao":"pausar"}))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn acao_de_execucao_vira_evento_e_serial_desde_nao_rouba_o_cursor() {
        let app = App::novo(Laboratorio::novo("t"), None, 4815);
        app.executar(
            Ator::Usuario,
            json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
        )
        .await
        .unwrap();
        let mut ouvinte = app.tx.subscribe();
        let hex = ":02000000FFCF30\n:00000001FF\n";
        let b64 = execucao::base64::codificar(hex.as_bytes());
        app.executar(
            Ator::Agente,
            json!({"acao":"firmware_carregar","base64":b64,"nome":"laco.hex"}),
        )
        .await
        .unwrap();
        let ev = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let v: Value = serde_json::from_str(&ouvinte.recv().await.unwrap()).unwrap();
                if v["tipo"] == "evento" {
                    return v;
                }
            }
        })
        .await
        .expect("evento da ação de execução");
        assert_eq!(ev["acao"], "firmware_carregar");
        assert_eq!(ev["ator"], "agente");
        assert_eq!(ev["foco"]["vista"], "bancada");
        assert_eq!(ev["foco"]["dispositivo"], "arduino-1");
        assert_eq!(ev["foco"]["alvo"]["tipo"], "controle");
        assert_eq!(ev["foco"]["alvo"]["id"], "firmware_carregar");
        // leitura com `desde`: devolve `fim` e não gera evento
        let r = app
            .executar(Ator::Usuario, json!({"acao":"serial_ler","desde":0}))
            .await
            .unwrap();
        assert_eq!(r["dados"]["fim"], 0);
        assert_eq!(r["dados"]["texto"], "");
        // compilar sem pasta nem código é recusado antes de qualquer download
        let e = app
            .executar(
                Ator::Usuario,
                json!({"acao":"compilar","dispositivo":"arduino-1"}),
            )
            .await
            .unwrap_err();
        assert!(e.contains("codigo"), "{e}");
    }

    #[test]
    fn esboco_do_editor_vai_para_pasta_com_nome_valido() {
        let pasta = exec::gravar_esboco_teste("arduino-1", "void setup(){}\nvoid loop(){}\n");
        let p = std::path::Path::new(&pasta);
        assert!(p.ends_with("esboco_arduino_1"));
        assert!(p.join("esboco_arduino_1.ino").is_file());
        // EMU-SA-04: fica na pasta privada do usuário, não no temporário comum.
        assert!(p.starts_with(sessao::pasta_do_usuario().unwrap()));
        if std::env::var_os("EMULADOR_SESSAO_DIR").is_none() {
            assert!(!p.starts_with(std::env::temp_dir()), "{}", p.display());
        }
    }

    /// EMU-SA-04: a pasta base do esboço é criada privada (0700 no Linux) e link simbólico no
    /// lugar dela é recusado.
    #[test]
    fn esboco_vai_para_pasta_privada_e_recusa_link() {
        let raiz = std::env::temp_dir().join(format!(
            "emu-sa04-{}-{}",
            std::process::id(),
            &sessao::gerar().unwrap()[..8]
        ));
        let base = raiz.join("emulador-mcu");
        let pasta = exec::gravar_esboco_em_teste(&base, "esp32-1", "void setup(){}").unwrap();
        assert!(std::path::Path::new(&pasta)
            .join("esboco_esp32_1.ino")
            .is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = std::fs::metadata(&base).unwrap().permissions().mode() & 0o777;
            assert_eq!(modo, 0o700);
            // Outro usuário trocou a pasta por um link: recusa sem gravar.
            let link = raiz.join("link");
            std::os::unix::fs::symlink(&base, &link).unwrap();
            let e = exec::gravar_esboco_em_teste(&link, "esp32-1", "x").unwrap_err();
            assert!(e.contains("link simbólico"), "{e}");
        }
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Requisição HTTP crua (como o curl). Devolve cabeçalhos e corpo, até `Connection: close`
    /// ou o fim dos cabeçalhos (no caso do 101 do WebSocket).
    async fn http(porta: u16, req: String) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        let mut r = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf))
                .await
                .unwrap()
                .unwrap();
            if n == 0 {
                break;
            }
            r.extend_from_slice(&buf[..n]);
            // Fim dos cabeçalhos: 101 para aí; o resto para no Content-Length (a conexão do
            // pedido de upgrade recusado fica aberta).
            let txt = String::from_utf8_lossy(&r).into_owned();
            if let Some((cab, corpo)) = txt.split_once("\r\n\r\n") {
                if cab.starts_with("HTTP/1.1 101") {
                    break;
                }
                let tamanho = cab.lines().find_map(|l| {
                    let (n, v) = l.split_once(':')?;
                    n.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                });
                if tamanho.is_some_and(|t| corpo.len() >= t) {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&r).into_owned()
    }

    fn get(porta: u16, caminho: &str, extra: &str) -> String {
        format!(
            "GET {caminho} HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nConnection: close\r\n{extra}\r\n"
        )
    }

    fn upgrade_ws(porta: u16, extra: &str) -> String {
        format!(
            "GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nOrigin: http://127.0.0.1:{porta}\r\n\
             Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{extra}\r\n"
        )
    }

    fn status(resp: &str) -> &str {
        resp.split(' ').nth(1).unwrap_or("")
    }

    /// EMU-SA-02: `/api/*` e `/ws` exigem o segredo da sessão (cookie ou Bearer); `/` troca a
    /// chave da URL por cookie.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn api_exige_o_segredo_da_sessao() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let porta = listener.local_addr().unwrap().port();
        let app = App::novo(Laboratorio::novo("t"), None, porta);
        let chave = app.chave().to_string();
        tokio::spawn(servir_sem_arquivo(app, listener));
        let errada = sessao::gerar().unwrap();
        let cookie = |c: &str| format!("Cookie: outro=1; emu_sessao_{porta}={c}\r\n");
        let bearer = |c: &str| format!("Authorization: Bearer {c}\r\n");

        // Sem segredo: 401 em toda a API e no WebSocket.
        for caminho in ["/api/estado", "/api/catalogo"] {
            assert_eq!(status(&http(porta, get(porta, caminho, "")).await), "401");
        }
        let corpo = r#"{"ator":"agente","comando":{"acao":"laboratorio_estado"}}"#;
        let post = |extra: &str| {
            format!(
                "POST /api/comando HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n{extra}\r\n{corpo}",
                corpo.len()
            )
        };
        assert_eq!(status(&http(porta, post("")).await), "401");
        assert_eq!(status(&http(porta, upgrade_ws(porta, "")).await), "401");

        // Chave errada: 401 (cookie, Bearer e na URL).
        let r = http(porta, get(porta, "/api/estado", &cookie(&errada))).await;
        assert_eq!(status(&r), "401");
        let r = http(porta, get(porta, "/api/estado", &bearer(&errada))).await;
        assert_eq!(status(&r), "401");
        let r = http(porta, upgrade_ws(porta, &cookie(&errada))).await;
        assert_eq!(status(&r), "401");
        let r = http(porta, get(porta, &format!("/?chave={errada}"), "")).await;
        assert_eq!(status(&r), "401");
        assert!(!r.to_ascii_lowercase().contains("set-cookie"));

        // Com cookie: 200 e o WebSocket abre (101).
        let r = http(porta, get(porta, "/api/estado", &cookie(&chave))).await;
        assert_eq!(status(&r), "200", "{r}");
        assert!(r.contains("\"dispositivos\""));
        let r = http(porta, upgrade_ws(porta, &cookie(&chave))).await;
        assert_eq!(status(&r), "101", "{r}");
        // Com Bearer: 200 (é o caminho do MCP Remoto).
        let r = http(porta, get(porta, "/api/catalogo", &bearer(&chave))).await;
        assert_eq!(status(&r), "200", "{r}");
        let r = http(porta, post(&bearer(&chave))).await;
        assert_eq!(status(&r), "200", "{r}");
        assert!(r.contains("\"ok\":true"), "{r}");
        // A chave não dispensa Host/Origin locais.
        let r = http(
            porta,
            format!(
                "GET /api/estado HTTP/1.1\r\nHost: evil.com:{porta}\r\nConnection: close\r\n{}\r\n",
                bearer(&chave)
            ),
        )
        .await;
        assert_eq!(status(&r), "403");

        // `/` sem chave nem cookie: página que manda abrir pelo CLI.
        let r = http(porta, get(porta, "/", "")).await;
        assert_eq!(status(&r), "401");
        assert!(r.contains("emulador-mcu abrir"));
        // `/?chave=` válida: cookie HttpOnly + SameSite=Strict e volta para `/` sem a chave.
        let r = http(porta, get(porta, &format!("/?chave={chave}"), "")).await;
        assert_eq!(status(&r), "303", "{r}");
        let minusculo = r.to_ascii_lowercase();
        assert!(minusculo.contains("location: /\r\n"), "{r}");
        let linha = r
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("set-cookie:"))
            .expect("Set-Cookie");
        assert!(
            linha.contains(&format!("emu_sessao_{porta}={chave}")),
            "{linha}"
        );
        for atributo in ["HttpOnly", "SameSite=Strict", "Path=/"] {
            assert!(linha.contains(atributo), "{linha}");
        }
        // Com o cookie, `/` entrega a interface.
        let r = http(porta, get(porta, "/", &cookie(&chave))).await;
        assert_eq!(status(&r), "200");
        assert!(r.contains("app.js"));
    }

    /// `servir` grava a chave no arquivo do usuário e apaga ao terminar.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn servir_grava_a_chave_e_apaga_ao_sair() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let porta = listener.local_addr().unwrap().port();
        let app = App::novo(Laboratorio::novo("t"), None, porta);
        let chave = app.chave().to_string();
        let tarefa = tokio::spawn(servir(app, listener));
        let arq = sessao::arquivo_chave(&sessao::pasta_do_usuario().unwrap(), porta);
        let mut lida = None;
        for _ in 0..200 {
            if let Ok(c) = sessao::ler_chave(None, porta) {
                lida = Some(c);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(lida.as_deref(), Some(chave.as_str()));
        tarefa.abort();
        let _ = tarefa.await;
        assert!(!arq.exists(), "{}", arq.display());
    }

    /// GET de verdade (como o curl) numa porta do PC.
    fn http_get(porta: u16) -> String {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", porta)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(b"GET / HTTP/1.0\r\nHost: x\r\n\r\n").unwrap();
        let mut r = String::new();
        let _ = s.read_to_string(&mut r);
        r
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rede_publica_servidor_do_mapa_no_pc_e_a_simulacao_segura_o_http() {
        let app = App::novo(Laboratorio::novo("t"), None, 4816);
        for tipo in ["roteador-wifi", "servidor-http"] {
            app.executar(
                Ator::Agente,
                json!({"acao":"dispositivo_adicionar","tipo":tipo}),
            )
            .await
            .unwrap();
        }
        app.executar(
            Ator::Agente,
            json!({"acao":"rede_conectar","a":"servidor-1","b":"roteador-1","meio":"cabo"}),
        )
        .await
        .unwrap();
        let e = app
            .executar(Ator::Agente, json!({"acao":"rede_estado"}))
            .await
            .unwrap();
        assert_eq!(e["dados"]["redes"][0]["roteador"], "roteador-1");
        // Wi-Fi: senha curta é recusada; a certa vale.
        assert!(app
            .executar(
                Ator::Agente,
                json!({"acao":"rede_wifi","ssid":"x","senha":"123"})
            )
            .await
            .is_err());
        app.executar(
            Ator::Agente,
            json!({"acao":"rede_wifi","ssid":"esp32sim","senha":"esp32sim-pass"}),
        )
        .await
        .unwrap();
        // Publica a porta 80 do servidor virtual no 127.0.0.1 e faz o GET de fora.
        let r = app
            .executar(
                Ator::Agente,
                json!({"acao":"rede_publicar","dispositivo":"servidor-1"}),
            )
            .await
            .unwrap();
        let porta = r["dados"]["porta_pc"].as_u64().unwrap() as u16;
        assert_eq!(
            r["dados"]["url"],
            format!("http://127.0.0.1:{porta}/").as_str()
        );
        let corpo = tokio::task::spawn_blocking(move || http_get(porta))
            .await
            .unwrap();
        assert!(corpo.contains("Servidor HTTP virtual"), "{corpo}");
        let ev = app
            .executar(
                Ator::Agente,
                json!({"acao":"eventos","protocolos":["http"],"dispositivo":"servidor-1"}),
            )
            .await
            .unwrap();
        let lista = ev["dados"]["eventos"].as_array().unwrap().clone();
        assert!(lista.iter().any(|e| e["de"] == "servidor-1"
            && e["resumo"].as_str().unwrap().starts_with("HTTP/1.1 200")));
        let ultimo = ev["dados"]["ultimo_id"].as_u64().unwrap();

        // Simulação só de HTTP: o GET de fora fica parado até os passos.
        app.executar(
            Ator::Agente,
            json!({"acao":"simulacao","ligar":true,"protocolos":["http"]}),
        )
        .await
        .unwrap();
        let get = tokio::task::spawn_blocking(move || http_get(porta));
        let mut passos = 0;
        while !get.is_finished() && passos < 300 {
            let r = app
                .executar(
                    Ator::Agente,
                    json!({"acao":"simulacao","passos":1,"ate_ms":20}),
                )
                .await
                .unwrap();
            passos += r["dados"]["passos"].as_array().map_or(0, Vec::len);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let corpo = get.await.unwrap();
        assert!(corpo.contains("Servidor HTTP virtual"), "{corpo}");
        assert!(
            passos >= 2,
            "o pedido e a resposta andaram por passo ({passos})"
        );
        let r = app
            .executar(Ator::Agente, json!({"acao":"simulacao","ligar":false}))
            .await
            .unwrap();
        assert_eq!(r["dados"]["ativa"], false);
        // Passo sem o modo ligado é erro; os eventos novos continuam do cursor.
        assert!(app
            .executar(Ator::Agente, json!({"acao":"simulacao","passos":1}))
            .await
            .is_err());
        let novos = app
            .executar(Ator::Agente, json!({"acao":"eventos","desde":ultimo}))
            .await
            .unwrap();
        assert!(novos["dados"]["eventos"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["id"].as_u64().unwrap() > ultimo));
        // Fecha a porta.
        app.executar(
            Ator::Agente,
            json!({"acao":"rede_publicar","dispositivo":"servidor-1","remover":true}),
        )
        .await
        .unwrap();
        assert!(std::net::TcpStream::connect(("127.0.0.1", porta)).is_err());
    }
}
