//! Leitor mínimo de ELF32 (ARM, little-endian): os segmentos `PT_LOAD` com o endereço físico
//! (LMA). É assim que o `.data` vai para a flash (de onde o código de partida copia para a RAM).
//! Código nosso.

/// Erro ao ler o ELF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroElf {
    NaoEhElf,
    NaoEh32BitsLittleEndian,
    NaoEhArm(u16),
    Truncado,
}

impl std::fmt::Display for ErroElf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroElf::NaoEhElf => write!(f, "não é um ELF"),
            ErroElf::NaoEh32BitsLittleEndian => write!(f, "ELF não é de 32 bits little-endian"),
            ErroElf::NaoEhArm(m) => write!(f, "ELF de outra arquitetura (e_machine {m})"),
            ErroElf::Truncado => write!(f, "ELF truncado"),
        }
    }
}

impl std::error::Error for ErroElf {}

/// Um segmento carregável.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segmento {
    /// Endereço físico (onde os bytes ficam no chip).
    pub endereco: u32,
    pub dados: Vec<u8>,
}

/// Tem a assinatura de ELF?
pub fn eh_elf(dados: &[u8]) -> bool {
    dados.starts_with(b"\x7fELF")
}

fn u16_em(d: &[u8], o: usize) -> Result<u16, ErroElf> {
    d.get(o..o + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(ErroElf::Truncado)
}

fn u32_em(d: &[u8], o: usize) -> Result<u32, ErroElf> {
    d.get(o..o + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(ErroElf::Truncado)
}

/// Lê os segmentos `PT_LOAD` com bytes no arquivo (o `.bss` fica de fora).
pub fn segmentos(d: &[u8]) -> Result<Vec<Segmento>, ErroElf> {
    if !eh_elf(d) {
        return Err(ErroElf::NaoEhElf);
    }
    if d.get(4) != Some(&1) || d.get(5) != Some(&1) {
        return Err(ErroElf::NaoEh32BitsLittleEndian);
    }
    let maquina = u16_em(d, 18)?;
    if maquina != 40 {
        return Err(ErroElf::NaoEhArm(maquina));
    }
    let phoff = u32_em(d, 28)? as usize;
    let phentsize = usize::from(u16_em(d, 42)?);
    let phnum = usize::from(u16_em(d, 44)?);
    let mut lista = Vec::new();
    for i in 0..phnum {
        let h = phoff + i * phentsize;
        if u32_em(d, h)? != 1 {
            continue;
        }
        let offset = u32_em(d, h + 4)? as usize;
        let paddr = u32_em(d, h + 12)?;
        let filesz = u32_em(d, h + 16)? as usize;
        if filesz == 0 {
            continue;
        }
        let bytes = d
            .get(offset..offset + filesz)
            .ok_or(ErroElf::Truncado)?
            .to_vec();
        lista.push(Segmento {
            endereco: paddr,
            dados: bytes,
        });
    }
    Ok(lista)
}
