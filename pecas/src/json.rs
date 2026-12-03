//! Leitor de JSON pequeno, só para as peças declarativas (o crate não tem dependências).
//! Segue a RFC 8259; limita a profundidade a 32 níveis.

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Nulo,
    Bool(bool),
    Num(f64),
    Texto(String),
    Lista(Vec<Valor>),
    /// Pares na ordem do arquivo (chave repetida é erro).
    Objeto(Vec<(String, Valor)>),
}

impl Valor {
    pub fn campo(&self, nome: &str) -> Option<&Valor> {
        match self {
            Valor::Objeto(v) => v.iter().find(|(k, _)| k == nome).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn texto(&self) -> Option<&str> {
        match self {
            Valor::Texto(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Valor::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        match self {
            Valor::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn lista(&self) -> Option<&[Valor]> {
        match self {
            Valor::Lista(l) => Some(l),
            _ => None,
        }
    }
    pub fn objeto(&self) -> Option<&[(String, Valor)]> {
        match self {
            Valor::Objeto(o) => Some(o),
            _ => None,
        }
    }
}

const PROFUNDIDADE_MAX: usize = 32;

struct Leitor<'a> {
    b: &'a [u8],
    i: usize,
}

impl Leitor<'_> {
    fn erro<T>(&self, msg: &str) -> Result<T, String> {
        let antes = &self.b[..self.i.min(self.b.len())];
        let linha = antes.iter().filter(|c| **c == b'\n').count() + 1;
        Err(format!("JSON inválido na linha {linha}: {msg}"))
    }

    fn espacos(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn esperar(&mut self, c: u8) -> Result<(), String> {
        self.espacos();
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            self.erro(&format!("esperava '{}'", c as char))
        }
    }

    fn palavra(&mut self, p: &str, v: Valor) -> Result<Valor, String> {
        if self.b[self.i..].starts_with(p.as_bytes()) {
            self.i += p.len();
            Ok(v)
        } else {
            self.erro("valor desconhecido")
        }
    }

    fn valor(&mut self, prof: usize) -> Result<Valor, String> {
        if prof > PROFUNDIDADE_MAX {
            return self.erro("aninhamento demais");
        }
        self.espacos();
        match self.b.get(self.i) {
            None => self.erro("fim inesperado"),
            Some(b'{') => {
                self.i += 1;
                let mut pares: Vec<(String, Valor)> = vec![];
                self.espacos();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Valor::Objeto(pares));
                }
                loop {
                    self.espacos();
                    let k = self.texto()?;
                    if pares.iter().any(|(x, _)| *x == k) {
                        return self.erro(&format!("chave repetida \"{k}\""));
                    }
                    self.esperar(b':')?;
                    let v = self.valor(prof + 1)?;
                    pares.push((k, v));
                    self.espacos();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Valor::Objeto(pares));
                        }
                        _ => return self.erro("esperava ',' ou '}'"),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut itens = vec![];
                self.espacos();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Valor::Lista(itens));
                }
                loop {
                    itens.push(self.valor(prof + 1)?);
                    self.espacos();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Valor::Lista(itens));
                        }
                        _ => return self.erro("esperava ',' ou ']'"),
                    }
                }
            }
            Some(b'"') => Ok(Valor::Texto(self.texto()?)),
            Some(b't') => self.palavra("true", Valor::Bool(true)),
            Some(b'f') => self.palavra("false", Valor::Bool(false)),
            Some(b'n') => self.palavra("null", Valor::Nulo),
            Some(c) if *c == b'-' || c.is_ascii_digit() => self.numero(),
            Some(_) => self.erro("caractere inesperado"),
        }
    }

    fn numero(&mut self) -> Result<Valor, String> {
        let ini = self.i;
        while self.i < self.b.len()
            && matches!(
                self.b[self.i],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[ini..self.i]).unwrap_or("");
        // a gramática do JSON é mais estreita que a do Rust: sem '+' no começo, sem ".5"
        let sem_sinal = s.strip_prefix('-').unwrap_or(s);
        let zero_a_esquerda = sem_sinal.len() > 1
            && sem_sinal.starts_with('0')
            && sem_sinal.as_bytes()[1].is_ascii_digit();
        let ok = !zero_a_esquerda
            && !s.starts_with('+')
            && !s.starts_with('.')
            && !s.starts_with("-.")
            && !s.ends_with('.');
        match s.parse::<f64>() {
            Ok(n) if ok && n.is_finite() => Ok(Valor::Num(n)),
            _ => self.erro(&format!("número inválido \"{s}\"")),
        }
    }

    fn texto(&mut self) -> Result<String, String> {
        if self.b.get(self.i) != Some(&b'"') {
            return self.erro("esperava texto entre aspas");
        }
        self.i += 1;
        let mut s: Vec<u8> = vec![];
        loop {
            let Some(&c) = self.b.get(self.i) else {
                return self.erro("texto sem fim");
            };
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else {
                        return self.erro("escape sem fim");
                    };
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hex = self.b.get(self.i..self.i + 4).unwrap_or(b"");
                            let h = std::str::from_utf8(hex)
                                .ok()
                                .and_then(|h| u32::from_str_radix(h, 16).ok());
                            self.i += 4;
                            match h.and_then(char::from_u32) {
                                Some(c) => c,
                                None => {
                                    return self
                                        .erro("\\u inválido (pares substitutos não são aceitos)")
                                }
                            }
                        }
                        _ => return self.erro("escape inválido"),
                    };
                    let mut buf = [0u8; 4];
                    s.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                c if c < 0x20 => return self.erro("caractere de controle dentro de texto"),
                c => s.push(c),
            }
        }
        String::from_utf8(s).or_else(|_| self.erro("texto não é UTF-8"))
    }
}

/// Lê um documento JSON inteiro.
pub fn ler(texto: &str) -> Result<Valor, String> {
    let mut l = Leitor {
        b: texto.as_bytes(),
        i: 0,
    };
    let v = l.valor(0)?;
    l.espacos();
    if l.i != l.b.len() {
        return l.erro("sobrou texto depois do valor");
    }
    Ok(v)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_objeto_lista_e_escapes() {
        let v = ler(r#"{"a": [1, -2.5e1, true, null], "b": "x\"ç\n"}"#).unwrap();
        assert_eq!(v.campo("a").unwrap().lista().unwrap()[1], Valor::Num(-25.0));
        assert_eq!(v.campo("b").unwrap().texto(), Some("x\"ç\n"));
    }

    #[test]
    fn recusa_lixo() {
        for t in [
            "{",
            "[1,]",
            "01",
            "{\"a\":1,}",
            "01x",
            "+1",
            ".5",
            "{\"a\":1}x",
            "\"\u{1}\"",
            "{\"a\":1,\"a\":2}",
        ] {
            assert!(ler(t).is_err(), "{t}");
        }
        let fundo = "[".repeat(40) + &"]".repeat(40);
        assert!(ler(&fundo).is_err());
    }
}
