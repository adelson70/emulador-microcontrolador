//! Display de 7 segmentos: um dígito (`display-7seg`) e quatro dígitos multiplexados
//! (`display-7seg-4`), cátodo ou ânodo comum.
//!
//! Um segmento acende quando o pino dele e o comum do dígito estão em lados opostos: cátodo
//! comum = segmento alto e comum baixo; ânodo comum = segmento baixo e comum alto. Persistência
//! da visão: o que aparece é a média de uma janela de 20 ms (50 Hz). Um segmento conta como
//! aceso se ficou aceso em pelo menos metade do tempo em que o dígito dele estava ativo nessa
//! janela; dígito que não foi ativado na janela fica apagado. Assim a varredura (SevSeg,
//! 1–5 ms por dígito) mostra os quatro dígitos e os transitórios curtos entre um e outro somem.
//!
//! Segmentos num byte: bit 0 = a, 1 = b, … 6 = g, 7 = dp.

use crate::tipos::*;

pub const INFO_1: InfoTipo = InfoTipo {
    id: "display-7seg",
    nome: "Display de 7 segmentos (1 dígito)",
    pinos: &["A", "B", "C", "D", "E", "F", "G", "DP", "COM"],
    propriedades: &[ANODO_COMUM],
    criar: || Box::new(Display7Seg::novo(1)),
};

pub const INFO_4: InfoTipo = InfoTipo {
    id: "display-7seg-4",
    nome: "Display de 7 segmentos (4 dígitos multiplexados)",
    pinos: &[
        "A", "B", "C", "D", "E", "F", "G", "DP", "DIG1", "DIG2", "DIG3", "DIG4",
    ],
    propriedades: &[ANODO_COMUM],
    criar: || Box::new(Display7Seg::novo(4)),
};

const ANODO_COMUM: InfoPropriedade = InfoPropriedade {
    nome: "anodo_comum",
    padrao: 0.0,
    min: 0.0,
    max: 1.0,
    unidade: "",
    descricao: "0 = cátodo comum (segmento acende em alto), 1 = ânodo comum (acende em baixo).",
};

/// Janela da persistência da visão.
pub const JANELA: Ns = 20 * MS;

/// Padrões dos dígitos 0–9 e A–F (bit 0 = a … bit 6 = g).
pub const DIGITOS: [u8; 16] = [
    0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F, 0x77, 0x7C, 0x39, 0x5E, 0x79, 0x71,
];

/// Caractere de um padrão de segmentos (sem o ponto); `' '` = apagado; `None` = desconhecido.
pub fn caractere(segmentos: u8) -> Option<char> {
    let s = segmentos & 0x7F;
    if s == 0 {
        return Some(' ');
    }
    if s == 0x40 {
        return Some('-');
    }
    DIGITOS
        .iter()
        .position(|d| *d == s)
        .and_then(|i| char::from_digit(i as u32, 16))
        .map(|c| c.to_ascii_uppercase())
}

pub struct Display7Seg {
    digitos: usize,
    anodo: bool,
    /// Pinos: 8 segmentos + comuns.
    niveis: Vec<Nivel>,
    janela: Option<Ns>,
    houve_evento: bool,
    ultimo: Ns,
    ativo_ns: [Ns; 4],
    seg_ns: [[Ns; 8]; 4],
    visivel: [u8; 4],
}

impl Display7Seg {
    pub fn novo(digitos: usize) -> Self {
        Display7Seg {
            digitos,
            anodo: false,
            niveis: vec![Nivel::Baixo; 8 + digitos],
            janela: None,
            houve_evento: false,
            ultimo: 0,
            ativo_ns: [0; 4],
            seg_ns: [[0; 8]; 4],
            visivel: [0; 4],
        }
    }

    fn dig_ativo(&self, k: usize) -> bool {
        self.niveis[8 + k].alto() == self.anodo
    }

    /// Segmentos acesos agora no dígito `k` (0 se o dígito está desligado).
    pub fn aceso_agora(&self, k: usize) -> u8 {
        if !self.dig_ativo(k) {
            return 0;
        }
        (0..8)
            .filter(|&s| self.niveis[s].alto() != self.anodo)
            .fold(0, |a, s| a | (1 << s))
    }

    /// Segmentos que a pessoa vê em cada dígito (média da última janela de 20 ms).
    pub fn segmentos(&self) -> &[u8] {
        &self.visivel[..self.digitos]
    }

    /// O que o display mostra, um caractere por dígito (`?` = padrão desconhecido; `.` depois
    /// do caractere se o ponto estiver aceso).
    pub fn texto(&self) -> String {
        let mut s = String::new();
        for &seg in self.segmentos() {
            s.push(caractere(seg).unwrap_or('?'));
            if seg & 0x80 != 0 {
                s.push('.');
            }
        }
        s
    }

    fn contar(&mut self, t: Ns) {
        let dt = t.saturating_sub(self.ultimo);
        for k in 0..self.digitos {
            if self.dig_ativo(k) {
                self.ativo_ns[k] += dt;
                let a = self.aceso_agora(k);
                for s in 0..8 {
                    if a & (1 << s) != 0 {
                        self.seg_ns[k][s] += dt;
                    }
                }
            }
        }
        self.ultimo = t;
    }

    fn fechar(&mut self, t: Ns) {
        for k in 0..self.digitos {
            let ativo = self.ativo_ns[k];
            self.visivel[k] = if ativo == 0 {
                0
            } else {
                (0..8)
                    .filter(|&s| self.seg_ns[k][s] * 2 >= ativo)
                    .fold(0, |a, s| a | (1 << s))
            };
        }
        self.ativo_ns = [0; 4];
        self.seg_ns = [[0; 8]; 4];
        self.janela = Some(t);
    }
}

impl Peca for Display7Seg {
    fn info(&self) -> &'static InfoTipo {
        if self.digitos == 1 {
            &INFO_1
        } else {
            &INFO_4
        }
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "anodo_comum").then_some(f64::from(u8::from(self.anodo)))
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(self.info(), nome, valor)?;
        if self.janela.is_some() {
            self.contar(t);
        }
        self.anodo = v >= 0.5;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino >= self.niveis.len() {
            return;
        }
        match self.janela {
            None => {
                self.ultimo = t;
                self.janela = Some(t);
            }
            Some(ini) => {
                self.contar(t);
                if t >= ini + JANELA {
                    self.fechar(t);
                }
            }
        }
        self.niveis[pino] = nivel;
        self.houve_evento = true;
    }

    fn avancar(&mut self, ate: Ns, _s: &mut Vec<EventoPeca>) {
        if let Some(ini) = self.janela {
            let fim = ini + JANELA;
            if fim <= ate {
                self.contar(fim);
                self.fechar(fim);
                if !self.houve_evento {
                    // nada mudou numa janela inteira: imagem parada, sem mais tiques
                    self.janela = None;
                }
                self.houve_evento = false;
            }
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.janela.map(|i| i + JANELA)
    }

    fn estado_visual(&self) -> EstadoVisual {
        // uma linha por dígito, da esquerda para a direita: a b c d e f g dp
        EstadoVisual::Bits {
            largura: 8,
            altura: self.digitos,
            dados: self.segmentos().iter().map(|s| s.reverse_bits()).collect(),
        }
    }
}
