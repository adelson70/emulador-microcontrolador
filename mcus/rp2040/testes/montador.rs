//! Montador mínimo de Thumb (ARMv6-M) para os testes: escrito do zero, sem código de terceiros.
//! Monta instruções 16 bits (e `BL`), rótulos, dados e uma tabela de literais no fim.
#![allow(dead_code)]

use std::collections::HashMap;

enum Pos {
    Codigo(usize),
    Dados(usize),
}

enum Ajuste {
    /// B incondicional (11 bits).
    B(usize, String),
    /// B condicional (8 bits).
    Bcc(usize, String),
    /// BL (dois halfwords a partir de `usize`).
    Bl(usize, String),
    /// ADR: `ADD Rd, PC, #imm`.
    Adr(usize, String),
    /// LDR literal: índice da instrução e índice do literal.
    Lit(usize, usize),
}

#[derive(Default)]
pub struct Montador {
    cod: Vec<u16>,
    rot: HashMap<String, Pos>,
    ajustes: Vec<Ajuste>,
    dados: Vec<u8>,
    literais: Vec<u32>,
}

pub struct Montado {
    pub bytes: Vec<u8>,
    base: u32,
    enderecos: HashMap<String, u32>,
}

impl Montado {
    pub fn endereco(&self, rotulo: &str) -> u32 {
        self.enderecos[rotulo]
    }
    pub fn base(&self) -> u32 {
        self.base
    }
}

impl Montador {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn emit(&mut self, op: u16) -> &mut Self {
        self.cod.push(op);
        self
    }

    pub fn rotulo(&mut self, nome: &str) -> &mut Self {
        self.rot.insert(nome.into(), Pos::Codigo(self.cod.len()));
        self
    }

    /// Dados com rótulo, colocados depois do código (alinhados em 4).
    pub fn dados(&mut self, nome: &str, bytes: &[u8]) -> &mut Self {
        while !self.dados.len().is_multiple_of(4) {
            self.dados.push(0);
        }
        self.rot.insert(nome.into(), Pos::Dados(self.dados.len()));
        self.dados.extend_from_slice(bytes);
        self
    }

    // ------------------------------------------------------------ instruções

    pub fn movs(&mut self, rd: u16, imm: u16) -> &mut Self {
        self.emit(0x2000 | rd << 8 | imm)
    }
    pub fn cmp_i(&mut self, rn: u16, imm: u16) -> &mut Self {
        self.emit(0x2800 | rn << 8 | imm)
    }
    pub fn adds_i(&mut self, rdn: u16, imm: u16) -> &mut Self {
        self.emit(0x3000 | rdn << 8 | imm)
    }
    pub fn subs_i(&mut self, rdn: u16, imm: u16) -> &mut Self {
        self.emit(0x3800 | rdn << 8 | imm)
    }
    pub fn lsls_i(&mut self, rd: u16, rm: u16, imm: u16) -> &mut Self {
        self.emit(imm << 6 | rm << 3 | rd)
    }
    pub fn ldr_i(&mut self, rt: u16, rn: u16, palavras: u16) -> &mut Self {
        self.emit(0x6800 | palavras << 6 | rn << 3 | rt)
    }
    pub fn str_i(&mut self, rt: u16, rn: u16, palavras: u16) -> &mut Self {
        self.emit(0x6000 | palavras << 6 | rn << 3 | rt)
    }
    pub fn ldrb_i(&mut self, rt: u16, rn: u16, imm: u16) -> &mut Self {
        self.emit(0x7800 | imm << 6 | rn << 3 | rt)
    }
    pub fn ldr_r(&mut self, rt: u16, rn: u16, rm: u16) -> &mut Self {
        self.emit(0x5800 | rm << 6 | rn << 3 | rt)
    }
    /// `TST Rn, Rm`.
    pub fn tst(&mut self, rn: u16, rm: u16) -> &mut Self {
        self.emit(0x4200 | rm << 3 | rn)
    }
    pub fn mov_r(&mut self, rd: u16, rm: u16) -> &mut Self {
        self.emit(0x4600 | (rd & 8) << 4 | rm << 3 | (rd & 7))
    }
    pub fn bx(&mut self, rm: u16) -> &mut Self {
        self.emit(0x4700 | rm << 3)
    }
    pub fn bkpt(&mut self, n: u16) -> &mut Self {
        self.emit(0xbe00 | n)
    }
    pub fn nop(&mut self) -> &mut Self {
        self.emit(0xbf00)
    }
    pub fn wfi(&mut self) -> &mut Self {
        self.emit(0xbf30)
    }
    pub fn cpsie(&mut self) -> &mut Self {
        self.emit(0xb662)
    }
    pub fn cpsid(&mut self) -> &mut Self {
        self.emit(0xb672)
    }
    pub fn push(&mut self, lista: u16, lr: bool) -> &mut Self {
        self.emit(0xb400 | u16::from(lr) << 8 | lista)
    }
    pub fn pop(&mut self, lista: u16, pc: bool) -> &mut Self {
        self.emit(0xbc00 | u16::from(pc) << 8 | lista)
    }

    /// `LDR Rt, =valor` (literal no fim do código).
    pub fn ldr_lit(&mut self, rt: u16, valor: u32) -> &mut Self {
        let idx = self.literais.len();
        self.literais.push(valor);
        self.ajustes.push(Ajuste::Lit(self.cod.len(), idx));
        self.emit(0x4800 | rt << 8)
    }

    pub fn b(&mut self, rotulo: &str) -> &mut Self {
        self.ajustes.push(Ajuste::B(self.cod.len(), rotulo.into()));
        self.emit(0xe000)
    }
    /// `B<cond>`: 0 EQ, 1 NE, 2 CS, 3 CC, 4 MI, 5 PL, 6 VS, 7 VC, 8 HI, 9 LS, 10 GE, 11 LT,
    /// 12 GT, 13 LE.
    pub fn bcc(&mut self, cond: u16, rotulo: &str) -> &mut Self {
        self.ajustes
            .push(Ajuste::Bcc(self.cod.len(), rotulo.into()));
        self.emit(0xd000 | cond << 8)
    }
    pub fn bl(&mut self, rotulo: &str) -> &mut Self {
        self.ajustes.push(Ajuste::Bl(self.cod.len(), rotulo.into()));
        self.emit(0xf000).emit(0xf800)
    }
    pub fn adr(&mut self, rd: u16, rotulo: &str) -> &mut Self {
        self.ajustes
            .push(Ajuste::Adr(self.cod.len(), rotulo.into()));
        self.emit(0xa000 | rd << 8)
    }

    // ----------------------------------------------------------------- final

    /// Resolve rótulos e literais. `base` é o endereço do primeiro halfword.
    pub fn montar(&self, base: u32) -> Montado {
        let tam_cod = self.cod.len() * 2;
        let ini_dados = (base as usize + tam_cod).next_multiple_of(4) - base as usize;
        let ini_lit = (ini_dados + self.dados.len()).next_multiple_of(4);
        let mut enderecos = HashMap::new();
        for (n, p) in &self.rot {
            let off = match p {
                Pos::Codigo(i) => i * 2,
                Pos::Dados(d) => ini_dados + d,
            };
            enderecos.insert(n.clone(), base + off as u32);
        }
        let mut cod = self.cod.clone();
        let achar = |n: &str| {
            *enderecos
                .get(n)
                .unwrap_or_else(|| panic!("rótulo {n} não existe"))
        };
        for a in &self.ajustes {
            match a {
                Ajuste::B(i, n) => {
                    let de = base + (*i as u32) * 2 + 4;
                    let d = (achar(n) as i64 - i64::from(de)) / 2;
                    assert!((-1024..1024).contains(&d), "B longe demais");
                    cod[*i] |= (d as u16) & 0x7ff;
                }
                Ajuste::Bcc(i, n) => {
                    let de = base + (*i as u32) * 2 + 4;
                    let d = (achar(n) as i64 - i64::from(de)) / 2;
                    assert!((-128..128).contains(&d), "Bcc longe demais");
                    cod[*i] |= (d as u16) & 0xff;
                }
                Ajuste::Bl(i, n) => {
                    let de = base + (*i as u32) * 2 + 4;
                    let off = (achar(n) as i64 - i64::from(de)) as i32;
                    let s = ((off >> 24) & 1) as u16;
                    let i1 = ((off >> 23) & 1) as u16;
                    let i2 = ((off >> 22) & 1) as u16;
                    let j1 = (!(i1 ^ s)) & 1;
                    let j2 = (!(i2 ^ s)) & 1;
                    cod[*i] = 0xf000 | s << 10 | ((off >> 12) & 0x3ff) as u16;
                    cod[*i + 1] = 0xd000 | j1 << 13 | j2 << 11 | ((off >> 1) & 0x7ff) as u16;
                }
                Ajuste::Adr(i, n) => {
                    let de = (base + (*i as u32) * 2 + 4) & !3;
                    let alvo = achar(n);
                    assert!(
                        alvo >= de && alvo % 4 == 0,
                        "ADR precisa de alvo alinhado à frente"
                    );
                    cod[*i] |= ((alvo - de) / 4) as u16;
                }
                Ajuste::Lit(i, k) => {
                    let de = (base + (*i as u32) * 2 + 4) & !3;
                    let alvo = base + (ini_lit + k * 4) as u32;
                    assert!(alvo >= de && (alvo - de) / 4 < 256, "literal longe demais");
                    cod[*i] |= ((alvo - de) / 4) as u16;
                }
            }
        }
        let mut bytes = Vec::new();
        for h in cod {
            bytes.extend_from_slice(&h.to_le_bytes());
        }
        bytes.resize(ini_dados, 0);
        bytes.extend_from_slice(&self.dados);
        bytes.resize(ini_lit, 0);
        for l in &self.literais {
            bytes.extend_from_slice(&l.to_le_bytes());
        }
        Montado {
            bytes,
            base,
            enderecos,
        }
    }
}
