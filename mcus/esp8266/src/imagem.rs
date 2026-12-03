//! Imagem de firmware do ESP8266 no formato `0xE9` (o que o `esptool` grava e a ROM lê).
//!
//! Layout do formato (descrito na documentação do esptool; o código aqui é nosso):
//!
//! ```text
//! 0   magic 0xE9
//! 1   número de segmentos
//! 2   modo da flash        3  tamanho/frequência da flash
//! 4   endereço de entrada (u32 LE)
//! 8   [endereço u32][tamanho u32][dados…] × segmentos
//!     preenchimento até 1 byte antes de múltiplo de 16, depois 1 byte de checksum
//! ```
//!
//! O checksum é o XOR de `0xEF` com todos os bytes de dados dos segmentos.
//! Imagens com magic `0xEA` (formato novo do SDK NONOS, `boot_v1.x`) ainda não são aceitas.

use std::fmt;

pub const MAGIC: u8 = 0xe9;
const SEMENTE_CHECKSUM: u8 = 0xef;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segmento {
    pub endereco: u32,
    pub dados: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imagem {
    pub entrada: u32,
    pub modo_flash: u8,
    pub tamanho_frequencia: u8,
    pub segmentos: Vec<Segmento>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErroImagem {
    Vazia,
    MagicInvalido(u8),
    Truncada,
    ChecksumInvalido { esperado: u8, lido: u8 },
}

impl fmt::Display for ErroImagem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroImagem::Vazia => write!(f, "imagem vazia"),
            ErroImagem::MagicInvalido(m) => {
                write!(f, "magic {m:#04x} não é de imagem ESP8266 (esperado 0xe9)")
            }
            ErroImagem::Truncada => write!(f, "imagem truncada"),
            ErroImagem::ChecksumInvalido { esperado, lido } => {
                write!(f, "checksum {lido:#04x} (esperado {esperado:#04x})")
            }
        }
    }
}

impl std::error::Error for ErroImagem {}

fn u32_le(b: &[u8], pos: usize) -> Result<u32, ErroImagem> {
    let fatia = b.get(pos..pos + 4).ok_or(ErroImagem::Truncada)?;
    Ok(u32::from_le_bytes([fatia[0], fatia[1], fatia[2], fatia[3]]))
}

impl Imagem {
    pub fn ler(bytes: &[u8]) -> Result<Imagem, ErroImagem> {
        let magic = *bytes.first().ok_or(ErroImagem::Vazia)?;
        if magic != MAGIC {
            return Err(ErroImagem::MagicInvalido(magic));
        }
        if bytes.len() < 8 {
            return Err(ErroImagem::Truncada);
        }
        let n = bytes[1] as usize;
        let mut pos = 8;
        let mut segmentos = Vec::with_capacity(n);
        let mut soma = SEMENTE_CHECKSUM;
        for _ in 0..n {
            let endereco = u32_le(bytes, pos)?;
            let tam = u32_le(bytes, pos + 4)? as usize;
            pos += 8;
            let fim = pos.checked_add(tam).ok_or(ErroImagem::Truncada)?;
            let dados = bytes.get(pos..fim).ok_or(ErroImagem::Truncada)?.to_vec();
            soma = dados.iter().fold(soma, |a, b| a ^ b);
            segmentos.push(Segmento { endereco, dados });
            pos = fim;
        }
        // O checksum fica no último byte do bloco de 16 bytes em que a imagem termina.
        let pos_checksum = (pos + 1).div_ceil(16) * 16 - 1;
        let lido = *bytes.get(pos_checksum).ok_or(ErroImagem::Truncada)?;
        if lido != soma {
            return Err(ErroImagem::ChecksumInvalido {
                esperado: soma,
                lido,
            });
        }
        Ok(Imagem {
            entrada: u32_le(bytes, 4)?,
            modo_flash: bytes[2],
            tamanho_frequencia: bytes[3],
            segmentos,
        })
    }

    /// Posição, no arquivo da imagem, do primeiro byte de dados de cada segmento.
    pub fn deslocamentos(&self) -> Vec<usize> {
        let mut pos = 8;
        self.segmentos
            .iter()
            .map(|s| {
                let d = pos + 8;
                pos = d + s.dados.len();
                d
            })
            .collect()
    }

    /// Monta os bytes de uma imagem (útil nos testes e para gerar exemplos).
    pub fn serializar(&self) -> Vec<u8> {
        let mut o = vec![
            MAGIC,
            self.segmentos.len() as u8,
            self.modo_flash,
            self.tamanho_frequencia,
        ];
        o.extend_from_slice(&self.entrada.to_le_bytes());
        let mut soma = SEMENTE_CHECKSUM;
        for s in &self.segmentos {
            o.extend_from_slice(&s.endereco.to_le_bytes());
            o.extend_from_slice(&(s.dados.len() as u32).to_le_bytes());
            o.extend_from_slice(&s.dados);
            soma = s.dados.iter().fold(soma, |a, b| a ^ b);
        }
        let pos_checksum = (o.len() + 1).div_ceil(16) * 16 - 1;
        o.resize(pos_checksum, 0);
        o.push(soma);
        o
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exemplo() -> Imagem {
        Imagem {
            entrada: 0x4010_0000,
            modo_flash: 2,
            tamanho_frequencia: 0x40,
            segmentos: vec![
                Segmento {
                    endereco: 0x4010_0000,
                    dados: vec![1, 2, 3, 4, 5, 6, 7, 8],
                },
                Segmento {
                    endereco: 0x3ffe_8000,
                    dados: vec![9, 10, 11, 12],
                },
            ],
        }
    }

    #[test]
    fn ida_e_volta() {
        let img = exemplo();
        let bytes = img.serializar();
        assert_eq!(bytes.len() % 16, 0);
        assert_eq!(Imagem::ler(&bytes), Ok(img));
        assert_eq!(exemplo().deslocamentos(), vec![16, 32]);
    }

    #[test]
    fn erros() {
        assert_eq!(Imagem::ler(&[]), Err(ErroImagem::Vazia));
        assert_eq!(
            Imagem::ler(&[0xea, 0, 0, 0, 0, 0, 0, 0]),
            Err(ErroImagem::MagicInvalido(0xea))
        );
        let bytes = exemplo().serializar();
        assert_eq!(Imagem::ler(&bytes[..12]), Err(ErroImagem::Truncada));
        let mut ruim = bytes.clone();
        *ruim.last_mut().unwrap() ^= 0xff;
        assert!(matches!(
            Imagem::ler(&ruim),
            Err(ErroImagem::ChecksumInvalido { .. })
        ));
    }
}
