//! Leitor do formato UF2 (https://github.com/microsoft/uf2, MIT). Escrito do zero a partir da
//! especificação pública do formato; não copia código de terceiros.
//!
//! Um arquivo UF2 é uma sequência de blocos de 512 bytes, cada um com até 476 bytes de dados e o
//! endereço de destino.

const MAGIA_0: u32 = 0x0a32_4655;
const MAGIA_1: u32 = 0x9e5d_5157;
const MAGIA_FIM: u32 = 0x0ab1_6f30;
const BLOCO: usize = 512;
const FLAG_NAO_PRINCIPAL: u32 = 0x0000_0001;
const FLAG_FAMILIA: u32 = 0x0000_2000;

/// Identificador de família do RP2040 num UF2.
pub const FAMILIA_RP2040: u32 = 0xe48b_ff56;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroUf2 {
    /// O tamanho não é múltiplo de 512.
    TamanhoInvalido(usize),
    /// Magia errada no bloco de número dado.
    MagiaInvalida(usize),
    /// Bloco com `payload` maior que 476 bytes.
    PayloadInvalido(usize),
    /// A família do bloco não é a do RP2040.
    FamiliaDiferente {
        bloco: usize,
        familia: u32,
    },
    Vazio,
}

impl std::fmt::Display for ErroUf2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroUf2::TamanhoInvalido(n) => write!(f, "UF2 com {n} bytes: não é múltiplo de 512"),
            ErroUf2::MagiaInvalida(b) => write!(f, "UF2: bloco {b} com magia inválida"),
            ErroUf2::PayloadInvalido(b) => {
                write!(f, "UF2: bloco {b} com tamanho de dados inválido")
            }
            ErroUf2::FamiliaDiferente { bloco, familia } => {
                write!(
                    f,
                    "UF2: bloco {bloco} é da família {familia:#010x}, não do RP2040"
                )
            }
            ErroUf2::Vazio => write!(f, "UF2 sem blocos de dados"),
        }
    }
}

impl std::error::Error for ErroUf2 {}

/// Um trecho de dados com o endereço de destino.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trecho {
    pub endereco: u32,
    pub dados: Vec<u8>,
}

fn u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Lê todos os blocos de dados. Blocos marcados "não é flash principal" são pulados.
pub fn ler(bytes: &[u8]) -> Result<Vec<Trecho>, ErroUf2> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(BLOCO) {
        return Err(ErroUf2::TamanhoInvalido(bytes.len()));
    }
    let mut trechos = Vec::new();
    for (i, b) in bytes.chunks_exact(BLOCO).enumerate() {
        if u32_le(b, 0) != MAGIA_0 || u32_le(b, 4) != MAGIA_1 || u32_le(b, BLOCO - 4) != MAGIA_FIM {
            return Err(ErroUf2::MagiaInvalida(i));
        }
        let flags = u32_le(b, 8);
        if flags & FLAG_NAO_PRINCIPAL != 0 {
            continue;
        }
        let tamanho = u32_le(b, 16) as usize;
        if tamanho > 476 {
            return Err(ErroUf2::PayloadInvalido(i));
        }
        if flags & FLAG_FAMILIA != 0 {
            let familia = u32_le(b, 28);
            if familia != FAMILIA_RP2040 {
                return Err(ErroUf2::FamiliaDiferente { bloco: i, familia });
            }
        }
        trechos.push(Trecho {
            endereco: u32_le(b, 12),
            dados: b[32..32 + tamanho].to_vec(),
        });
    }
    if trechos.is_empty() {
        return Err(ErroUf2::Vazio);
    }
    Ok(trechos)
}

/// Monta um UF2 (usado nos testes e por quem quiser empacotar um binário).
pub fn montar(endereco: u32, dados: &[u8]) -> Vec<u8> {
    let total = dados.len().div_ceil(256).max(1);
    let mut saida = Vec::with_capacity(total * BLOCO);
    for (n, parte) in dados.chunks(256).enumerate() {
        let mut b = vec![0u8; BLOCO];
        let mut campo = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        campo(0, MAGIA_0);
        campo(4, MAGIA_1);
        campo(8, FLAG_FAMILIA);
        campo(12, endereco + (n * 256) as u32);
        campo(16, parte.len() as u32);
        campo(20, n as u32);
        campo(24, total as u32);
        campo(28, FAMILIA_RP2040);
        campo(BLOCO - 4, MAGIA_FIM);
        b[32..32 + parte.len()].copy_from_slice(parte);
        saida.extend_from_slice(&b);
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let dados: Vec<u8> = (0..700u32).map(|i| i as u8).collect();
        let uf2 = montar(0x1000_0000, &dados);
        assert_eq!(uf2.len(), 3 * 512);
        let t = ler(&uf2).unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!(t[1].endereco, 0x1000_0100);
        let junto: Vec<u8> = t.iter().flat_map(|x| x.dados.clone()).collect();
        assert_eq!(junto, dados);
    }

    #[test]
    fn rejeita_lixo() {
        assert_eq!(ler(&[1, 2, 3]), Err(ErroUf2::TamanhoInvalido(3)));
        assert_eq!(ler(&[0u8; 512]), Err(ErroUf2::MagiaInvalida(0)));
        let mut uf2 = montar(0x1000_0000, &[1, 2, 3]);
        uf2[28..32].copy_from_slice(&0x1234u32.to_le_bytes());
        assert!(matches!(ler(&uf2), Err(ErroUf2::FamiliaDiferente { .. })));
    }
}
