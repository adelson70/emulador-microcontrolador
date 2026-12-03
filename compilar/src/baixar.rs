//! Download com SHA-256 conferido e extração, usando o `curl` e o `tar` do sistema.
//!
//! Mesma estratégia das ROMs do ESP32 (`mcus/esp32/src/rom.rs`): nada de biblioteca de rede no
//! executável. No Windows usa o `curl.exe` e o `tar.exe` (bsdtar, lê `.zip`) do `System32`, porque
//! o `tar` do Git confunde `C:` com host remoto.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(dados: &[u8]) -> String {
    Sha256::digest(dados)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// SHA-256 de um arquivo, lido em blocos (os pacotes têm dezenas de MB).
pub fn sha256_arquivo(caminho: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(caminho)
        .map_err(|e| format!("não consegui abrir {}: {e}", caminho.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Baixa `url` para `destino`, confere o SHA-256 e só então deixa o arquivo no lugar. Se o hash
/// não bater, o arquivo parcial é apagado e a função falha.
pub fn baixar_verificado(url: &str, sha256: &str, destino: &Path) -> Result<(), String> {
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai)
            .map_err(|e| format!("não consegui criar {}: {e}", pai.display()))?;
    }
    let parcial = destino.with_extension("parcial");
    let resultado = (|| {
        executar(
            Command::new(programa("curl")).args([
                "-fsSL",
                "--proto",
                "=https",
                "--retry",
                "3",
                "-o",
                &parcial.to_string_lossy(),
                url,
            ]),
            "curl",
        )?;
        conferir_e_gravar(&parcial, sha256, destino, url)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&parcial);
    }
    resultado
}

/// Confere o SHA-256 do arquivo parcial e, se bater, move para `destino`.
fn conferir_e_gravar(
    parcial: &Path,
    sha256: &str,
    destino: &Path,
    origem: &str,
) -> Result<(), String> {
    let hash = sha256_arquivo(parcial)?;
    if hash != sha256 {
        return Err(format!(
            "o arquivo baixado de {origem} tem SHA-256 {hash}, esperado {sha256}"
        ));
    }
    std::fs::rename(parcial, destino)
        .map_err(|e| format!("não consegui gravar {}: {e}", destino.display()))
}

/// Extrai `.zip` ou `.tar.gz` em `pasta`. Escreve numa pasta temporária ao lado e renomeia no
/// fim, então uma extração interrompida não deixa uma ferramenta pela metade.
pub fn extrair(arquivo: &Path, pasta: &Path) -> Result<(), String> {
    let temporaria = pasta.with_extension("extraindo");
    let _ = std::fs::remove_dir_all(&temporaria);
    std::fs::create_dir_all(&temporaria)
        .map_err(|e| format!("não consegui criar {}: {e}", temporaria.display()))?;
    let r = executar(
        Command::new(programa("tar"))
            .arg("-xf")
            .arg(arquivo)
            .arg("-C")
            .arg(&temporaria),
        "tar",
    )
    .and_then(|()| {
        let _ = std::fs::remove_dir_all(pasta);
        std::fs::rename(&temporaria, pasta)
            .map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))
    });
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&temporaria);
    }
    r
}

/// No Windows, o `tar` e o `curl` do System32.
pub(crate) fn programa(nome: &str) -> PathBuf {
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

pub(crate) fn executar(cmd: &mut Command, nome: &str) -> Result<(), String> {
    let saida = cmd
        .output()
        .map_err(|e| format!("não consegui executar o {nome}: {e}"))?;
    if saida.status.success() {
        Ok(())
    } else {
        Err(format!(
            "o {nome} falhou ({}): {}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sha256_confere_vetor_conhecido() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_de_arquivo_igual_ao_de_memoria() {
        let p = std::env::temp_dir().join(format!("compilar-sha-{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let h = sha256_arquivo(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(h, sha256_hex(b"abc"));
    }

    #[test]
    fn hash_errado_e_recusado_e_hash_certo_grava() {
        let d = std::env::temp_dir().join(format!("compilar-dl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let parcial = d.join("x.parcial");
        let destino = d.join("x.bin");
        std::fs::write(&parcial, b"abc").unwrap();
        let erro = conferir_e_gravar(&parcial, &"0".repeat(64), &destino, "teste").unwrap_err();
        assert!(erro.contains("SHA-256"), "{erro}");
        assert!(!destino.exists());
        conferir_e_gravar(&parcial, &sha256_hex(b"abc"), &destino, "teste").unwrap();
        assert!(destino.is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn download_que_falha_nao_deixa_arquivo() {
        let d = std::env::temp_dir().join(format!("compilar-dl2-{}", std::process::id()));
        let destino = d.join("x.bin");
        let erro =
            baixar_verificado("https://127.0.0.1:1/x.bin", &"0".repeat(64), &destino).unwrap_err();
        assert!(!erro.is_empty());
        assert!(!destino.exists());
        assert!(!destino.with_extension("parcial").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
