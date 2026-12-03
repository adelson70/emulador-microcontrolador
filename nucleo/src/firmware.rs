//! Firmware que um microcontrolador aceita.

/// O que entregar ao chip. O formato exato é detectado pelo conteúdo (ver [`FormatoFirmware`]).
#[derive(Clone, Copy, Debug)]
pub enum Firmware<'a> {
    /// Um arquivo só: imagem inteira da flash, app (`.bin`) ou ELF.
    Arquivo(&'a [u8]),
    /// Os três arquivos de um build, como o `esptool write_flash` os grava.
    Partes {
        bootloader: &'a [u8],
        particoes: &'a [u8],
        app: &'a [u8],
    },
}

/// O que um firmware carregado era.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatoFirmware {
    /// Imagem inteira da flash (`esptool merge_bin`): bootloader, partições e app nos seus
    /// lugares. Dá boot pela ROM.
    ImagemFlash,
    /// Só o app (`firmware.bin`).
    App,
    /// Bootloader, partições e app em arquivos separados.
    Partes,
    /// ELF do app. Se só tem segmentos de RAM, roda direto; se tem segmentos mapeados da flash,
    /// vira imagem de app (como o `esptool elf2image`) e dá boot pelo bootloader.
    Elf,
}

/// O arquivo começa com o número mágico de ELF?
pub fn eh_elf(dados: &[u8]) -> bool {
    dados.starts_with(b"\x7fELF")
}
