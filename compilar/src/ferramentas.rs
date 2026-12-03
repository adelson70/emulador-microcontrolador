//! Ferramentas baixadas sob demanda: `arduino-cli` e `mklittlefs`.
//!
//! Versão e SHA-256 fixados no código. Os hashes do arduino-cli vêm do arquivo
//! `1.6.0-checksums.txt` publicado na própria release; os do mklittlefs foram calculados sobre o
//! download da release 4.1.0 (a release não publica hashes). Nada disto entra no executável.
//!
//! `EMULADOR_ARDUINO_CLI` aponta para um `arduino-cli` já instalado e dispensa o download.

use crate::{baixar, dados};
use std::path::PathBuf;

/// Versão do arduino-cli.
pub const ARDUINO_CLI_VERSAO: &str = "1.6.0";
/// Versão do mklittlefs.
pub const MKLITTLEFS_VERSAO: &str = "4.1.0";

/// Um pacote para baixar: endereço, hash e onde fica o executável depois de extraído.
pub struct Pacote {
    pub url: String,
    pub sha256: &'static str,
    /// Nome do arquivo baixado.
    pub arquivo: String,
    /// Caminho do executável dentro da pasta extraída.
    pub executavel: &'static str,
}

/// Pacote do arduino-cli para esta plataforma.
pub fn pacote_arduino_cli() -> Result<Pacote, String> {
    let (sufixo, sha256): (&str, &'static str) =
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => (
                "Linux_64bit.tar.gz",
                "321ee249f44c78053234fec0f36101092bc6021bf24939e15e0cc2449c5ed250",
            ),
            ("linux", "aarch64") => (
                "Linux_ARM64.tar.gz",
                "2ed4e1436bb3be1265966af8eba95dd25e28f3a9f92d0a58d371ed14dbaf550f",
            ),
            // Não existe build ARM64 para Windows: o Windows 11 ARM roda o x86_64 emulado.
            ("windows", "x86_64" | "aarch64") => (
                "Windows_64bit.zip",
                "2769b9b282ce597db9679d8ec14d726d57004ca4205ef4d7a795bf36b6cdc9d8",
            ),
            ("macos", "x86_64") => (
                "macOS_64bit.tar.gz",
                "af6a30cf5f57cc076b45fe55c6fd389440156f70706e7f8d3302a11a9fe32913",
            ),
            ("macos", "aarch64") => (
                "macOS_ARM64.tar.gz",
                "dc70f037fcbc8e7add892282bed5bab5eac317ff00bf0dd2f21e4a8e1d338a1c",
            ),
            (os, arq) => return Err(format!("sem arduino-cli para {os}/{arq}")),
        };
    let arquivo = format!("arduino-cli_{ARDUINO_CLI_VERSAO}_{sufixo}");
    Ok(Pacote {
        url: format!(
            "https://github.com/arduino/arduino-cli/releases/download/v{ARDUINO_CLI_VERSAO}/{arquivo}"
        ),
        sha256,
        arquivo,
        executavel: if cfg!(windows) {
            "arduino-cli.exe"
        } else {
            "arduino-cli"
        },
    })
}

/// Pacote do mklittlefs para esta plataforma.
pub fn pacote_mklittlefs() -> Result<Pacote, String> {
    let (alvo, ext, sha256): (&str, &str, &'static str) =
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => (
                "x86_64-linux-gnu",
                "tar.gz",
                "e3a691654ca8c27409199d3bcdc5af4c85ecf91da2f96b09f17a0e03c0149f1e",
            ),
            ("linux", "aarch64") => (
                "aarch64-linux-gnu",
                "tar.gz",
                "ddb50aa3ad04240d45170ede19eb6af9d6c81e6cb1e8e1ab0d6ac40e96e41805",
            ),
            ("windows", "x86_64" | "aarch64") => (
                "x86_64-w64-mingw32",
                "zip",
                "b57f64df7303651df2127b3032c33431dbf6a8c2e8949945ad588a2b6c6ee394",
            ),
            ("macos", "x86_64") => (
                "x86_64-apple-darwin",
                "tar.gz",
                "57bc5365229dc75f9bed5bc25419d8247fb95874699a7f7970e67f6ad45a9aa5",
            ),
            ("macos", "aarch64") => (
                "aarch64-apple-darwin",
                "tar.gz",
                "e94345d6c20b018aaf315cbef4cd140e2df68e88aee11f82f448407ba74f59a8",
            ),
            (os, arq) => return Err(format!("sem mklittlefs para {os}/{arq}")),
        };
    let arquivo = format!("{alvo}-mklittlefs-42acb97.{ext}");
    Ok(Pacote {
        url: format!(
            "https://github.com/earlephilhower/mklittlefs/releases/download/{MKLITTLEFS_VERSAO}/{arquivo}"
        ),
        sha256,
        arquivo,
        executavel: if cfg!(windows) {
            "mklittlefs/mklittlefs.exe"
        } else {
            "mklittlefs/mklittlefs"
        },
    })
}

/// Garante o pacote na pasta de ferramentas e devolve o caminho do executável.
fn garantir(
    nome: &str,
    versao: &str,
    pacote: &Pacote,
    permitir_download: bool,
    avisar: &dyn Fn(&str),
) -> Result<PathBuf, String> {
    let pasta = dados::pasta_ferramentas()?.join(format!("{nome}-{versao}"));
    let caminho = pasta.join(pacote.executavel);
    if caminho.is_file() {
        return Ok(caminho);
    }
    if !permitir_download {
        return Err(format!(
            "{nome} {versao} não está instalado e o download foi desligado (--sem-baixar)"
        ));
    }
    avisar(&format!(
        "baixando {nome} {versao} para {} (SHA-256 conferido)",
        pasta.display()
    ));
    let arquivo = dados::pasta_ferramentas()?.join(&pacote.arquivo);
    baixar::baixar_verificado(&pacote.url, pacote.sha256, &arquivo)?;
    let r = baixar::extrair(&arquivo, &pasta);
    let _ = std::fs::remove_file(&arquivo);
    r?;
    if !caminho.is_file() {
        return Err(format!(
            "o pacote do {nome} não trouxe {}",
            pacote.executavel
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o755));
    }
    Ok(caminho)
}

/// Caminho do `arduino-cli`: `$EMULADOR_ARDUINO_CLI` se existir; senão o da pasta de dados,
/// baixando na primeira vez.
pub fn arduino_cli(permitir_download: bool, avisar: &dyn Fn(&str)) -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("EMULADOR_ARDUINO_CLI").filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(format!(
                "EMULADOR_ARDUINO_CLI aponta para {}, que não existe",
                p.display()
            ))
        };
    }
    garantir(
        "arduino-cli",
        ARDUINO_CLI_VERSAO,
        &pacote_arduino_cli()?,
        permitir_download,
        avisar,
    )
}

/// Caminho do `mklittlefs`, baixando na primeira vez.
pub fn mklittlefs(permitir_download: bool, avisar: &dyn Fn(&str)) -> Result<PathBuf, String> {
    garantir(
        "mklittlefs",
        MKLITTLEFS_VERSAO,
        &pacote_mklittlefs()?,
        permitir_download,
        avisar,
    )
}
