//! ROMs de máscara (D10): achar no disco ou baixar com SHA-256.
//!
//! As ROMs são da Espressif (pacote `esp-rom-elfs`, Apache-2.0). Não entram no repositório nem no
//! executável. A versão e os hashes são os mesmos que o esp32sim fixa em
//! `tools/fetch-rom-elfs.sh` (release 20260528).
//!
//! Ordem de busca de `localizar`:
//! 1. `$EMULADOR_ROM_DIR/<arquivo>`;
//! 2. `$ESP32SIM_ROM_DIR/<arquivo>` (a mesma variável do esp32sim);
//! 3. a pasta de dados do app (`pasta_padrao`), onde `baixar` grava;
//! 4. a cópia do ESP-IDF, `~/.espressif/tools/esp-rom-elfs/*/<arquivo>` (a mais nova).

use crate::Chip;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Release do `espressif/esp-rom-elfs` usada.
pub const VERSAO: &str = "20260528";
/// Endereço do pacote da release.
pub const URL: &str =
    "https://github.com/espressif/esp-rom-elfs/releases/download/20260528/esp-rom-elfs-20260528.tar.gz";
/// SHA-256 do pacote `.tar.gz`.
pub const SHA256_PACOTE: &str = "caa463d3cbef2430a5a35847c1d9f2f152403b17a802050927ff60c8da54fe46";

/// SHA-256 esperado da ROM de cada chip.
pub fn sha256_esperado(chip: Chip) -> &'static str {
    match chip {
        Chip::Esp32 => "920b70635440517866aab2230964a570d2cf2b676658d93c52fbac108c1cca31",
        Chip::Esp32S3 => "c0ce0f338d1de1bdc6efbef1591779a2a42c1ab7d759d3c6ae8ae63a7dd34cfd",
        Chip::Esp32C3 => "19ac22e08707df926fb0cf4c54795d4067b983fae8635f396ded173a6d78fc3c",
        Chip::Esp32C6 => "788e1d38724aeb8fd974fa10c4a7b089c02627d35342ce84b9e0b12b239f3551",
    }
}

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(dados: &[u8]) -> String {
    Sha256::digest(dados)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Pasta de dados onde `baixar` grava as ROMs (docs/11):
/// Windows `%LOCALAPPDATA%\emulador-mcu\roms\esp-rom-elfs-<versão>`;
/// Linux `$XDG_DATA_HOME/emulador-mcu/roms/...` ou `~/.local/share/emulador-mcu/roms/...`.
pub fn pasta_padrao() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| casa().map(|h| h.join(".local").join("share")))
    }?;
    Some(
        base.join("emulador-mcu")
            .join("roms")
            .join(format!("esp-rom-elfs-{VERSAO}")),
    )
}

fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Procura a ROM do chip nos lugares de sempre (ver o topo do módulo).
pub fn localizar(chip: Chip) -> Option<PathBuf> {
    let arquivo = chip.arquivo_rom();
    let pastas = ["EMULADOR_ROM_DIR", "ESP32SIM_ROM_DIR"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .chain(pasta_padrao());
    for pasta in pastas {
        let p = pasta.join(arquivo);
        if p.is_file() {
            return Some(p);
        }
    }
    let idf = casa()?
        .join(".espressif")
        .join("tools")
        .join("esp-rom-elfs");
    let mut versoes: Vec<PathBuf> = std::fs::read_dir(idf)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    versoes.sort();
    versoes
        .into_iter()
        .rev()
        .map(|d| d.join(arquivo))
        .find(|p| p.is_file())
}

/// Lê a ROM e confere o SHA-256. Uma ROM de outra versão é recusada: o esp32sim foi testado com
/// esta.
pub fn ler_verificada(chip: Chip, caminho: &Path) -> Result<Vec<u8>, String> {
    let dados = std::fs::read(caminho)
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    let hash = sha256_hex(&dados);
    if hash != sha256_esperado(chip) {
        return Err(format!(
            "{}: SHA-256 {hash} não é o da ROM {} da esp-rom-elfs {VERSAO}",
            caminho.display(),
            chip.arquivo_rom()
        ));
    }
    Ok(dados)
}

/// Baixa o pacote `esp-rom-elfs` (≈ 5 MB), confere o SHA-256 do pacote e de cada ROM e grava as
/// ROMs do ESP32, do S3, do C3 e do C6 em `pasta`. Usa o `curl` e o `tar` do sistema (vêm no Windows 10+
/// e em toda distribuição Linux), sem biblioteca de rede no executável.
pub fn baixar(pasta: &Path) -> Result<(), String> {
    std::fs::create_dir_all(pasta)
        .map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    let pacote = "esp-rom-elfs.tar.gz.parcial";
    let caminho_pacote = pasta.join(pacote);
    let resultado = (|| {
        rodar(
            Command::new(programa("curl"))
                .current_dir(pasta)
                .args(["-fsSL", "--retry", "3", "-o", pacote, URL]),
            "curl",
        )?;
        let dados = std::fs::read(&caminho_pacote).map_err(|e| e.to_string())?;
        let hash = sha256_hex(&dados);
        if hash != SHA256_PACOTE {
            return Err(format!(
                "o pacote baixado tem SHA-256 {hash}, esperado {SHA256_PACOTE}"
            ));
        }
        let chips = crate::CHIPS;
        let mut tar = Command::new(programa("tar"));
        tar.current_dir(pasta).args(["-xzf", pacote]);
        tar.args(chips.iter().map(|c| c.arquivo_rom()));
        rodar(&mut tar, "tar")?;
        for chip in chips {
            if let Err(e) = ler_verificada(chip, &pasta.join(chip.arquivo_rom())) {
                let _ = std::fs::remove_file(pasta.join(chip.arquivo_rom()));
                return Err(e);
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&caminho_pacote);
    resultado
}

/// No Windows, o `tar` e o `curl` do System32 (o `tar` do Git confunde `C:` com host remoto).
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

fn rodar(cmd: &mut Command, nome: &str) -> Result<(), String> {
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
    fn rom_de_outra_versao_e_recusada() {
        let p = std::env::temp_dir().join(format!("rom-falsa-{}.elf", std::process::id()));
        std::fs::write(&p, b"nao sou uma rom").unwrap();
        let erro = ler_verificada(Chip::Esp32, &p).unwrap_err();
        let _ = std::fs::remove_file(&p);
        assert!(erro.contains("SHA-256"), "{erro}");
    }
}
