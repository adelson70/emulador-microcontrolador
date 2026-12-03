//! Mini-montador Xtensa (LX106, call0) só para os testes: programas "montados à mão" sem depender
//! de toolchain externa. Cobre o subconjunto que os testes usam e é conferido byte a byte contra a
//! tabela de instruções do próprio esp32sim (`xtensa-lx7/tests/lx106.rs`, MIT) em `testes/ouro.rs`.
//!
//! Formatos (24 bits, little-endian): `op0` bits 3:0, `t` 7:4, `s` 11:8, `r` 15:12, e `op1`/`op2`
//! em 19:16 / 23:20; `imm8` em 23:16; `imm12` em 23:12; `imm16` em 23:8; `imm18` em 23:6.
#![allow(dead_code)]

use std::collections::HashMap;

enum Item {
    Bytes(Vec<u8>),
    /// Preenche com zeros até o múltiplo de `n` (relativo à base).
    Alinhar(u32),
    /// Preenche com zeros até o deslocamento absoluto dado.
    Ate(u32),
    Rotulo(String),
    PalavraRotulo(String),
    J(String),
    Call0(String),
    /// beqz(1) bnez(5) bltz(9) bgez(0xd): `t` e registrador `s`.
    Bz(u8, u8, String),
    /// beq(1) blt(2) bltu(3) bne(9) bge(0xa) bgeu(0xb): `r`, `s`, `t`.
    Br(u8, u8, u8, String),
    L32r(u8, String),
}

pub struct Montador {
    base: u32,
    itens: Vec<Item>,
}

pub struct Programa {
    pub base: u32,
    pub bytes: Vec<u8>,
    pub rotulos: HashMap<String, u32>,
}

impl Programa {
    pub fn rotulo(&self, nome: &str) -> u32 {
        self.rotulos[nome]
    }
}

fn tres(w: u32) -> Vec<u8> {
    vec![w as u8, (w >> 8) as u8, (w >> 16) as u8]
}

fn rrr(op2: u32, op1: u32, r: u8, s: u8, t: u8) -> u32 {
    (op2 << 20) | (op1 << 16) | (u32::from(r) << 12) | (u32::from(s) << 8) | (u32::from(t) << 4)
}

fn lsai(r: u32, t: u8, s: u8, imm8: u32) -> u32 {
    2 | (u32::from(t) << 4) | (u32::from(s) << 8) | (r << 12) | ((imm8 & 0xff) << 16)
}

impl Montador {
    pub fn novo(base: u32) -> Self {
        Montador {
            base,
            itens: Vec::new(),
        }
    }

    fn pe(&mut self, w: u32) -> &mut Self {
        self.itens.push(Item::Bytes(tres(w)));
        self
    }

    // ---- diretivas ----
    pub fn rotulo(&mut self, nome: &str) -> &mut Self {
        self.itens.push(Item::Rotulo(nome.into()));
        self
    }
    pub fn alinhar(&mut self, n: u32) -> &mut Self {
        self.itens.push(Item::Alinhar(n));
        self
    }
    pub fn ate(&mut self, deslocamento: u32) -> &mut Self {
        self.itens.push(Item::Ate(deslocamento));
        self
    }
    pub fn palavra(&mut self, v: u32) -> &mut Self {
        self.itens.push(Item::Bytes(v.to_le_bytes().to_vec()));
        self
    }
    pub fn palavra_rotulo(&mut self, nome: &str) -> &mut Self {
        self.itens.push(Item::PalavraRotulo(nome.into()));
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.itens.push(Item::Bytes(b.to_vec()));
        self
    }

    // ---- aritmética ----
    pub fn add(&mut self, r: u8, s: u8, t: u8) -> &mut Self {
        self.pe(rrr(8, 0, r, s, t))
    }
    pub fn sub(&mut self, r: u8, s: u8, t: u8) -> &mut Self {
        self.pe(rrr(0xc, 0, r, s, t))
    }
    pub fn and(&mut self, r: u8, s: u8, t: u8) -> &mut Self {
        self.pe(rrr(1, 0, r, s, t))
    }
    pub fn or(&mut self, r: u8, s: u8, t: u8) -> &mut Self {
        self.pe(rrr(2, 0, r, s, t))
    }
    pub fn xor(&mut self, r: u8, s: u8, t: u8) -> &mut Self {
        self.pe(rrr(3, 0, r, s, t))
    }
    pub fn mov(&mut self, r: u8, s: u8) -> &mut Self {
        self.or(r, s, s)
    }
    /// `movi at, imm12` (imm de -2048 a 2047).
    pub fn movi(&mut self, t: u8, imm: i32) -> &mut Self {
        let i = (imm & 0xfff) as u32;
        self.pe(2
            | (u32::from(t) << 4)
            | (0xa << 12)
            | (((i >> 8) & 0xf) << 8)
            | ((i & 0xff) << 16))
    }
    pub fn addi(&mut self, t: u8, s: u8, imm: i32) -> &mut Self {
        self.pe(lsai(0xc, t, s, imm as u32))
    }
    pub fn slli(&mut self, r: u8, s: u8, sh: u32) -> &mut Self {
        let imm = 32 - sh;
        self.pe(rrr(1, (imm >> 4) & 1, r, s, (imm & 0xf) as u8))
    }
    pub fn srli(&mut self, r: u8, t: u8, sh: u8) -> &mut Self {
        self.pe(rrr(4, 1, r, sh, t))
    }

    // ---- memória ----
    pub fn l8ui(&mut self, t: u8, s: u8, off: u32) -> &mut Self {
        self.pe(lsai(0, t, s, off))
    }
    pub fn l32i(&mut self, t: u8, s: u8, off: u32) -> &mut Self {
        self.pe(lsai(2, t, s, off / 4))
    }
    pub fn s8i(&mut self, t: u8, s: u8, off: u32) -> &mut Self {
        self.pe(lsai(4, t, s, off))
    }
    pub fn s32i(&mut self, t: u8, s: u8, off: u32) -> &mut Self {
        self.pe(lsai(6, t, s, off / 4))
    }
    /// Carrega a palavra do rótulo (que precisa estar ANTES da instrução).
    pub fn l32r(&mut self, t: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::L32r(t, rotulo.into()));
        self
    }

    // ---- registradores especiais ----
    pub fn rsr(&mut self, sr: u32, t: u8) -> &mut Self {
        self.pe(0x03_0000 | (sr << 8) | (u32::from(t) << 4))
    }
    pub fn wsr(&mut self, sr: u32, t: u8) -> &mut Self {
        self.pe(0x13_0000 | (sr << 8) | (u32::from(t) << 4))
    }
    pub fn rsil(&mut self, t: u8, nivel: u32) -> &mut Self {
        self.pe(0x00_6000 | (nivel << 8) | (u32::from(t) << 4))
    }
    pub fn waiti(&mut self, nivel: u32) -> &mut Self {
        self.pe(0x00_7000 | (nivel << 8))
    }
    pub fn rfe(&mut self) -> &mut Self {
        self.pe(0x00_3000)
    }
    pub fn memw(&mut self) -> &mut Self {
        self.pe(0x00_20c0)
    }
    pub fn nop(&mut self) -> &mut Self {
        self.pe(0x00_20f0)
    }
    pub fn esync(&mut self) -> &mut Self {
        self.pe(0x00_2020)
    }

    // ---- controle de fluxo ----
    pub fn ret(&mut self) -> &mut Self {
        self.pe(0x00_0080)
    }
    pub fn callx0(&mut self, s: u8) -> &mut Self {
        self.pe(0x00_00c0 | (u32::from(s) << 8))
    }
    pub fn jx(&mut self, s: u8) -> &mut Self {
        self.pe(0x00_00a0 | (u32::from(s) << 8))
    }
    pub fn j(&mut self, rotulo: &str) -> &mut Self {
        self.itens.push(Item::J(rotulo.into()));
        self
    }
    pub fn call0(&mut self, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Call0(rotulo.into()));
        self
    }
    pub fn beqz(&mut self, s: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Bz(0x1, s, rotulo.into()));
        self
    }
    pub fn bnez(&mut self, s: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Bz(0x5, s, rotulo.into()));
        self
    }
    pub fn beq(&mut self, s: u8, t: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Br(0x1, s, t, rotulo.into()));
        self
    }
    pub fn bne(&mut self, s: u8, t: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Br(0x9, s, t, rotulo.into()));
        self
    }
    pub fn bltu(&mut self, s: u8, t: u8, rotulo: &str) -> &mut Self {
        self.itens.push(Item::Br(0x3, s, t, rotulo.into()));
        self
    }

    fn tamanho(item: &Item, pos: u32) -> u32 {
        match item {
            Item::Bytes(b) => b.len() as u32,
            Item::Alinhar(n) => (n - pos % n) % n,
            Item::Ate(a) => a.checked_sub(pos).expect("`ate` já passou do deslocamento"),
            Item::Rotulo(_) => 0,
            Item::PalavraRotulo(_) => 4,
            _ => 3,
        }
    }

    pub fn montar(&self) -> Programa {
        let mut rotulos = HashMap::new();
        let mut pos = 0u32;
        for it in &self.itens {
            if let Item::Rotulo(n) = it {
                assert!(
                    rotulos.insert(n.clone(), self.base + pos).is_none(),
                    "rótulo repetido {n}"
                );
            }
            pos += Self::tamanho(it, pos);
        }
        let alvo = |n: &String| {
            *rotulos
                .get(n)
                .unwrap_or_else(|| panic!("rótulo {n} não existe"))
        };
        let mut out: Vec<u8> = Vec::new();
        for it in &self.itens {
            let pc = self.base + out.len() as u32;
            let n = Self::tamanho(it, out.len() as u32) as usize;
            match it {
                Item::Bytes(b) => out.extend_from_slice(b),
                Item::Alinhar(_) | Item::Ate(_) => out.resize(out.len() + n, 0),
                Item::Rotulo(_) => {}
                Item::PalavraRotulo(r) => out.extend_from_slice(&alvo(r).to_le_bytes()),
                Item::J(r) => {
                    let d = alvo(r).wrapping_sub(pc + 4) as i32;
                    assert!((-(1 << 17)..(1 << 17)).contains(&d));
                    out.extend(tres(6 | (((d as u32) & 0x3_ffff) << 6)));
                }
                Item::Call0(r) => {
                    let t = alvo(r);
                    assert_eq!(t % 4, 0, "alvo de call0 precisa estar alinhado em 4");
                    let d = (t as i64 - ((pc & !3) + 4) as i64) / 4;
                    out.extend(tres(5 | (((d as u32) & 0x3_ffff) << 6)));
                }
                Item::Bz(t, s, r) => {
                    let d = alvo(r).wrapping_sub(pc + 4) as i32;
                    assert!((-2048..2048).contains(&d), "desvio longe demais");
                    out.extend(tres(
                        6 | (u32::from(*t) << 4)
                            | (u32::from(*s) << 8)
                            | (((d as u32) & 0xfff) << 12),
                    ));
                }
                Item::Br(rc, s, t, r) => {
                    let d = alvo(r).wrapping_sub(pc + 4) as i32;
                    assert!((-128..128).contains(&d), "desvio longe demais");
                    out.extend(tres(
                        7 | (u32::from(*t) << 4)
                            | (u32::from(*s) << 8)
                            | (u32::from(*rc) << 12)
                            | (((d as u32) & 0xff) << 16),
                    ));
                }
                Item::L32r(t, r) => {
                    let a = alvo(r);
                    let base = (pc + 3) & !3;
                    assert!(
                        a < base && a % 4 == 0,
                        "l32r: literal precisa vir antes e alinhado"
                    );
                    let d = ((a as i64 - base as i64) / 4) as u32 & 0xffff;
                    out.extend(tres(1 | (u32::from(*t) << 4) | (d << 8)));
                }
            }
        }
        Programa {
            base: self.base,
            bytes: out,
            rotulos,
        }
    }
}
