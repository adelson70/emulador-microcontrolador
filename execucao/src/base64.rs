//! Base64 padrão (RFC 4648), sem dependência: firmware que chega pelo MCP e imagens que saem.

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn codificar(dados: &[u8]) -> String {
    let mut saida = String::with_capacity(dados.len().div_ceil(3) * 4);
    for bloco in dados.chunks(3) {
        let b = [
            bloco[0],
            bloco.get(1).copied().unwrap_or(0),
            bloco.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= bloco.len() {
                saida.push(ALFABETO[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                saida.push('=');
            }
        }
    }
    saida
}

pub fn decodificar(texto: &str) -> Result<Vec<u8>, String> {
    let mut saida = Vec::with_capacity(texto.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in texto.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            break;
        }
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(format!("caractere inválido em base64: {:?}", c as char)),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            saida.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        for t in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            let c = codificar(t.as_bytes());
            assert_eq!(decodificar(&c).unwrap(), t.as_bytes());
        }
        assert_eq!(codificar(b"foobar"), "Zm9vYmFy");
        assert_eq!(codificar(b"fo"), "Zm8=");
        assert!(decodificar("a$b").is_err());
    }
}
