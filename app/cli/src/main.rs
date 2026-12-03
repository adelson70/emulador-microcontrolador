//! `emulador-mcu`: um executável só.
//!
//! - `emulador-mcu abrir [arquivo.json]` — abre o laboratório na interface (navegador local).
//! - `emulador-mcu mcp` — servidor MCP por stdio para agentes de IA. Se o app já estiver aberto,
//!   comanda esse app (o usuário vê o agente ao vivo); senão, abre um e mostra a interface.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use servidor::App;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PORTA_PADRAO: u16 = 4810;

#[derive(Parser)]
#[command(
    name = "emulador-mcu",
    version,
    about = "Emulador de microcontroladores: laboratório com protoboard, rede e MCP para agentes de IA"
)]
struct Cli {
    #[command(subcommand)]
    comando: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Abre o laboratório na interface.
    Abrir {
        /// Arquivo .json do laboratório (criado ao salvar se não existir).
        arquivo: Option<PathBuf>,
        #[arg(long, default_value_t = PORTA_PADRAO)]
        porta: u16,
        /// Não abre o navegador automaticamente.
        #[arg(long)]
        sem_navegador: bool,
    },
    /// Servidor MCP (stdio) para agentes de IA.
    Mcp {
        #[arg(long, default_value_t = PORTA_PADRAO)]
        porta: u16,
        /// Não abre o navegador quando o app ainda não está aberto.
        #[arg(long)]
        sem_navegador: bool,
        /// Laboratório a abrir quando o app ainda não está aberto.
        #[arg(long)]
        arquivo: Option<PathBuf>,
    },
}

fn abrir_navegador(url: &str) {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    // stdio nulo: no modo MCP o stdout é do protocolo.
    if let Err(e) = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        eprintln!("abra {url} no navegador ({e})");
    }
}

async fn carregar(arquivo: &Option<PathBuf>) -> Result<laboratorio::Laboratorio> {
    match arquivo {
        Some(a) if a.exists() => servidor::ler_arquivo(a).await.map_err(anyhow::Error::msg),
        _ => Ok(laboratorio::Laboratorio::novo("Laboratório")),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.comando {
        Cmd::Abrir {
            arquivo,
            porta,
            sem_navegador,
        } => {
            let url = format!("http://127.0.0.1:{porta}/");
            let listener = match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
                Ok(l) => l,
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    eprintln!("já existe um emulador aberto em {url}");
                    if !sem_navegador {
                        abrir_navegador(&url);
                    }
                    return Ok(());
                }
                Err(e) => return Err(e).context("não consegui abrir a porta"),
            };
            let lab = carregar(&arquivo).await?;
            let app = App::novo(lab, arquivo, porta);
            eprintln!("emulador-mcu aberto em {url} (Ctrl+C para fechar)");
            if !sem_navegador {
                abrir_navegador(&url);
            }
            servidor::servir(app, listener).await?;
        }
        Cmd::Mcp {
            porta,
            sem_navegador,
            arquivo,
        } => {
            let executor = match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
                Ok(listener) => {
                    let lab = carregar(&arquivo).await?;
                    let app = App::novo(lab, arquivo, porta);
                    let url = app.url();
                    eprintln!("emulador-mcu: app aberto em {url} para acompanhar o agente");
                    tokio::spawn(servidor::servir(app.clone(), listener));
                    if !sem_navegador {
                        abrir_navegador(&url);
                    }
                    mcp::Executor::Local(app)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    eprintln!("emulador-mcu: usando o app já aberto em http://127.0.0.1:{porta}/");
                    mcp::Executor::Remoto { porta }
                }
                Err(e) => return Err(e).context("não consegui abrir a porta"),
            };
            mcp::rodar(executor).await?;
        }
    }
    Ok(())
}
