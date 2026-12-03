//! Conjunto de instruções do AVR (núcleos ATmega328P e ATmega2560): decodificação, flags e ciclos.
//!
//! Portado de `instruction.ts` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES). Mudanças:
//! decodificação por `match` em Rust; ciclos conforme a tabela do datasheet (CBI e SBI gastam 2,
//! LD/ST/LDS/STS/PUSH/POP gastam 2, LPM gasta 3, interrupção gasta 4); flags de FMUL/FMULS/FMULSU
//! corrigidas; SLEEP, BREAK e WDR tratados; PC de 22 bits do ATmega2560 (3 bytes na pilha, EIJMP,
//! EICALL e ELPM com EIND/RAMPZ, um ciclo a mais em CALL/RCALL/ICALL/RET/RETI); opcodes que o chip
//! não tem (no ATmega328P: EIJMP, EICALL, ELPM; em ambos: LAC, LAS, LAT, XCH, SPM) executam como
//! NOP e são contados em `instrucoes_desconhecidas`.

use crate::mcu::McuAvr;
use crate::regs::*;

#[inline(always)]
fn bit(v: u8, n: u8) -> u8 {
    (v >> n) & 1
}

impl McuAvr {
    #[inline(always)]
    fn reg(&self, i: usize) -> u8 {
        self.dados[i]
    }

    #[inline(always)]
    fn par(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.dados[i], self.dados[i + 1]])
    }

    #[inline(always)]
    fn definir_par(&mut self, i: usize, v: u16) {
        self.dados[i] = v as u8;
        self.dados[i + 1] = (v >> 8) as u8;
    }

    /// Flags H, V, N, S, Z, C de uma soma `res = d + r (+ c)`.
    #[inline(always)]
    fn flags_soma(&mut self, d: u8, r: u8, res: u8) {
        let acarretos = (d & r) | (r & !res) | (!res & d);
        let vv = ((d & r & !res) | (!d & !r & res)) >> 7;
        let n = res >> 7;
        let z = (res == 0) as u8;
        let manter = self.dados[SREG] & 0xC0;
        self.dados[SREG] = manter
            | (acarretos >> 7)
            | (z << 1)
            | (n << 2)
            | (vv << 3)
            | ((n ^ vv) << 4)
            | (bit(acarretos, 3) << 5);
    }

    /// Flags de uma subtração `res = d - r (- c)`. `com_carry` mantém Z (SBC, SBCI, CPC).
    #[inline(always)]
    fn flags_sub(&mut self, d: u8, r: u8, res: u8, com_carry: bool) {
        let emprestimos = (!d & r) | (r & res) | (res & !d);
        let vv = ((d & !r & !res) | (!d & r & res)) >> 7;
        let n = res >> 7;
        let mut z = (res == 0) as u8;
        if com_carry {
            z &= bit(self.dados[SREG], 1);
        }
        let manter = self.dados[SREG] & 0xC0;
        self.dados[SREG] = manter
            | (emprestimos >> 7)
            | (z << 1)
            | (n << 2)
            | (vv << 3)
            | ((n ^ vv) << 4)
            | (bit(emprestimos, 3) << 5);
    }

    /// Flags das operações lógicas: V = 0, S = N, Z; mantém C, H, T, I.
    #[inline(always)]
    fn flags_logica(&mut self, res: u8) {
        let n = res >> 7;
        let z = (res == 0) as u8;
        self.dados[SREG] = (self.dados[SREG] & 0xE1) | (z << 1) | (n << 2) | (n << 4);
    }

    /// Flags de LSR/ASR/ROR: `res` é o resultado, `c` o bit que saiu, `n` o novo bit 7.
    #[inline(always)]
    fn flags_desloc(&mut self, res: u8, c: u8) {
        let n = res >> 7;
        let z = (res == 0) as u8;
        let vv = n ^ c;
        self.dados[SREG] =
            (self.dados[SREG] & 0xE0) | c | (z << 1) | (n << 2) | (vv << 3) | ((n ^ vv) << 4);
    }

    /// A instrução em `pc + 1` ocupa duas palavras (JMP, CALL, LDS, STS)?
    #[inline(always)]
    fn proxima_tem_duas_palavras(&self, pc: u32) -> bool {
        let op = self.flash[((pc + 1) & self.mascara_pc) as usize];
        (op & 0xFE0E) == 0x940C
            || (op & 0xFE0E) == 0x940E
            || (op & 0xFE0F) == 0x9000
            || (op & 0xFE0F) == 0x9200
    }

    /// Salto condicional de "pular a próxima": devolve ciclos extras e novo pc.
    #[inline(always)]
    fn pular(&mut self, pc: u32, ciclos: &mut u32, prox: &mut u32) {
        let duas = self.proxima_tem_duas_palavras(pc);
        let n = if duas { 2 } else { 1 };
        *ciclos += n;
        *prox = (pc + 1 + n) & self.mascara_pc;
    }

    fn ler_flash_byte(&self, addr: u32) -> u8 {
        let w = self.flash[((addr >> 1) & self.mascara_pc) as usize];
        if addr & 1 == 0 {
            w as u8
        } else {
            (w >> 8) as u8
        }
    }

    /// Executa a instrução em `pc` e avança o relógio.
    pub(crate) fn executar_instrucao(&mut self) {
        let pc = self.pc;
        let op = self.flash[(pc & self.mascara_pc) as usize];
        let mut prox = (pc + 1) & self.mascara_pc;
        let mut ciclos: u32 = 1;
        let d = ((op >> 4) & 0x1F) as usize;
        let r = ((op & 0xF) | ((op >> 5) & 0x10)) as usize;
        let k8 = (((op >> 4) & 0xF0) | (op & 0xF)) as u8;
        let d16 = (((op >> 4) & 0xF) + 16) as usize;
        self.desloc_leitura = 0;
        self.desloc_escrita = 1;

        match op >> 12 {
            0x0 => match (op >> 10) & 3 {
                0 => match (op >> 8) & 3 {
                    0 => {
                        if op != 0 {
                            self.desconhecidas += 1;
                        }
                    }
                    1 => {
                        // MOVW
                        let dd = (((op >> 4) & 0xF) * 2) as usize;
                        let rr = ((op & 0xF) * 2) as usize;
                        self.dados[dd] = self.dados[rr];
                        self.dados[dd + 1] = self.dados[rr + 1];
                    }
                    2 => {
                        // MULS
                        let a = self.dados[d16] as i8 as i16;
                        let b = self.dados[((op & 0xF) + 16) as usize] as i8 as i16;
                        self.multiplicar((a * b) as u16, false);
                        ciclos = 2;
                    }
                    _ => {
                        // MULSU, FMUL, FMULS, FMULSU
                        let a = (((op >> 4) & 7) + 16) as usize;
                        let b = ((op & 7) + 16) as usize;
                        let (a, b) = (self.dados[a], self.dados[b]);
                        match ((op >> 7) & 1, (op >> 3) & 1) {
                            (0, 0) => self.multiplicar((a as i8 as i16 * b as i16) as u16, false),
                            (0, 1) => self.multiplicar(a as u16 * b as u16, true),
                            (1, 0) => {
                                self.multiplicar((a as i8 as i16 * b as i8 as i16) as u16, true)
                            }
                            _ => self.multiplicar((a as i8 as i16 * b as i16) as u16, true),
                        }
                        ciclos = 2;
                    }
                },
                1 => {
                    // CPC
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    let c = self.dados[SREG] & 1;
                    let res = dv.wrapping_sub(rv).wrapping_sub(c);
                    self.flags_sub(dv, rv, res, true);
                }
                2 => {
                    // SBC
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    let c = self.dados[SREG] & 1;
                    let res = dv.wrapping_sub(rv).wrapping_sub(c);
                    self.dados[d] = res;
                    self.flags_sub(dv, rv, res, true);
                }
                _ => {
                    // ADD
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    let res = dv.wrapping_add(rv);
                    self.dados[d] = res;
                    self.flags_soma(dv, rv, res);
                }
            },
            0x1 => match (op >> 10) & 3 {
                0 => {
                    // CPSE
                    if self.reg(d) == self.reg(r) {
                        self.pular(pc, &mut ciclos, &mut prox);
                    }
                }
                1 => {
                    // CP
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    self.flags_sub(dv, rv, dv.wrapping_sub(rv), false);
                }
                2 => {
                    // SUB
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    let res = dv.wrapping_sub(rv);
                    self.dados[d] = res;
                    self.flags_sub(dv, rv, res, false);
                }
                _ => {
                    // ADC
                    let (dv, rv) = (self.reg(d), self.reg(r));
                    let c = self.dados[SREG] & 1;
                    let res = dv.wrapping_add(rv).wrapping_add(c);
                    self.dados[d] = res;
                    self.flags_soma(dv, rv, res);
                }
            },
            0x2 => {
                let (dv, rv) = (self.reg(d), self.reg(r));
                match (op >> 10) & 3 {
                    0 => {
                        let res = dv & rv;
                        self.dados[d] = res;
                        self.flags_logica(res);
                    }
                    1 => {
                        let res = dv ^ rv;
                        self.dados[d] = res;
                        self.flags_logica(res);
                    }
                    2 => {
                        let res = dv | rv;
                        self.dados[d] = res;
                        self.flags_logica(res);
                    }
                    _ => self.dados[d] = rv, // MOV
                }
            }
            0x3 => {
                // CPI
                let dv = self.reg(d16);
                self.flags_sub(dv, k8, dv.wrapping_sub(k8), false);
            }
            0x4 => {
                // SBCI
                let dv = self.reg(d16);
                let c = self.dados[SREG] & 1;
                let res = dv.wrapping_sub(k8).wrapping_sub(c);
                self.dados[d16] = res;
                self.flags_sub(dv, k8, res, true);
            }
            0x5 => {
                // SUBI
                let dv = self.reg(d16);
                let res = dv.wrapping_sub(k8);
                self.dados[d16] = res;
                self.flags_sub(dv, k8, res, false);
            }
            0x6 => {
                // ORI / SBR
                let res = self.reg(d16) | k8;
                self.dados[d16] = res;
                self.flags_logica(res);
            }
            0x7 => {
                // ANDI / CBR
                let res = self.reg(d16) & k8;
                self.dados[d16] = res;
                self.flags_logica(res);
            }
            0x8 | 0xA => {
                // LDD/STD com Y ou Z (q = 0 é LD/ST simples)
                let q = (op & 7) | ((op >> 7) & 0x18) | ((op >> 8) & 0x20);
                let base = if op & 8 != 0 { 28 } else { 30 };
                let addr = self.par(base).wrapping_add(q);
                ciclos = 2;
                if op & 0x200 != 0 {
                    self.desloc_escrita = 2;
                    let v = self.reg(d);
                    let c = self.ciclo_escrita();
                    let _ = c;
                    self.escrever_dados(addr, v, 0xFF);
                } else {
                    self.desloc_leitura = 1;
                    let v = self.ler_dados(addr);
                    self.dados[d] = v;
                }
            }
            0x9 => self.grupo9(op, pc, d, &mut prox, &mut ciclos),
            0xB => {
                let a = ((op & 0xF) | ((op >> 5) & 0x30)) + 0x20;
                if op & 0x800 == 0 {
                    // IN
                    let v = self.ler_dados(a);
                    self.dados[d] = v;
                } else {
                    // OUT
                    let v = self.reg(d);
                    self.escrever_dados(a, v, 0xFF);
                }
            }
            0xC => {
                // RJMP
                let k = (((op as i16) << 4) >> 4) as i32;
                prox = ((pc as i32 + 1 + k) as u32) & self.mascara_pc;
                ciclos = 2;
            }
            0xD => {
                // RCALL
                let k = (((op as i16) << 4) >> 4) as i32;
                self.empilhar_pc(prox);
                prox = ((pc as i32 + 1 + k) as u32) & self.mascara_pc;
                ciclos = 3 + self.pc22 as u32;
            }
            0xE => self.dados[d16] = k8, // LDI
            _ => {
                // 0xF: BRBS, BRBC, BLD, BST, SBRC, SBRS
                match (op >> 10) & 3 {
                    0 | 1 => {
                        let k = ((((op as i16) << 6) >> 9) as i32) + 1;
                        let setado = self.dados[SREG] & (1 << (op & 7)) != 0;
                        let quer_setado = op & 0x400 == 0; // BRBS
                        if setado == quer_setado {
                            prox = ((pc as i32 + k) as u32) & self.mascara_pc;
                            ciclos = 2;
                        }
                    }
                    _ => {
                        let b = (op & 7) as u8;
                        match (op >> 9) & 3 {
                            0 => {
                                // BLD
                                let t = bit(self.dados[SREG], 6);
                                self.dados[d] = (self.dados[d] & !(1 << b)) | (t << b);
                            }
                            1 => {
                                // BST
                                let t = bit(self.dados[d], b);
                                self.dados[SREG] = (self.dados[SREG] & !FLAG_T) | (t << 6);
                            }
                            2 => {
                                // SBRC
                                if bit(self.dados[d], b) == 0 {
                                    self.pular(pc, &mut ciclos, &mut prox);
                                }
                            }
                            _ => {
                                // SBRS
                                if bit(self.dados[d], b) != 0 {
                                    self.pular(pc, &mut ciclos, &mut prox);
                                }
                            }
                        }
                    }
                }
            }
        }

        self.pc = prox;
        self.ciclos += ciclos as u64 + self.ciclos_extras as u64;
        self.ciclos_extras = 0;
        self.instrucoes += 1;
    }

    /// Resultado de MUL*/FMUL*: vai para R1:R0; C = bit 15, Z = resultado zero.
    #[inline(always)]
    fn multiplicar(&mut self, produto: u16, fracionario: bool) {
        let c = (produto >> 15) as u8;
        let res = if fracionario { produto << 1 } else { produto };
        self.definir_par(0, res);
        self.dados[SREG] = (self.dados[SREG] & 0xFC) | c | (((res == 0) as u8) << 1);
    }

    fn grupo9(&mut self, op: u16, pc: u32, d: usize, prox: &mut u32, ciclos: &mut u32) {
        let mascara_pc = self.mascara_pc;
        let extra = self.pc22 as u32;
        match op >> 8 {
            0x90..=0x93 => {
                let armazena = op & 0x200 != 0;
                let sub = op & 0xF;
                *ciclos = 2;
                // Endereço efetivo e pós/pré-ajuste do ponteiro.
                let (ponteiro, ajuste): (usize, i32) = match sub {
                    0x0 => (0, 0), // LDS/STS (tratado abaixo)
                    0x1 => (30, 1),
                    0x2 => (30, -1),
                    0x9 => (28, 1),
                    0xA => (28, -1),
                    0xC => (26, 0),
                    0xD => (26, 1),
                    0xE => (26, -1),
                    _ => (0, 0),
                };
                match sub {
                    0x0 => {
                        let k = self.flash[((pc + 1) & mascara_pc) as usize];
                        *prox = (pc + 2) & mascara_pc;
                        if armazena {
                            self.desloc_escrita = 2;
                            let v = self.dados[d];
                            self.escrever_dados(k, v, 0xFF);
                        } else {
                            self.desloc_leitura = 1;
                            let v = self.ler_dados(k);
                            self.dados[d] = v;
                        }
                    }
                    0x1 | 0x2 | 0x9 | 0xA | 0xC | 0xD | 0xE => {
                        let p = self.par(ponteiro);
                        let addr = if ajuste < 0 { p.wrapping_sub(1) } else { p };
                        if ajuste != 0 {
                            let novo = if ajuste < 0 { addr } else { p.wrapping_add(1) };
                            if armazena {
                                // ST X+ com Rd = X é indefinido no hardware; usamos o valor antes do ajuste.
                                let v = self.dados[d];
                                self.definir_par(ponteiro, novo);
                                self.desloc_escrita = 2;
                                self.escrever_dados(addr, v, 0xFF);
                            } else {
                                self.desloc_leitura = 1;
                                let v = self.ler_dados(addr);
                                self.definir_par(ponteiro, novo);
                                self.dados[d] = v;
                            }
                        } else if armazena {
                            self.desloc_escrita = 2;
                            let v = self.dados[d];
                            self.escrever_dados(addr, v, 0xFF);
                        } else {
                            self.desloc_leitura = 1;
                            let v = self.ler_dados(addr);
                            self.dados[d] = v;
                        }
                    }
                    0x4 | 0x5 if !armazena => {
                        // LPM Rd,Z e LPM Rd,Z+
                        let z = self.par(30);
                        self.dados[d] = self.ler_flash_byte(z as u32);
                        if sub == 5 {
                            self.definir_par(30, z.wrapping_add(1));
                        }
                        *ciclos = 3;
                    }
                    0x6 | 0x7 if !armazena && self.pc22 => {
                        // ELPM Rd,Z e ELPM Rd,Z+ (RAMPZ:Z)
                        let z = ((self.dados[RAMPZ] as u32) << 16) | self.par(30) as u32;
                        self.dados[d] = self.ler_flash_byte(z);
                        if sub == 7 {
                            let n = z.wrapping_add(1);
                            self.definir_par(30, n as u16);
                            self.dados[RAMPZ] = (n >> 16) as u8;
                        }
                        *ciclos = 3;
                    }
                    0xF => {
                        if armazena {
                            // PUSH
                            let sp = self.sp();
                            let v = self.dados[d];
                            self.escrever_pilha(sp, v);
                            self.definir_sp(sp.wrapping_sub(1));
                        } else {
                            // POP
                            let sp = self.sp().wrapping_add(1);
                            self.definir_sp(sp);
                            self.dados[d] = self.ler_pilha(sp);
                        }
                    }
                    _ => {
                        // LAC, LAS, LAT, XCH, ELPM (inexistentes no ATmega328P)
                        self.desconhecidas += 1;
                        *ciclos = 1;
                    }
                }
            }
            0x94 | 0x95 => {
                if op & 0x0E >= 0x0C && op & 0xFE0C == 0x940C {
                    // JMP e CALL (endereço de 22 bits: 6 bits altos no opcode)
                    let alto = (((op >> 3) & 0x3E) | (op & 1)) as u32;
                    let k = ((alto << 16) | self.flash[((pc + 1) & mascara_pc) as usize] as u32)
                        & mascara_pc;
                    if op & 0x2 != 0 {
                        self.empilhar_pc((pc + 2) & mascara_pc);
                        *ciclos = 4 + extra;
                    } else {
                        *ciclos = 3;
                    }
                    *prox = k;
                    return;
                }
                match op & 0x0F {
                    0x0 if op & 0x0200 == 0 => {
                        // COM
                        let res = !self.dados[d];
                        self.dados[d] = res;
                        self.flags_logica(res);
                        self.dados[SREG] |= FLAG_C;
                    }
                    0x1 if op & 0x0200 == 0 => {
                        // NEG
                        let dv = self.dados[d];
                        let res = 0u8.wrapping_sub(dv);
                        self.dados[d] = res;
                        let n = res >> 7;
                        let vv = (res == 0x80) as u8;
                        let c = (res != 0) as u8;
                        let h = bit(res, 3) | bit(dv, 3);
                        self.dados[SREG] = (self.dados[SREG] & 0xC0)
                            | c
                            | (((res == 0) as u8) << 1)
                            | (n << 2)
                            | (vv << 3)
                            | ((n ^ vv) << 4)
                            | (h << 5);
                    }
                    0x2 if op & 0x0200 == 0 => {
                        let v = self.dados[d];
                        self.dados[d] = v.rotate_left(4); // SWAP
                    }
                    0x3 if op & 0x0200 == 0 => {
                        // INC
                        let dv = self.dados[d];
                        let res = dv.wrapping_add(1);
                        self.dados[d] = res;
                        let n = res >> 7;
                        let vv = (dv == 0x7F) as u8;
                        self.dados[SREG] = (self.dados[SREG] & 0xE1)
                            | (((res == 0) as u8) << 1)
                            | (n << 2)
                            | (vv << 3)
                            | ((n ^ vv) << 4);
                    }
                    0x5 if op & 0x0200 == 0 => {
                        // ASR
                        let dv = self.dados[d];
                        let res = (dv >> 1) | (dv & 0x80);
                        self.dados[d] = res;
                        self.flags_desloc(res, dv & 1);
                    }
                    0x6 if op & 0x0200 == 0 => {
                        // LSR
                        let dv = self.dados[d];
                        let res = dv >> 1;
                        self.dados[d] = res;
                        self.flags_desloc(res, dv & 1);
                    }
                    0x7 if op & 0x0200 == 0 => {
                        // ROR
                        let dv = self.dados[d];
                        let res = (dv >> 1) | ((self.dados[SREG] & 1) << 7);
                        self.dados[d] = res;
                        self.flags_desloc(res, dv & 1);
                    }
                    0xA if op & 0x0200 == 0 => {
                        // DEC
                        let dv = self.dados[d];
                        let res = dv.wrapping_sub(1);
                        self.dados[d] = res;
                        let n = res >> 7;
                        let vv = (dv == 0x80) as u8;
                        self.dados[SREG] = (self.dados[SREG] & 0xE1)
                            | (((res == 0) as u8) << 1)
                            | (n << 2)
                            | (vv << 3)
                            | ((n ^ vv) << 4);
                    }
                    0x8 => match op {
                        0x9508 => {
                            // RET
                            *prox = self.desempilhar_pc();
                            *ciclos = 4 + extra;
                        }
                        0x9518 => {
                            // RETI
                            *prox = self.desempilhar_pc();
                            self.dados[SREG] |= FLAG_I;
                            self.irq_adiada = true;
                            self.irq_suja = true;
                            *ciclos = 4 + extra;
                        }
                        0x9588 => self.dormir(), // SLEEP
                        0x9598 => {}             // BREAK
                        0x95A8 => {
                            // WDR
                            let c = self.ciclos;
                            self.wdt_reiniciar_contagem(c);
                        }
                        0x95C8 => {
                            // LPM (R0 <- flash[Z])
                            let z = self.par(30);
                            self.dados[0] = self.ler_flash_byte(z as u32);
                            *ciclos = 3;
                        }
                        0x95D8 if self.pc22 => {
                            // ELPM (R0 <- flash[RAMPZ:Z])
                            let z = ((self.dados[RAMPZ] as u32) << 16) | self.par(30) as u32;
                            self.dados[0] = self.ler_flash_byte(z);
                            *ciclos = 3;
                        }
                        0x95E8 | 0x95F8 | 0x95D8 => self.desconhecidas += 1, // SPM, ELPM
                        _ => {
                            if op & 0xFF8F == 0x9408 {
                                // BSET s (SEI = 0x9478)
                                let s = (op >> 4) & 7;
                                self.dados[SREG] |= 1 << s;
                                if s == 7 {
                                    self.irq_adiada = true;
                                    self.irq_suja = true;
                                }
                            } else if op & 0xFF8F == 0x9488 {
                                // BCLR s (CLI = 0x94F8)
                                let s = (op >> 4) & 7;
                                self.dados[SREG] &= !(1 << s);
                            } else {
                                self.desconhecidas += 1;
                            }
                        }
                    },
                    0x9 => match op {
                        0x9409 => {
                            // IJMP
                            *prox = self.par(30) as u32 & mascara_pc;
                            *ciclos = 2;
                        }
                        0x9509 => {
                            // ICALL
                            self.empilhar_pc(*prox);
                            *prox = self.par(30) as u32 & mascara_pc;
                            *ciclos = 3 + extra;
                        }
                        0x9419 if self.pc22 => {
                            // EIJMP
                            *prox = (((self.dados[EIND] as u32) << 16) | self.par(30) as u32)
                                & mascara_pc;
                            *ciclos = 2;
                        }
                        0x9519 if self.pc22 => {
                            // EICALL
                            self.empilhar_pc(*prox);
                            *prox = (((self.dados[EIND] as u32) << 16) | self.par(30) as u32)
                                & mascara_pc;
                            *ciclos = 4;
                        }
                        _ => self.desconhecidas += 1, // EIJMP, EICALL no ATmega328P
                    },
                    _ => self.desconhecidas += 1,
                }
            }
            0x96 | 0x97 => {
                // ADIW / SBIW
                let rd = 24 + 2 * ((op >> 4) & 3) as usize;
                let k = (op & 0xF) | ((op >> 2) & 0x30);
                let v = self.par(rd);
                let manter = self.dados[SREG] & 0xE0;
                let alto = (v >> 15) as u8;
                let (res, c, vv);
                if op & 0x100 == 0 {
                    res = v.wrapping_add(k);
                    let r15 = (res >> 15) as u8;
                    vv = (1 - alto) & r15;
                    c = (1 - r15) & alto;
                } else {
                    res = v.wrapping_sub(k);
                    let r15 = (res >> 15) as u8;
                    vv = alto & (1 - r15);
                    c = r15 & (1 - alto);
                }
                self.definir_par(rd, res);
                let n = (res >> 15) as u8;
                self.dados[SREG] =
                    manter | c | (((res == 0) as u8) << 1) | (n << 2) | (vv << 3) | ((n ^ vv) << 4);
                *ciclos = 2;
            }
            0x98..=0x9B => {
                // CBI, SBIC, SBI, SBIS
                let a = ((op >> 3) & 0x1F) + 0x20;
                let b = (op & 7) as u8;
                let mascara = 1u8 << b;
                match (op >> 8) & 3 {
                    0 => {
                        // CBI (nos registradores "escrever 1 para agir" não escreve nada)
                        if !self.eh_w1(a) {
                            self.desloc_leitura = 0;
                            self.desloc_escrita = 2;
                            let v = self.ler_dados(a) & !mascara;
                            self.escrever_dados(a, v, mascara);
                        }
                        *ciclos = 2;
                    }
                    2 => {
                        // SBI
                        self.desloc_leitura = 0;
                        self.desloc_escrita = 2;
                        let v = if self.eh_w1(a) {
                            mascara
                        } else {
                            self.ler_dados(a) | mascara
                        };
                        self.escrever_dados(a, v, mascara);
                        *ciclos = 2;
                    }
                    t => {
                        // SBIC (t = 1) e SBIS (t = 3)
                        let v = self.ler_dados(a);
                        let setado = v & mascara != 0;
                        if setado == (t == 3) {
                            self.pular(pc, ciclos, prox);
                        }
                    }
                }
            }
            _ => {
                // 0x9C..=0x9F: MUL
                let (dv, rv) = (
                    self.dados[d],
                    self.dados[((op & 0xF) | ((op >> 5) & 0x10)) as usize],
                );
                self.multiplicar(dv as u16 * rv as u16, false);
                *ciclos = 2;
            }
        }
    }
}
