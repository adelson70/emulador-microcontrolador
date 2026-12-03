//! Leitura mínima de ELF32 little-endian do Xtensa: só os segmentos `PT_LOAD` e a entrada.
//!
//! Formato descrito na especificação System V ABI (gABI); o código é nosso.

use std::fmt;

const EM_XTENSA: u16 = 94;
const PT_LOAD: u32 = 1;

/// Um segmento carregável: `dados` (do arquivo) e depois `memsz - dados.len()` zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentoElf {
    pub endereco: u32,
    pub dados: Vec<u8>,
    pub tamanho_memoria: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elf {
    pub entrada: u32,
    pub segmentos: Vec<SegmentoElf>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErroElf {
    NaoEhElf,
    NaoEhXtensa32Le,
    Truncado,
}

impl fmt::Display for ErroElf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroElf::NaoEhElf => write!(f, "não é ELF"),
            ErroElf::NaoEhXtensa32Le => write!(f, "o ELF não é de Xtensa 32 bits little-endian"),
            ErroElf::Truncado => write!(f, "ELF truncado"),
        }
    }
}

impl std::error::Error for ErroElf {}

fn u16_le(b: &[u8], p: usize) -> Result<u16, ErroElf> {
    let s = b.get(p..p + 2).ok_or(ErroElf::Truncado)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], p: usize) -> Result<u32, ErroElf> {
    let s = b.get(p..p + 4).ok_or(ErroElf::Truncado)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl Elf {
    pub fn ler(b: &[u8]) -> Result<Elf, ErroElf> {
        if !b.starts_with(b"\x7fELF") {
            return Err(ErroElf::NaoEhElf);
        }
        // classe 1 = 32 bits, dados 1 = little-endian
        if b.get(4) != Some(&1) || b.get(5) != Some(&1) || u16_le(b, 18)? != EM_XTENSA {
            return Err(ErroElf::NaoEhXtensa32Le);
        }
        let entrada = u32_le(b, 24)?;
        let phoff = u32_le(b, 28)? as usize;
        let phentsize = usize::from(u16_le(b, 42)?);
        let phnum = usize::from(u16_le(b, 44)?);
        let mut segmentos = Vec::new();
        for i in 0..phnum {
            let h = phoff.checked_add(i * phentsize).ok_or(ErroElf::Truncado)?;
            if u32_le(b, h)? != PT_LOAD {
                continue;
            }
            let offset = u32_le(b, h + 4)? as usize;
            let paddr = u32_le(b, h + 12)?;
            let filesz = u32_le(b, h + 16)? as usize;
            let memsz = u32_le(b, h + 20)?;
            if filesz == 0 && memsz == 0 {
                continue;
            }
            let fim = offset.checked_add(filesz).ok_or(ErroElf::Truncado)?;
            let dados = b.get(offset..fim).ok_or(ErroElf::Truncado)?.to_vec();
            segmentos.push(SegmentoElf {
                endereco: paddr,
                dados,
                tamanho_memoria: memsz.max(filesz as u32),
            });
        }
        Ok(Elf { entrada, segmentos })
    }

    /// Monta um ELF32 mínimo (só cabeçalho e program headers). Usado nos testes e exemplos.
    pub fn serializar(&self) -> Vec<u8> {
        let n = self.segmentos.len();
        let mut o = vec![0u8; 52 + 32 * n];
        o[..4].copy_from_slice(b"\x7fELF");
        o[4] = 1; // 32 bits
        o[5] = 1; // little-endian
        o[6] = 1; // versão
        o[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
        o[18..20].copy_from_slice(&EM_XTENSA.to_le_bytes());
        o[20..24].copy_from_slice(&1u32.to_le_bytes());
        o[24..28].copy_from_slice(&self.entrada.to_le_bytes());
        o[28..32].copy_from_slice(&52u32.to_le_bytes());
        o[40..42].copy_from_slice(&52u16.to_le_bytes());
        o[42..44].copy_from_slice(&32u16.to_le_bytes());
        o[44..46].copy_from_slice(&(n as u16).to_le_bytes());
        for (i, s) in self.segmentos.iter().enumerate() {
            let offset = o.len() as u32;
            o.extend_from_slice(&s.dados);
            let h = 52 + 32 * i;
            let campos = [
                PT_LOAD,
                offset,
                s.endereco,
                s.endereco,
                s.dados.len() as u32,
                s.tamanho_memoria,
                7,
                4,
            ];
            for (k, c) in campos.iter().enumerate() {
                o[h + 4 * k..h + 4 * k + 4].copy_from_slice(&c.to_le_bytes());
            }
        }
        o
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_e_erros() {
        let e = Elf {
            entrada: 0x4010_0004,
            segmentos: vec![
                SegmentoElf {
                    endereco: 0x4010_0000,
                    dados: vec![1, 2, 3],
                    tamanho_memoria: 3,
                },
                SegmentoElf {
                    endereco: 0x3ffe_8000,
                    dados: vec![9],
                    tamanho_memoria: 16,
                },
            ],
        };
        assert_eq!(Elf::ler(&e.serializar()), Ok(e.clone()));
        assert_eq!(Elf::ler(b"nada"), Err(ErroElf::NaoEhElf));
        let mut arm = e.serializar();
        arm[18] = 40; // EM_ARM
        assert_eq!(Elf::ler(&arm), Err(ErroElf::NaoEhXtensa32Le));
        assert_eq!(Elf::ler(&e.serializar()[..60]), Err(ErroElf::Truncado));
    }
}
