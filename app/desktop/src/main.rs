//! `emulador-mcu-desktop`: o laboratório numa janela própria (Tauri 2, D3).
//!
//! O executável sobe o mesmo servidor da CLI (crate `servidor`) em `127.0.0.1` e abre uma janela
//! com a WebView do sistema já na URL com a chave da sessão (EMU-SA-02). A chave não passa pela
//! linha de comando de nenhum processo nem por navegador externo. O menu Arquivo (novo, abrir,
//! salvar) usa os mesmos comandos que a interface e o MCP.
//!
//! Uso: `emulador-mcu-desktop [arquivo.json] [--porta N]`.

// Sem janela de console no Windows em release (em debug ela ajuda a ver os avisos).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod menu;

use servidor::App;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// A mesma da CLI: o `emulador-mcu mcp` acha este app sem configurar nada.
const PORTA_PADRAO: u16 = 4810;

/// Rótulo da janela principal.
pub(crate) const JANELA: &str = "principal";

/// Título da janela e dos diálogos.
pub(crate) const TITULO: &str = "Emulador de microcontroladores";

/// O que a janela e o menu precisam do servidor.
pub(crate) struct Estado {
    pub app: Arc<App>,
    /// Arquivo passado na linha de comando (vai no título da janela).
    arquivo_inicial: Option<PathBuf>,
    /// Arquivo com a chave da sessão (para o MCP Remoto); apagado ao sair.
    chave_em_arquivo: Mutex<Option<servidor::sessao::ArquivoChave>>,
}

struct Opcoes {
    arquivo: Option<PathBuf>,
    /// `None`: a padrão, ou qualquer porta livre se ela estiver ocupada.
    porta: Option<u16>,
}

fn ler_opcoes() -> Result<Opcoes, String> {
    let mut opcoes = Opcoes {
        arquivo: None,
        porta: None,
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--porta") => {
                let v = args.next().ok_or("--porta precisa de um número")?;
                let p = v
                    .to_str()
                    .and_then(|s| s.parse::<u16>().ok())
                    .ok_or("--porta precisa de um número de 1 a 65535")?;
                opcoes.porta = Some(p);
            }
            Some("--help" | "-h") => {
                return Err("uso: emulador-mcu-desktop [arquivo.json] [--porta N]".into())
            }
            Some(s) if s.starts_with("--") => return Err(format!("opção desconhecida: {s}")),
            _ if opcoes.arquivo.is_none() => opcoes.arquivo = Some(PathBuf::from(a)),
            _ => return Err("só um arquivo de laboratório por vez".into()),
        }
    }
    Ok(opcoes)
}

/// Abre a porta, carrega o laboratório e põe o servidor para rodar no runtime do Tauri.
fn subir_servidor(o: Opcoes) -> Result<Estado, String> {
    tauri::async_runtime::block_on(async move {
        use std::io::ErrorKind;
        let porta = o.porta.unwrap_or(PORTA_PADRAO);
        let listener = match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
            Ok(l) => l,
            // Outro emulador já usa a porta padrão: este fica com uma livre.
            Err(e) if e.kind() == ErrorKind::AddrInUse && o.porta.is_none() => {
                tokio::net::TcpListener::bind(("127.0.0.1", 0))
                    .await
                    .map_err(|e| format!("não consegui abrir uma porta local: {e}"))?
            }
            Err(e) => return Err(format!("não consegui abrir a porta {porta}: {e}")),
        };
        let porta = listener
            .local_addr()
            .map_err(|e| format!("porta local: {e}"))?
            .port();
        let lab = match &o.arquivo {
            Some(a) if a.exists() => servidor::ler_arquivo(a).await?,
            _ => laboratorio::Laboratorio::novo("Laboratório"),
        };
        let arquivo_inicial = o.arquivo.clone();
        let app = App::novo(lab, o.arquivo, porta);
        // O arquivo da chave é guardado aqui, não dentro de `servir`, para ser apagado no
        // `RunEvent::Exit` (o Tauri encerra o processo sem descartar as tarefas).
        let chave_em_arquivo = match servidor::sessao::pasta_do_usuario()
            .and_then(|p| servidor::sessao::ArquivoChave::gravar(&p, porta, app.chave()))
        {
            Ok(a) => Some(a),
            Err(e) => {
                eprintln!("aviso: o MCP Remoto não vai achar a chave da sessão: {e}");
                None
            }
        };
        let servidor_app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = servidor::servir_sem_arquivo(servidor_app, listener).await {
                eprintln!("servidor local parou: {e}");
            }
        });
        eprintln!("emulador-mcu-desktop: servidor em {}", app.url());
        Ok(Estado {
            app,
            arquivo_inicial,
            chave_em_arquivo: Mutex::new(chave_em_arquivo),
        })
    })
}

/// Abre a janela já autenticada. Ela só navega dentro do servidor local.
fn abrir_janela(handle: &tauri::AppHandle, estado: &Estado) -> tauri::Result<()> {
    let app = &estado.app;
    let url: tauri::Url = app.url_com_chave().parse().expect("URL local bem formada");
    let porta = app.porta();
    WebviewWindowBuilder::new(handle, JANELA, WebviewUrl::External(url))
        .title(TITULO)
        .inner_size(1280.0, 800.0)
        .min_inner_size(900.0, 600.0)
        .on_navigation(move |u| {
            u.scheme() == "http" && u.host_str() == Some("127.0.0.1") && u.port() == Some(porta)
        })
        .build()?;
    if let Some(a) = estado.arquivo_inicial.as_deref() {
        menu::mostrar_arquivo(handle, a);
    }
    Ok(())
}

fn main() {
    let opcoes = match ler_opcoes() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let estado = subir_servidor(opcoes);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(menu::construir)
        .on_menu_event(|handle, evento| menu::tratar(handle, evento.id().as_ref()))
        .setup(move |tauri_app| {
            match estado {
                Ok(estado) => {
                    abrir_janela(tauri_app.handle(), &estado)?;
                    tauri_app.manage(estado);
                }
                // Sem servidor não há o que mostrar: avisa e sai.
                Err(e) => {
                    let handle = tauri_app.handle().clone();
                    tauri_app
                        .dialog()
                        .message(e)
                        .title(TITULO)
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao iniciar a janela");

    app.run(|handle, evento| {
        if let RunEvent::Exit = evento {
            if let Some(estado) = handle.try_state::<Estado>() {
                // Descartar apaga o arquivo da chave, se ainda for desta sessão.
                drop(estado.chave_em_arquivo.lock().unwrap().take());
            }
        }
    });
}
