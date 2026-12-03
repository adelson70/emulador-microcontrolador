//! Onde o compilador guarda o que baixa (docs/11).
//!
//! Ordem de escolha da pasta de dados:
//! 1. `$EMULADOR_DADOS_DIR` (testes, instalações personalizadas);
//! 2. pasta `dados/` ao lado do executável (modo portátil);
//! 3. Windows `%LOCALAPPDATA%\emulador-mcu`; Linux/macOS `$XDG_DATA_HOME/emulador-mcu` ou
//!    `~/.local/share/emulador-mcu`.

use std::path::PathBuf;

/// Pasta de dados do app, sem criá-la.
pub fn pasta_dados() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("EMULADOR_DADOS_DIR").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    if let Some(portatil) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("dados")))
        .filter(|p| p.is_dir())
    {
        return Ok(portatil);
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| casa().map(|h| h.join(".local").join("share")))
    };
    base.map(|b| b.join("emulador-mcu"))
        .ok_or_else(|| "não sei onde fica a pasta de dados do app".to_string())
}

fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Pasta das ferramentas baixadas (arduino-cli, mklittlefs), uma subpasta por versão.
pub fn pasta_ferramentas() -> Result<PathBuf, String> {
    Ok(pasta_dados()?.join("ferramentas"))
}

/// Pasta isolada de um núcleo + versão (dados do arduino-cli, downloads, bibliotecas, cache).
/// Cada projeto escolhe a versão do núcleo (E1), então cada versão tem a sua pasta.
pub fn pasta_nucleo(slug: &str) -> Result<PathBuf, String> {
    Ok(pasta_dados()?.join("arduino").join(slug))
}
