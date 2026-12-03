//! Ler o firmware de um arquivo, de uma pasta de build ou de base64, e criar o chip certo.

use crate::{avr::Avr, esp32::Esp32Ligado, mcu::McuLigado, rp2040::Pico};
use laboratorio::catalogo::TipoPlaca;
use mcu_esp32::Placa;
use nucleo::{Firmware, FormatoFirmware};
use std::path::{Path, PathBuf};

/// Maior firmware aceito (a flash do ESP32 maior tem 16 MB).
const MAXIMO: u64 = 64 << 20;

#[derive(Clone, Debug)]
pub enum Conteudo {
    Arquivo(Vec<u8>),
    Partes {
        bootloader: Vec<u8>,
        particoes: Vec<u8>,
        app: Vec<u8>,
    },
}

/// Um firmware lido, pronto para entregar ao chip.
#[derive(Clone, Debug)]
pub struct FirmwareLido {
    /// Nome para mostrar (arquivo ou "firmware").
    pub nome: String,
    pub bytes: usize,
    pub conteudo: Conteudo,
}

impl FirmwareLido {
    pub fn como_firmware(&self) -> Firmware<'_> {
        match &self.conteudo {
            Conteudo::Arquivo(d) => Firmware::Arquivo(d),
            Conteudo::Partes {
                bootloader,
                particoes,
                app,
            } => Firmware::Partes {
                bootloader,
                particoes,
                app,
            },
        }
    }
}

fn ler_arquivo(p: &Path) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(p).map_err(|e| format!("não consegui ler {}: {e}", p.display()))?;
    if meta.len() > MAXIMO {
        return Err(format!(
            "{} tem {} bytes; o limite é {MAXIMO}",
            p.display(),
            meta.len()
        ));
    }
    std::fs::read(p).map_err(|e| format!("não consegui ler {}: {e}", p.display()))
}

fn nome_de(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "firmware".into())
}

fn arquivos(pasta: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn termina(p: &Path, sufixos: &[&str]) -> bool {
    let n = nome_de(p).to_lowercase();
    sufixos.iter().any(|s| n.ends_with(s))
}

/// Escolhe o firmware de uma pasta de build, conforme a família do chip.
fn de_pasta(familia: &str, pasta: &Path) -> Result<FirmwareLido, String> {
    let todos = arquivos(pasta);
    let um = |p: &PathBuf| -> Result<FirmwareLido, String> {
        let d = ler_arquivo(p)?;
        Ok(FirmwareLido {
            nome: nome_de(p),
            bytes: d.len(),
            conteudo: Conteudo::Arquivo(d),
        })
    };
    match familia {
        "esp32" => {
            if let Some(p) = todos.iter().find(|p| termina(p, &[".merged.bin"])) {
                return um(p);
            }
            let boot = todos
                .iter()
                .find(|p| termina(p, &["bootloader.bin"]))
                .cloned();
            let part = todos
                .iter()
                .find(|p| termina(p, &["particoes.bin", "partitions.bin"]))
                .cloned();
            let app = todos
                .iter()
                .find(|p| {
                    termina(p, &["app.bin", "firmware.bin", ".ino.bin"])
                        && !termina(p, &["bootloader.bin", "partitions.bin", "particoes.bin"])
                })
                .cloned();
            if let (Some(b), Some(pt), Some(a)) = (boot, part, app) {
                let app = ler_arquivo(&a)?;
                let (bl, pa) = (ler_arquivo(&b)?, ler_arquivo(&pt)?);
                return Ok(FirmwareLido {
                    nome: nome_de(&a),
                    bytes: app.len() + bl.len() + pa.len(),
                    conteudo: Conteudo::Partes {
                        bootloader: bl,
                        particoes: pa,
                        app,
                    },
                });
            }
            if let Some(p) = todos.iter().find(|p| termina(p, &[".elf"])) {
                return um(p);
            }
        }
        "avr" => {
            let hex = todos
                .iter()
                .find(|p| termina(p, &[".hex"]) && !termina(p, &["with_bootloader.hex"]))
                .or_else(|| todos.iter().find(|p| termina(p, &[".bin"])));
            if let Some(p) = hex {
                return um(p);
            }
        }
        _ => {
            if let Some(p) = todos
                .iter()
                .find(|p| termina(p, &[".uf2"]))
                .or_else(|| todos.iter().find(|p| termina(p, &[".bin"])))
            {
                return um(p);
            }
        }
    }
    Err(format!(
        "não achei um firmware de {familia} em {} (esperado: {})",
        pasta.display(),
        match familia {
            "esp32" => ".merged.bin, ou bootloader.bin + partitions.bin + app.bin, ou .elf",
            "avr" => ".hex ou .bin",
            _ => ".uf2 ou .bin",
        }
    ))
}

/// Lê o firmware pedido: `caminho` (arquivo ou pasta de build) ou `base64`; no ESP32, com
/// `bootloader` e `particoes` o `caminho` é só o app.
pub fn ler_firmware(
    familia: &str,
    caminho: Option<&str>,
    base64: Option<&str>,
    bootloader: Option<&str>,
    particoes: Option<&str>,
    nome: Option<&str>,
) -> Result<FirmwareLido, String> {
    if let Some(b) = base64 {
        let d = crate::base64::decodificar(b)?;
        if d.is_empty() || d.len() as u64 > MAXIMO {
            return Err("firmware em base64 vazio ou grande demais".into());
        }
        return Ok(FirmwareLido {
            nome: nome.unwrap_or("firmware").to_string(),
            bytes: d.len(),
            conteudo: Conteudo::Arquivo(d),
        });
    }
    let c = caminho.ok_or("informe 'caminho' (arquivo ou pasta do build) ou 'base64'")?;
    let p = Path::new(c);
    if p.is_dir() {
        return de_pasta(familia, p);
    }
    let app = ler_arquivo(p)?;
    match (bootloader, particoes) {
        (Some(b), Some(pt)) => {
            let (bl, pa) = (ler_arquivo(Path::new(b))?, ler_arquivo(Path::new(pt))?);
            Ok(FirmwareLido {
                nome: nome.map(str::to_string).unwrap_or_else(|| nome_de(p)),
                bytes: app.len() + bl.len() + pa.len(),
                conteudo: Conteudo::Partes {
                    bootloader: bl,
                    particoes: pa,
                    app,
                },
            })
        }
        (None, None) => Ok(FirmwareLido {
            nome: nome.map(str::to_string).unwrap_or_else(|| nome_de(p)),
            bytes: app.len(),
            conteudo: Conteudo::Arquivo(app),
        }),
        _ => Err("bootloader e particoes vêm juntos".into()),
    }
}

/// Cria o chip da placa do laboratório (sem firmware).
pub fn criar_mcu(placa: &TipoPlaca) -> Result<Box<dyn McuLigado>, String> {
    criar_mcu_com_mac(placa, None)
}

/// Como `criar_mcu`, com o MAC do dispositivo no Mapa (só o ESP32 usa: vai para os eFuses e é o
/// MAC que o firmware põe nos quadros de rede).
pub fn criar_mcu_com_mac(
    placa: &TipoPlaca,
    mac: Option<[u8; 6]>,
) -> Result<Box<dyn McuLigado>, String> {
    criar_chip(placa.chip, None, mac)
}

/// Cria o chip pelo nome (`esp32`, `esp32s3`, `esp32c3`, `esp32c6`, `atmega328p`, `atmega2560`,
/// `rp2040`). `placa_esp32` escolhe a
/// placa do ESP32 (`devkit-v1`…).
pub fn criar_por_chip(chip: &str, placa_esp32: Option<&str>) -> Result<Box<dyn McuLigado>, String> {
    criar_chip(chip, placa_esp32, None)
}

fn criar_chip(
    chip: &str,
    placa_esp32: Option<&str>,
    mac: Option<[u8; 6]>,
) -> Result<Box<dyn McuLigado>, String> {
    match chip.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
        "esp32" | "esp32s3" | "s3" | "esp32c3" | "c3" | "esp32c6" | "c6" => {
            let c: mcu_esp32::Chip = chip.parse()?;
            let placa = match placa_esp32 {
                Some(id) => Placa::buscar(id)
                    .ok_or_else(|| format!("placa desconhecida: {id} (use {})", Placa::ids()))?,
                None => Placa::padrao(c),
            };
            Ok(Box::new(Esp32Ligado::com_mac(placa, mac, true)?))
        }
        "atmega328p" | "avr" | "arduinouno" => Ok(Box::new(Avr::novo())),
        "atmega2560" | "arduinomega" => Ok(Box::new(Avr::mega())),
        "rp2040" | "pico" => Ok(Box::new(Pico::novo())),
        outro => Err(format!(
            "chip desconhecido: {outro} (use esp32, esp32s3, esp32c3, esp32c6, atmega328p, atmega2560 ou rp2040)"
        )),
    }
}

/// Entrega o firmware ao chip.
pub fn carregar(mcu: &mut dyn McuLigado, fw: &FirmwareLido) -> Result<FormatoFirmware, String> {
    mcu.carregar(fw.como_firmware()).map_err(|e| e.to_string())
}
