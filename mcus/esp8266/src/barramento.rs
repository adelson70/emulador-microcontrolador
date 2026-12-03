//! Mapa de memória do ESP8266 e o `Bus` que o núcleo LX106 enxerga.
//!
//! | Região | Endereço | Tamanho | Acesso |
//! |---|---|---|---|
//! | ROM de máscara | `0x4000_0000` | 64 KB | leitura/execução; só existe se o usuário fornecer |
//! | DRAM | `0x3FFE_8000` | 96 KB | leitura/escrita (não executável) |
//! | IRAM | `0x4010_0000` | 32 KB | leitura/escrita/execução |
//! | Janela da flash | `0x4020_0000` | 1 MB | leitura/execução |
//! | Periféricos | `0x6000_0000` e DPORT `0x3FF0_0000` | 4 KB cada | ver `perifericos` |
//!
//! A janela da flash (XIP) mostra 1 MB da flash a partir de `pagina_flash`, que o gancho de
//! `Cache_Read_Enable` escolhe (o registrador de página do cache em si não é modelado). O SPI0
//! (`0x6000_0200`) fica aqui, e não em `perifericos`, porque precisa da flash.
//!
//! Limite desta fase (ver README): acessos de 8/16 bits à IRAM e à flash são aceitos, enquanto no chip
//! real eles levam a `LoadStoreError` (causa 3), que o núcleo Arduino emula por software.

use crate::flash::ControladorSpi;
use crate::perifericos::{endereco_periferico, Perifericos};
use emu_core::{Bus, Fault};

pub const ROM_BASE: u32 = 0x4000_0000;
pub const ROM_TAMANHO: usize = 0x1_0000;
pub const DRAM_BASE: u32 = 0x3ffe_8000;
pub const DRAM_TAMANHO: usize = 0x1_8000;
pub const IRAM_BASE: u32 = 0x4010_0000;
pub const IRAM_TAMANHO: usize = 0x8000;
pub const FLASH_BASE: u32 = 0x4020_0000;
pub const FLASH_JANELA: usize = 0x10_0000;
const SPI0_BASE: u32 = 0x6000_0200;

fn eh_spi0(addr: u32) -> bool {
    addr & !0xff == SPI0_BASE
}

/// Região em que um endereço cai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regiao {
    Rom,
    Dram,
    Iram,
    Flash,
    Periferico,
}

pub struct Barramento {
    pub rom: Option<Vec<u8>>,
    pub dram: Vec<u8>,
    pub iram: Vec<u8>,
    pub flash: Vec<u8>,
    pub perifericos: Perifericos,
    pub spi: ControladorSpi,
    /// Deslocamento na flash do primeiro byte da janela `0x4020_0000` (múltiplo de 1 MB).
    pub pagina_flash: usize,
    /// A janela da flash só responde com o cache ligado (`Cache_Read_Enable`).
    pub cache_ligado: bool,
    /// Ciclo atual (80 MHz), para carimbar eventos.
    pub ciclo: u64,
}

impl Barramento {
    pub fn novo(tamanho_flash: usize) -> Self {
        Barramento {
            rom: None,
            dram: vec![0; DRAM_TAMANHO],
            iram: vec![0; IRAM_TAMANHO],
            flash: vec![0xff; tamanho_flash],
            perifericos: Perifericos::novo(),
            spi: ControladorSpi::default(),
            pagina_flash: 0,
            cache_ligado: true,
            ciclo: 0,
        }
    }

    pub fn regiao(&self, addr: u32) -> Option<Regiao> {
        let em = |base: u32, tam: usize| addr.wrapping_sub(base) < tam as u32;
        if endereco_periferico(addr) {
            Some(Regiao::Periferico)
        } else if em(IRAM_BASE, IRAM_TAMANHO) {
            Some(Regiao::Iram)
        } else if em(DRAM_BASE, DRAM_TAMANHO) {
            Some(Regiao::Dram)
        } else if em(FLASH_BASE, FLASH_JANELA) {
            Some(Regiao::Flash)
        } else if em(ROM_BASE, ROM_TAMANHO) && self.rom.is_some() {
            Some(Regiao::Rom)
        } else {
            None
        }
    }

    /// Bytes a partir de `addr` na região de memória (nunca de periférico).
    fn memoria(&self, addr: u32) -> Option<&[u8]> {
        match self.regiao(addr)? {
            Regiao::Rom => Some(&self.rom.as_ref()?[(addr - ROM_BASE) as usize..]),
            Regiao::Dram => Some(&self.dram[(addr - DRAM_BASE) as usize..]),
            Regiao::Iram => Some(&self.iram[(addr - IRAM_BASE) as usize..]),
            Regiao::Flash => {
                if !self.cache_ligado {
                    return None;
                }
                let desloc = self.pagina_flash + (addr - FLASH_BASE) as usize;
                let fim = self.flash.len().min(self.pagina_flash + FLASH_JANELA);
                if desloc >= fim {
                    return None;
                }
                Some(&self.flash[desloc..fim])
            }
            Regiao::Periferico => None,
        }
    }

    fn memoria_escrita(&mut self, addr: u32) -> Option<&mut [u8]> {
        match self.regiao(addr)? {
            Regiao::Dram => Some(&mut self.dram[(addr - DRAM_BASE) as usize..]),
            Regiao::Iram => Some(&mut self.iram[(addr - IRAM_BASE) as usize..]),
            _ => None,
        }
    }

    /// Lê `n` bytes (1, 2 ou 4) em little-endian.
    fn ler(&mut self, addr: u32, n: usize) -> Result<u32, Fault> {
        if eh_spi0(addr) {
            let v = self.spi.ler(addr & 0xfc);
            return Ok(v >> ((addr & 3) * 8) & mascara(n));
        }
        if endereco_periferico(addr) {
            let v = self.perifericos.ler(addr & !3);
            return Ok(v >> ((addr & 3) * 8) & mascara(n));
        }
        let mem = self.memoria(addr).ok_or(Fault::Unmapped)?;
        if mem.len() < n {
            return Err(Fault::Unmapped);
        }
        let mut b = [0u8; 4];
        b[..n].copy_from_slice(&mem[..n]);
        Ok(u32::from_le_bytes(b))
    }

    fn escrever(&mut self, addr: u32, n: usize, v: u32) -> Result<(), Fault> {
        if eh_spi0(addr) {
            self.spi
                .escrever(addr & 0xfc, v & mascara(n), &mut self.flash);
            return Ok(());
        }
        if endereco_periferico(addr) {
            // Escrita parcial em periférico vale como escrita do valor no registrador.
            self.perifericos
                .escrever(addr & !3, v & mascara(n), self.ciclo);
            return Ok(());
        }
        match self.regiao(addr) {
            None => Err(Fault::Unmapped),
            Some(Regiao::Rom | Regiao::Flash) => Err(Fault::Prohibited),
            Some(_) => {
                let mem = self.memoria_escrita(addr).ok_or(Fault::Unmapped)?;
                if mem.len() < n {
                    return Err(Fault::Unmapped);
                }
                mem[..n].copy_from_slice(&v.to_le_bytes()[..n]);
                Ok(())
            }
        }
    }

    /// Copia bytes para a memória pelo lado do host (carga de imagem), sem passar por periférico.
    pub fn carregar(&mut self, addr: u32, dados: &[u8]) -> Result<(), Fault> {
        let mem = self.memoria_escrita(addr).ok_or(Fault::Unmapped)?;
        if mem.len() < dados.len() {
            return Err(Fault::Unmapped);
        }
        mem[..dados.len()].copy_from_slice(dados);
        Ok(())
    }

    /// Lê bytes pelo lado do host (sem efeito colateral nos periféricos).
    pub fn ler_bytes(&self, addr: u32, n: usize) -> Option<Vec<u8>> {
        let mem = self.memoria(addr)?;
        mem.get(..n).map(<[u8]>::to_vec)
    }

    /// Passa o tempo: `ciclos` de 80 MHz.
    pub fn avancar(&mut self, ciclos: u64) {
        self.ciclo += ciclos;
        self.perifericos.avancar(ciclos);
    }
}

fn mascara(n: usize) -> u32 {
    match n {
        1 => 0xff,
        2 => 0xffff,
        _ => u32::MAX,
    }
}

impl Bus for Barramento {
    fn read8(&mut self, addr: u32) -> Result<u8, Fault> {
        self.ler(addr, 1).map(|v| v as u8)
    }
    fn read16(&mut self, addr: u32) -> Result<u16, Fault> {
        self.ler(addr, 2).map(|v| v as u16)
    }
    fn read32(&mut self, addr: u32) -> Result<u32, Fault> {
        self.ler(addr, 4)
    }
    fn write8(&mut self, addr: u32, v: u8) -> Result<(), Fault> {
        self.escrever(addr, 1, u32::from(v))
    }
    fn write16(&mut self, addr: u32, v: u16) -> Result<(), Fault> {
        self.escrever(addr, 2, u32::from(v))
    }
    fn write32(&mut self, addr: u32, v: u32) -> Result<(), Fault> {
        self.escrever(addr, 4, v)
    }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        // Só ROM, IRAM e flash executam; a DRAM não (barramento de instruções separado).
        if self.regiao(pc) == Some(Regiao::Dram) {
            return Err(Fault::Prohibited);
        }
        let mem = self.memoria(pc).ok_or(Fault::Unmapped)?;
        let mut b = [0u8; 4];
        let n = mem.len().min(4);
        b[..n].copy_from_slice(&mem[..n]);
        Ok(b)
    }
    fn note_code_page(&mut self, _vidx: u32) {}
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn regioes_e_acessos() {
        let mut b = Barramento::novo(0x1000);
        b.write32(IRAM_BASE, 0x1234_5678).unwrap();
        assert_eq!(b.read32(IRAM_BASE), Ok(0x1234_5678));
        assert_eq!(b.read8(IRAM_BASE + 1), Ok(0x56));
        assert_eq!(b.read16(IRAM_BASE + 2), Ok(0x1234));
        b.write8(DRAM_BASE + 3, 0xaa).unwrap();
        assert_eq!(b.read32(DRAM_BASE), Ok(0xaa00_0000));
        // flash é só leitura e vazia (0xff)
        assert_eq!(b.read32(FLASH_BASE), Ok(0xffff_ffff));
        assert_eq!(b.write32(FLASH_BASE, 0), Err(Fault::Prohibited));
        // além do tamanho da flash
        assert_eq!(b.read32(FLASH_BASE + 0x1000), Err(Fault::Unmapped));
        // ROM ausente
        assert_eq!(b.read32(ROM_BASE), Err(Fault::Unmapped));
        assert_eq!(b.read32(0x1000_0000), Err(Fault::Unmapped));
    }

    #[test]
    fn dram_nao_executa_e_iram_executa() {
        let mut b = Barramento::novo(16);
        assert_eq!(b.fetch(DRAM_BASE), Err(Fault::Prohibited));
        b.carregar(IRAM_BASE, &[1, 2, 3, 4, 5]).unwrap();
        assert_eq!(b.fetch(IRAM_BASE + 1), Ok([2, 3, 4, 5]));
        // fim da IRAM: completa com zeros
        assert_eq!(b.fetch(IRAM_BASE + IRAM_TAMANHO as u32 - 2), Ok([0; 4]));
    }

    #[test]
    fn periferico_pelo_barramento() {
        let mut b = Barramento::novo(16);
        b.write32(0x6000_0000, u32::from(b'k')).unwrap();
        assert_eq!(b.perifericos.uart[0].saida, b"k");
        b.write32(0x3ff0_0004, 0x42).unwrap();
        assert_eq!(b.read32(0x3ff0_0004), Ok(0x42));
    }

    #[test]
    fn spi0_le_a_flash_e_a_janela_segue_a_pagina() {
        let mut b = Barramento::novo(2 * FLASH_JANELA);
        b.flash[0x10] = 0x11;
        b.flash[FLASH_JANELA + 0x10] = 0x22;
        b.write32(SPI0_BASE + 0x04, 0x10 | (4 << 24)).unwrap();
        b.write32(SPI0_BASE, 1 << 31).unwrap(); // READ
        assert_eq!(b.read32(SPI0_BASE), Ok(0));
        assert_eq!(b.read32(SPI0_BASE + 0x40), Ok(0xffff_ff11));
        assert_eq!(b.read8(FLASH_BASE + 0x10), Ok(0x11));
        b.pagina_flash = FLASH_JANELA;
        assert_eq!(b.read8(FLASH_BASE + 0x10), Ok(0x22));
    }

    #[test]
    fn rom_so_depois_de_carregada() {
        let mut b = Barramento::novo(16);
        b.rom = Some(vec![0xaa; ROM_TAMANHO]);
        assert_eq!(b.read8(ROM_BASE + 5), Ok(0xaa));
        assert_eq!(b.write8(ROM_BASE, 1), Err(Fault::Prohibited));
        assert_eq!(b.fetch(ROM_BASE + 0x80), Ok([0xaa; 4]));
    }
}
