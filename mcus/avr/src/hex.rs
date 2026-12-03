//! Leitor de Intel HEX (o formato que o `arduino-cli` e o `avr-objcopy` geram).

use std::fmt;

/// Erro ao ler um arquivo Intel HEX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroHex {
    /// A linha não começa com `:` ou tem tamanho/dígitos inválidos.
    LinhaInvalida { linha: usize },
    /// A soma de verificação não bate.
    SomaErrada { linha: usize },
    /// Tipo de registro que não conhecemos.
    TipoDesconhecido { linha: usize, tipo: u8 },
    /// O dado cai fora da flash de 32 KB.
    ForaDaFlash { linha: usize, endereco: u32 },
}

impl fmt::Display for ErroHex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroHex::LinhaInvalida { linha } => write!(f, "HEX: linha {linha} inválida"),
            ErroHex::SomaErrada { linha } => {
                write!(f, "HEX: soma de verificação errada na linha {linha}")
            }
            ErroHex::TipoDesconhecido { linha, tipo } => {
                write!(
                    f,
                    "HEX: tipo de registro {tipo:#04x} desconhecido na linha {linha}"
                )
            }
            ErroHex::ForaDaFlash { linha, endereco } => {
                write!(
                    f,
                    "HEX: endereço {endereco:#x} fora da flash (linha {linha})"
                )
            }
        }
    }
}

impl std::error::Error for ErroHex {}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Converte o texto HEX em `(endereço, bytes)`, na ordem do arquivo. Soma de verificação,
/// registros de endereço estendido (02 e 04) e fim de arquivo (01) são tratados; registros de
/// endereço inicial (03 e 05) são aceitos e ignorados.
pub fn ler_hex(texto: &str, limite_bytes: usize) -> Result<Vec<(u32, Vec<u8>)>, ErroHex> {
    let mut saida = Vec::new();
    let mut base: u32 = 0;
    for (i, linha) in texto.lines().enumerate() {
        let n = i + 1;
        let linha = linha.trim();
        if linha.is_empty() {
            continue;
        }
        let bytes = linha.as_bytes();
        if bytes[0] != b':' || bytes.len() < 11 || (bytes.len() - 1) % 2 != 0 {
            return Err(ErroHex::LinhaInvalida { linha: n });
        }
        let mut v = Vec::with_capacity((bytes.len() - 1) / 2);
        for par in bytes[1..].chunks(2) {
            let (Some(a), Some(b)) = (nibble(par[0]), nibble(par[1])) else {
                return Err(ErroHex::LinhaInvalida { linha: n });
            };
            v.push((a << 4) | b);
        }
        let tam = v[0] as usize;
        if v.len() != tam + 5 {
            return Err(ErroHex::LinhaInvalida { linha: n });
        }
        let soma = v.iter().fold(0u8, |s, b| s.wrapping_add(*b));
        if soma != 0 {
            return Err(ErroHex::SomaErrada { linha: n });
        }
        let endereco = ((v[1] as u32) << 8) | v[2] as u32;
        let tipo = v[3];
        let dados = &v[4..4 + tam];
        match tipo {
            0x00 => {
                let ini = base + endereco;
                if ini as usize + tam > limite_bytes {
                    return Err(ErroHex::ForaDaFlash {
                        linha: n,
                        endereco: ini,
                    });
                }
                saida.push((ini, dados.to_vec()));
            }
            0x01 => break,
            0x02 if tam == 2 => base = (((dados[0] as u32) << 8) | dados[1] as u32) << 4,
            0x04 if tam == 2 => base = (((dados[0] as u32) << 8) | dados[1] as u32) << 16,
            0x03 | 0x05 => {}
            t => return Err(ErroHex::TipoDesconhecido { linha: n, tipo: t }),
        }
    }
    Ok(saida)
}
