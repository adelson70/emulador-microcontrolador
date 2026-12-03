//! Imagem LittleFS a partir da pasta `data/` do sketch (D2 de docs/10).
//!
//! Usa o `mklittlefs` (earlephilhower, MIT), baixado sob demanda. Os parâmetros são os do núcleo
//! ESP32 para Arduino: página de 256 bytes e bloco de 4096.

use crate::ferramentas;
use std::path::Path;
use std::process::Command;

/// Página e bloco do LittleFS no ESP32 Arduino.
pub const PAGINA: u32 = 256;
pub const BLOCO: u32 = 4096;
/// Tamanho da partição `spiffs` do esquema de partição padrão do ESP32 (4 MB): 0x160000.
pub const TAMANHO_PADRAO: u32 = 0x16_0000;

/// Gera `saida` com o conteúdo de `data`. `tamanho` em bytes, múltiplo de 4096 (é o tamanho da
/// partição onde a imagem será gravada).
pub fn gerar(
    data: &Path,
    saida: &Path,
    tamanho: u32,
    permitir_download: bool,
    avisar: &dyn Fn(&str),
) -> Result<(), String> {
    if tamanho == 0 || !tamanho.is_multiple_of(BLOCO) {
        return Err(format!(
            "o tamanho da imagem LittleFS precisa ser múltiplo de {BLOCO} bytes (recebi {tamanho})"
        ));
    }
    let mk = ferramentas::mklittlefs(permitir_download, avisar)?;
    let _ = std::fs::remove_file(saida);
    let o = Command::new(&mk)
        .args(["-c"])
        .arg(data)
        .args(["-p", &PAGINA.to_string(), "-b", &BLOCO.to_string(), "-s"])
        .arg(tamanho.to_string())
        .arg(saida)
        .output()
        .map_err(|e| format!("não consegui executar {}: {e}", mk.display()))?;
    if !o.status.success() {
        return Err(format!(
            "o mklittlefs falhou ({}) ao gravar {}: {}{}",
            o.status,
            saida.display(),
            String::from_utf8_lossy(&o.stdout).trim(),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(())
}

/// Lista o conteúdo de uma imagem (`mklittlefs -l`), para conferir.
pub fn listar(imagem: &Path, tamanho: u32, avisar: &dyn Fn(&str)) -> Result<String, String> {
    let mk = ferramentas::mklittlefs(true, avisar)?;
    let o = Command::new(&mk)
        .args([
            "-l",
            "-p",
            &PAGINA.to_string(),
            "-b",
            &BLOCO.to_string(),
            "-s",
        ])
        .arg(tamanho.to_string())
        .arg(imagem)
        .output()
        .map_err(|e| format!("não consegui executar {}: {e}", mk.display()))?;
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}
