//! Menu Arquivo da janela. Cada item vira o mesmo comando que a interface e o MCP mandam
//! (`laboratorio_novo`, `laboratorio_abrir`, `laboratorio_salvar`), com o usuário como ator: a
//! interface mostra a mudança ao vivo e registra na Atividade.

use crate::{Estado, JANELA, TITULO};
use serde_json::{json, Value};
use servidor::Ator;
use std::path::{Path, PathBuf};
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath, MessageDialogKind};

const NOVO: &str = "arquivo_novo";
const ABRIR: &str = "arquivo_abrir";
const SALVAR: &str = "arquivo_salvar";
const SALVAR_COMO: &str = "arquivo_salvar_como";
const SAIR: &str = "arquivo_sair";

/// Erro que o servidor dá ao salvar sem arquivo aberto (`servidor::App::executar`).
const SEM_ARQUIVO: &str = "informe o caminho";

/// Monta o menu. Salvar fica sem atalho: Ctrl+S já é "guardar o código" no editor da bancada.
pub fn construir(handle: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, texto: &str, atalho: Option<&str>| {
        let mut b = MenuItemBuilder::with_id(id, texto);
        if let Some(a) = atalho {
            b = b.accelerator(a);
        }
        b.build(handle)
    };
    let arquivo = SubmenuBuilder::new(handle, "Arquivo")
        .item(&item(NOVO, "Novo…", Some("CmdOrCtrl+N"))?)
        .item(&item(ABRIR, "Abrir…", Some("CmdOrCtrl+O"))?)
        .separator()
        .item(&item(SALVAR, "Salvar", None)?)
        .item(&item(SALVAR_COMO, "Salvar como…", None)?)
        .separator()
        .item(&item(SAIR, "Sair", None)?)
        .build()?;
    MenuBuilder::new(handle).item(&arquivo).build()
}

pub fn tratar(handle: &AppHandle, id: &str) {
    match id {
        NOVO => escolher_destino(handle, "Onde guardar o novo laboratório", |h, p| {
            novo(h, p)
        }),
        ABRIR => dialogo(handle, "Abrir laboratório").pick_file(cb(handle, |h, p| {
            comando(h, json!({"acao": "laboratorio_abrir", "caminho": p}));
        })),
        SALVAR => {
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                match executar(&h, json!({"acao": "laboratorio_salvar"})).await {
                    Ok(r) => titulo_do_resultado(&h, &r),
                    // Ainda sem arquivo: vira "Salvar como".
                    Err(e) if e.contains(SEM_ARQUIVO) => salvar_como(&h),
                    Err(e) => erro(&h, e),
                }
            });
        }
        SALVAR_COMO => salvar_como(handle),
        SAIR => handle.exit(0),
        _ => {}
    }
}

fn salvar_como(handle: &AppHandle) {
    escolher_destino(handle, "Salvar laboratório como", |h, p| {
        comando(h, json!({"acao": "laboratorio_salvar", "caminho": p}));
    });
}

/// Novo laboratório já com arquivo: grava o atual no destino escolhido (o arquivo aberto antes
/// fica intacto) e troca por um vazio. Sem isso, o salvamento automático do servidor gravaria o
/// laboratório vazio por cima do arquivo aberto.
fn novo(handle: &AppHandle, destino: &Path) {
    let h = handle.clone();
    let caminho = destino.to_path_buf();
    let nome = destino
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Laboratório".into());
    tauri::async_runtime::spawn(async move {
        let passos = [
            json!({"acao": "laboratorio_salvar", "caminho": caminho}),
            json!({"acao": "laboratorio_novo", "nome": nome}),
        ];
        for passo in passos {
            if let Err(e) = executar(&h, passo).await {
                return erro(&h, e);
            }
        }
        mostrar_arquivo(&h, &caminho);
    });
}

fn dialogo(handle: &AppHandle, titulo: &str) -> FileDialogBuilder<Wry> {
    let mut d = handle
        .dialog()
        .file()
        .set_title(titulo)
        .add_filter("Laboratório", &["json", "zip"])
        .add_filter("Projeto empacotado (código junto)", &["zip"]);
    if let Some(janela) = handle.get_webview_window(JANELA) {
        d = d.set_parent(&janela);
    }
    d
}

fn escolher_destino(
    handle: &AppHandle,
    titulo: &str,
    f: impl FnOnce(&AppHandle, &Path) + Send + 'static,
) {
    dialogo(handle, titulo)
        .set_file_name("laboratorio.json")
        .save_file(cb(handle, f));
}

/// Callback dos diálogos: ignora o cancelar e caminhos que não são do disco.
fn cb(
    handle: &AppHandle,
    f: impl FnOnce(&AppHandle, &Path) + Send + 'static,
) -> impl FnOnce(Option<FilePath>) + Send + 'static {
    let h = handle.clone();
    move |escolha| {
        if let Some(p) = escolha.and_then(|p| p.into_path().ok()) {
            f(&h, &p);
        }
    }
}

/// Manda um comando ao servidor em segundo plano; erro vira diálogo, sucesso muda o título.
fn comando(handle: &AppHandle, valor: Value) {
    let h = handle.clone();
    tauri::async_runtime::spawn(async move {
        match executar(&h, valor).await {
            Ok(r) => titulo_do_resultado(&h, &r),
            Err(e) => erro(&h, e),
        }
    });
}

async fn executar(handle: &AppHandle, valor: Value) -> Result<Value, String> {
    let app = handle.state::<Estado>().app.clone();
    app.executar(Ator::Usuario, valor).await
}

/// O servidor devolve o arquivo usado em `dados.arquivo` (já com `.json`).
fn titulo_do_resultado(handle: &AppHandle, r: &Value) {
    if let Some(a) = r["dados"]["arquivo"].as_str() {
        mostrar_arquivo(handle, &PathBuf::from(a));
    }
}

pub fn mostrar_arquivo(handle: &AppHandle, arquivo: &Path) {
    if let Some(janela) = handle.get_webview_window(JANELA) {
        let nome = arquivo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let _ = janela.set_title(&format!("{nome} — {TITULO}"));
    }
}

fn erro(handle: &AppHandle, e: String) {
    handle
        .dialog()
        .message(e)
        .title(TITULO)
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}
