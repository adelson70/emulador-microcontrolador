//! Bootrom do RP2040 (revisão B2): achar no disco ou baixar com SHA-256 (D10, como as ROMs do
//! ESP32).
//!
//! A bootrom é da Raspberry Pi (BSD-3-Clause, https://github.com/raspberrypi/pico-bootrom-rp2040).
//! Não entra no repositório nem no executável: o emulador baixa o `b2.elf` da release oficial,
//! confere o SHA-256 do arquivo e o da imagem de 16 KiB tirada dele. Código nosso.
//!
//! Ordem de busca de `localizar`:
//! 1. `$EMULADOR_ROM_DIR/rp2040-bootrom-b2.elf`;
//! 2. a pasta de dados do app (`pasta_padrao`), onde `baixar` grava.

use crate::{elf, sha256_hex};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Release usada.
pub const VERSAO: &str = "b2";
/// Endereço do ELF da release.
pub const URL: &str =
    "https://github.com/raspberrypi/pico-bootrom-rp2040/releases/download/b2/b2.elf";
/// SHA-256 do `b2.elf`.
pub const SHA256_ELF: &str = "3a3c4c617d83bc9b910a6fa7bfdffa11ce26ff89370271d861507be821cc49aa";
/// SHA-256 da imagem de 16 KiB (o segmento em 0x0000_0000).
pub const SHA256_IMAGEM: &str = "9c19b46f068c21f90d200c514faad4a0d5cecfc978f155b8c9d25cb6bc2efd81";
/// Nome do arquivo na pasta de dados.
pub const ARQUIVO: &str = "rp2040-bootrom-b2.elf";

/// Pasta de dados (docs/11): Windows `%LOCALAPPDATA%\emulador-mcu\roms\rp2040`; Linux
/// `$XDG_DATA_HOME/emulador-mcu/roms/rp2040` ou `~/.local/share/emulador-mcu/roms/rp2040`.
pub fn pasta_padrao() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
    }?;
    Some(base.join("emulador-mcu").join("roms").join("rp2040"))
}

/// Procura o `b2.elf` nos lugares de sempre.
pub fn localizar() -> Option<PathBuf> {
    std::env::var_os("EMULADOR_ROM_DIR")
        .map(PathBuf::from)
        .into_iter()
        .chain(pasta_padrao())
        .map(|p| p.join(ARQUIVO))
        .find(|p| p.is_file())
}

/// Tira a imagem de 16 KiB do ELF e confere os dois SHA-256.
pub fn imagem_do_elf(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let h = sha256_hex(bytes);
    if h != SHA256_ELF {
        return Err(format!("bootrom: SHA-256 {h} não é o do b2.elf oficial"));
    }
    let seg = elf::segmentos(bytes)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.endereco == 0)
        .ok_or("bootrom: o ELF não tem segmento em 0x0")?;
    if seg.dados.len() != crate::barramento::BOOTROM_TAMANHO {
        return Err(format!("bootrom: segmento com {} bytes", seg.dados.len()));
    }
    let h = sha256_hex(&seg.dados);
    if h != SHA256_IMAGEM {
        return Err(format!(
            "bootrom: imagem com SHA-256 {h}, esperado {SHA256_IMAGEM}"
        ));
    }
    Ok(seg.dados)
}

/// Lê o arquivo e devolve a imagem conferida.
pub fn ler_verificada(caminho: &Path) -> Result<Vec<u8>, String> {
    let dados = std::fs::read(caminho)
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    imagem_do_elf(&dados)
}

/// Baixa o `b2.elf` (≈ 226 KiB) para `pasta` com o `curl` do sistema, confere e grava como
/// [`ARQUIVO`]. Devolve o caminho.
pub fn baixar(pasta: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(pasta)
        .map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    let parcial = pasta.join(format!("{ARQUIVO}.parcial"));
    let curl = programa("curl");
    let saida = Command::new(curl)
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(&parcial)
        .arg(URL)
        .output()
        .map_err(|e| format!("não consegui executar o curl: {e}"))?;
    if !saida.status.success() {
        let _ = std::fs::remove_file(&parcial);
        return Err(format!(
            "o curl falhou ({}): {}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    if let Err(e) = ler_verificada(&parcial) {
        let _ = std::fs::remove_file(&parcial);
        return Err(e);
    }
    let destino = pasta.join(ARQUIVO);
    std::fs::rename(&parcial, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

/// Acha a bootrom ou baixa (se `permitir_download`). Devolve a imagem de 16 KiB.
pub fn obter(permitir_download: bool) -> Result<Vec<u8>, String> {
    if let Some(p) = localizar() {
        return ler_verificada(&p);
    }
    if !permitir_download {
        return Err("bootrom do RP2040 não encontrada (download desligado)".into());
    }
    let pasta = pasta_padrao().ok_or("não sei onde fica a pasta de dados do app")?;
    ler_verificada(&baixar(&pasta)?)
}

/// No Windows, o `curl` do System32.
fn programa(nome: &str) -> PathBuf {
    if cfg!(windows) {
        if let Some(raiz) = std::env::var_os("SystemRoot") {
            let p = PathBuf::from(raiz)
                .join("System32")
                .join(format!("{nome}.exe"));
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from(nome)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn elf_adulterado_e_recusado() {
        let erro = imagem_do_elf(b"\x7fELF nao sou a bootrom").unwrap_err();
        assert!(erro.contains("SHA-256"), "{erro}");
    }
}
