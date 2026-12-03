//! Flash SPI do ESP8266: o controlador SPI0 (`0x6000_0200`) e o chip de flash ligado a ele.
//!
//! O firmware fala com a flash de dois jeitos:
//! - lendo a janela de cache (`0x4020_0000`, XIP), que está em `barramento`;
//! - mandando comandos pelo SPI0: escreve endereço e tamanho em `SPI_ADDR`, liga um bit em
//!   `SPI_CMD` e lê/escreve os dados em `SPI_W0..W15`. É o que a ROM (`SPIRead`, `SPIWrite`,
//!   `SPIEraseSector`) faz por baixo.
//!
//! Bits e deslocamentos vêm do mapa público de registradores do ESP8266 (`spi_register.h` do
//! ESP8266_RTOS_SDK): fatos sobre o chip, nenhum código copiado. O comando executa na hora (o bit
//! de `SPI_CMD` já volta zerado). Não foi comparado com hardware real.

/// Fabricante Winbond (0xEF), tipo 0x40 (W25Qxx). O terceiro byte é log2 do tamanho.
const FABRICANTE: u32 = 0xef;
const TIPO: u32 = 0x40;

pub const SETOR: usize = 4096;
pub const BLOCO: usize = 64 * 1024;

const CMD_READ: u32 = 1 << 31;
const CMD_WREN: u32 = 1 << 30;
const CMD_WRDI: u32 = 1 << 29;
const CMD_RDID: u32 = 1 << 28;
const CMD_RDSR: u32 = 1 << 27;
const CMD_WRSR: u32 = 1 << 26;
const CMD_PP: u32 = 1 << 25;
const CMD_SE: u32 = 1 << 24;
const CMD_BE: u32 = 1 << 23;
const CMD_CE: u32 = 1 << 22;

const REG_CMD: u32 = 0x00;
const REG_ADDR: u32 = 0x04;
const REG_RD_STATUS: u32 = 0x10;
const REG_W0: u32 = 0x40;
const REG_W15: u32 = 0x7c;

/// Bit "escrita habilitada" (WEL) do registrador de status da flash.
const STATUS_WEL: u32 = 1 << 1;

/// Controlador SPI0 + estado do chip de flash (o conteúdo fica no barramento).
#[derive(Clone)]
pub struct ControladorSpi {
    regs: [u32; 64],
    /// Registrador de status da flash (WIP é sempre 0: tudo termina na hora).
    status: u32,
    /// Alguma escrita ou apagamento mudou a flash desde a carga.
    pub alterada: bool,
}

impl Default for ControladorSpi {
    fn default() -> Self {
        ControladorSpi {
            regs: [0; 64],
            status: 0,
            alterada: false,
        }
    }
}

/// JEDEC ID que a flash responde ao RDID (byte baixo = fabricante).
pub fn jedec_id(tamanho: usize) -> u32 {
    let log2 = usize::BITS - 1 - tamanho.max(1).leading_zeros();
    FABRICANTE | (TIPO << 8) | (log2 << 16)
}

/// Grava como a flash real: só leva bits de 1 para 0.
pub fn programar(flash: &mut [u8], endereco: usize, dados: &[u8]) -> bool {
    let Some(alvo) = endereco
        .checked_add(dados.len())
        .and_then(|fim| flash.get_mut(endereco..fim))
    else {
        return false;
    };
    for (f, d) in alvo.iter_mut().zip(dados) {
        *f &= *d;
    }
    true
}

/// Apaga (`0xff`) `tamanho` bytes alinhados a partir de `endereco`.
pub fn apagar(flash: &mut [u8], endereco: usize, tamanho: usize) -> bool {
    let inicio = endereco - endereco % tamanho;
    match flash.get_mut(inicio..inicio + tamanho) {
        Some(f) => {
            f.fill(0xff);
            true
        }
        None => false,
    }
}

impl ControladorSpi {
    pub fn ler(&self, desloc: u32) -> u32 {
        match desloc {
            REG_CMD => 0, // terminou
            REG_RD_STATUS => self.status,
            d => self.regs[(d as usize / 4) & 63],
        }
    }

    pub fn escrever(&mut self, desloc: u32, v: u32, flash: &mut [u8]) {
        if desloc == REG_CMD {
            self.executar(v, flash);
            return;
        }
        if desloc == REG_RD_STATUS {
            self.status = v;
        }
        self.regs[(desloc as usize / 4) & 63] = v;
    }

    fn buffer(&self) -> Vec<u8> {
        (REG_W0..=REG_W15)
            .step_by(4)
            .flat_map(|r| self.regs[r as usize / 4].to_le_bytes())
            .collect()
    }

    fn executar(&mut self, cmd: u32, flash: &mut [u8]) {
        let addr_reg = self.regs[REG_ADDR as usize / 4];
        let endereco = (addr_reg & 0xff_ffff) as usize;
        let tamanho = ((addr_reg >> 24) as usize).min(64);
        if cmd & CMD_WREN != 0 {
            self.status |= STATUS_WEL;
        }
        if cmd & CMD_WRDI != 0 {
            self.status &= !STATUS_WEL;
        }
        if cmd & CMD_RDID != 0 {
            self.regs[REG_W0 as usize / 4] = jedec_id(flash.len());
        }
        if cmd & CMD_RDSR != 0 {
            self.regs[REG_RD_STATUS as usize / 4] = self.status;
        }
        if cmd & CMD_READ != 0 {
            let mut b = [0xffu8; 64];
            for (i, x) in b.iter_mut().enumerate().take(tamanho) {
                *x = flash.get(endereco + i).copied().unwrap_or(0xff);
            }
            for (i, r) in (REG_W0..=REG_W15).step_by(4).enumerate() {
                let p = i * 4;
                self.regs[r as usize / 4] =
                    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
            }
        }
        let escrita = CMD_PP | CMD_SE | CMD_BE | CMD_CE | CMD_WRSR;
        if cmd & escrita != 0 && self.status & STATUS_WEL != 0 {
            let mudou = if cmd & CMD_PP != 0 {
                let dados = self.buffer();
                programar(flash, endereco, &dados[..tamanho])
            } else if cmd & CMD_SE != 0 {
                apagar(flash, endereco, SETOR)
            } else if cmd & CMD_BE != 0 {
                apagar(flash, endereco, BLOCO)
            } else if cmd & CMD_CE != 0 {
                flash.fill(0xff);
                true
            } else {
                false // WRSR: o status de proteção não é modelado
            };
            self.alterada |= mudou;
            self.status &= !STATUS_WEL;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn jedec_de_4mb_e_1mb() {
        assert_eq!(jedec_id(4 << 20), 0x16_40ef);
        assert_eq!(jedec_id(1 << 20), 0x14_40ef);
    }

    #[test]
    fn ler_programar_e_apagar_pelo_spi0() {
        let mut flash = vec![0xffu8; 2 * SETOR];
        let mut c = ControladorSpi::default();
        // PP sem WREN é ignorado
        c.escrever(REG_W0, 0x1234_5678, &mut flash);
        c.escrever(REG_ADDR, 0x10 | (4 << 24), &mut flash);
        c.escrever(REG_CMD, CMD_PP, &mut flash);
        assert_eq!(&flash[0x10..0x14], &[0xff; 4]);
        c.escrever(REG_CMD, CMD_WREN, &mut flash);
        c.escrever(REG_CMD, CMD_PP, &mut flash);
        assert_eq!(&flash[0x10..0x14], &[0x78, 0x56, 0x34, 0x12]);
        assert!(c.alterada);
        // leitura de volta
        c.escrever(REG_W0, 0, &mut flash);
        c.escrever(REG_CMD, CMD_READ, &mut flash);
        assert_eq!(c.ler(REG_W0), 0x1234_5678);
        assert_eq!(c.ler(REG_CMD), 0);
        // gravar só leva bits a zero
        c.escrever(REG_W0, 0xffff_ff00, &mut flash);
        c.escrever(REG_CMD, CMD_WREN, &mut flash);
        c.escrever(REG_CMD, CMD_PP, &mut flash);
        assert_eq!(flash[0x10], 0x00);
        assert_eq!(flash[0x11], 0x56);
        // apagar o setor
        c.escrever(REG_ADDR, 0x123, &mut flash);
        c.escrever(REG_CMD, CMD_WREN | CMD_SE, &mut flash);
        assert_eq!(&flash[0x10..0x14], &[0xff; 4]);
        // RDID
        c.escrever(REG_CMD, CMD_RDID, &mut flash);
        assert_eq!(c.ler(REG_W0) & 0xff, 0xef);
    }
}
