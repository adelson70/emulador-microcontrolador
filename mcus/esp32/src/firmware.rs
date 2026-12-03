//! Formatos de firmware aceitos e a detecção pelo conteúdo.

use crate::Chip;

/// Início de uma imagem de app/bootloader do ESP (esptool `elf2image`).
const MAGICO_IMAGEM: u8 = 0xE9;
/// Primeira entrada da tabela de partições (bytes `AA 50`).
const MAGICO_PARTICOES: [u8; 2] = [0xAA, 0x50];
/// Onde ficam a tabela de partições e o app na flash.
pub const DESLOCAMENTO_PARTICOES: usize = 0x8000;
pub const DESLOCAMENTO_APP: usize = 0x10000;

/// O que um arquivo de firmware contém.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatoFirmware {
    /// Imagem inteira da flash (`esptool merge_bin`, "firmware.factory.bin"): bootloader,
    /// partições e app nos seus lugares. Dá boot pela ROM.
    ImagemFlash,
    /// Só o app (`firmware.bin`). Gravado em 0x10000; no ESP32-S3 dá boot direto no app.
    App,
}

/// Detecta o formato pelo conteúdo. ELF e arquivos desconhecidos são recusados com uma
/// mensagem que diz o que fazer.
pub fn detectar(chip: Chip, dados: &[u8]) -> Result<FormatoFirmware, String> {
    if dados.starts_with(b"\x7fELF") {
        return Err(
            "arquivo ELF ainda não é aceito: use o .bin (esptool elf2image) \
                    ou a imagem inteira da flash (esptool merge_bin)"
                .into(),
        );
    }
    let particoes = dados.get(DESLOCAMENTO_PARTICOES..DESLOCAMENTO_PARTICOES + 2);
    let app = dados.get(DESLOCAMENTO_APP).copied();
    let bootloader = dados.get(chip.deslocamento_bootloader()).copied();
    if particoes == Some(&MAGICO_PARTICOES[..])
        && app == Some(MAGICO_IMAGEM)
        && bootloader == Some(MAGICO_IMAGEM)
    {
        return Ok(FormatoFirmware::ImagemFlash);
    }
    if dados.first() == Some(&MAGICO_IMAGEM) {
        return Ok(FormatoFirmware::App);
    }
    Err(format!(
        "não reconheço o firmware ({} bytes): esperava um .bin do ESP (começa com 0xE9) \
         ou a imagem inteira da flash com bootloader em {:#x}, partições em {:#x} e app em {:#x}",
        dados.len(),
        chip.deslocamento_bootloader(),
        DESLOCAMENTO_PARTICOES,
        DESLOCAMENTO_APP
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn imagem_flash(chip: Chip) -> Vec<u8> {
        let mut f = vec![0xFF; DESLOCAMENTO_APP + 16];
        f[chip.deslocamento_bootloader()] = MAGICO_IMAGEM;
        f[DESLOCAMENTO_PARTICOES..DESLOCAMENTO_PARTICOES + 2].copy_from_slice(&MAGICO_PARTICOES);
        f[DESLOCAMENTO_APP] = MAGICO_IMAGEM;
        f
    }

    #[test]
    fn reconhece_imagem_inteira_da_flash() {
        for chip in [Chip::Esp32, Chip::Esp32S3] {
            assert_eq!(
                detectar(chip, &imagem_flash(chip)),
                Ok(FormatoFirmware::ImagemFlash)
            );
        }
    }

    #[test]
    fn reconhece_app_sozinho() {
        let mut app = vec![0u8; 64];
        app[0] = MAGICO_IMAGEM;
        assert_eq!(detectar(Chip::Esp32, &app), Ok(FormatoFirmware::App));
    }

    #[test]
    fn recusa_elf_e_lixo() {
        assert!(detectar(Chip::Esp32, b"\x7fELF\x01\x01")
            .unwrap_err()
            .contains("ELF"));
        assert!(detectar(Chip::Esp32, b"ola").is_err());
        assert!(detectar(Chip::Esp32, b"").is_err());
    }
}
