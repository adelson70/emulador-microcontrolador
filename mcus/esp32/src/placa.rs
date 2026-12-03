//! Placas de desenvolvimento: o que muda entre uma placa e outra com o mesmo chip.
//!
//! Hoje a diferença é o tamanho da flash e da PSRAM (e qual chip está soldado). Pinos
//! dedicados (LED da placa, botão BOOT) entram junto da bancada, na fase 2.
//!
//! Para acrescentar uma placa, ponha uma linha em [`PLACAS`] e um teste de tamanho em
//! `testes` (veja o README desta pasta).

use crate::Chip;
use nucleo::PlacaInfo;

/// Uma placa conhecida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placa {
    /// Identificador da linha de comando (`--placa devkit-v1`).
    pub id: &'static str,
    pub nome: &'static str,
    pub chip: Chip,
    pub flash_bytes: usize,
    /// 0 = sem PSRAM.
    pub psram_bytes: usize,
}

const MB: usize = 1 << 20;

/// Todas as placas, em ordem de apresentação.
pub const PLACAS: &[Placa] = &[
    Placa {
        id: "devkit-v1",
        nome: "ESP32 DevKit V1 (ESP32-WROOM-32, 4 MB de flash, sem PSRAM)",
        chip: Chip::Esp32,
        flash_bytes: 4 * MB,
        psram_bytes: 0,
    },
    Placa {
        id: "esp32-wrover",
        nome: "ESP32-WROVER (4 MB de flash, 4 MB de PSRAM)",
        chip: Chip::Esp32,
        flash_bytes: 4 * MB,
        psram_bytes: 4 * MB,
    },
    Placa {
        id: "s3-devkitc-1",
        nome: "ESP32-S3-DevKitC-1 N8R2 (8 MB de flash, 2 MB de PSRAM)",
        chip: Chip::Esp32S3,
        flash_bytes: 8 * MB,
        psram_bytes: 2 * MB,
    },
    Placa {
        id: "s3-devkitc-1-n16r8",
        nome: "ESP32-S3-DevKitC-1 N16R8 (16 MB de flash, 8 MB de PSRAM)",
        chip: Chip::Esp32S3,
        flash_bytes: 16 * MB,
        psram_bytes: 8 * MB,
    },
];

impl Placa {
    /// Procura pelo identificador (sem diferenciar maiúsculas; `_` vale como `-`).
    pub fn buscar(id: &str) -> Option<&'static Placa> {
        let id = id.trim().to_ascii_lowercase().replace('_', "-");
        PLACAS.iter().find(|p| p.id == id)
    }

    /// A placa que o `rodar` usa quando só o chip é dado: a do ESP32 é o DevKit V1.
    pub fn padrao(chip: Chip) -> &'static Placa {
        match chip {
            Chip::Esp32 => &PLACAS[0],
            Chip::Esp32S3 => &PLACAS[2],
        }
    }

    /// Lista dos identificadores, para mensagens de erro.
    pub fn ids() -> String {
        PLACAS.iter().map(|p| p.id).collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn info(&self) -> PlacaInfo {
        PlacaInfo {
            id: self.id,
            nome: self.nome,
            flash_bytes: self.flash_bytes,
            psram_bytes: self.psram_bytes,
        }
    }
}
