//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/cortex-m0-core.ts`.
//! Copyright (c) 2021 Uri Shaked.
//!
//! Núcleo Cortex-M0+ (ARMv6-M): conjunto Thumb completo, exceções, NVIC e PRIMASK.
//!
//! Diferenças em relação ao rp2040js: o decodificador é uma tabela por prefixo (não uma cadeia
//! de `if`), acesso desalinhado e instrução indefinida geram HardFault, `BKPT` para a execução
//! e os ciclos seguem a tabela do Cortex-M0+ (aproximada).

use crate::barramento::{Barramento, MotivoParada};
use crate::nvic::{
    EXC_HARDFAULT, EXC_NMI, EXC_PENDSV, EXC_SVCALL, EXC_SYSTICK, PRIORIDADE_MAIS_BAIXA,
};

/// Falha detectada durante uma instrução: vira HardFault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falha {
    Desalinhado(u32),
    Indefinida(u32),
}

const SP: usize = 13;
const LR: usize = 14;
const PC: usize = 15;

const SYSM_APSR: u32 = 0;
const SYSM_XPSR: u32 = 3;
const SYSM_MSP: u32 = 8;
const SYSM_PSP: u32 = 9;
const SYSM_PRIMASK: u32 = 16;
const SYSM_CONTROL: u32 = 20;

/// Soma com carry, devolvendo (resultado, carry, overflow).
fn soma(a: u32, b: u32, c: bool) -> (u32, bool, bool) {
    let u = u64::from(a) + u64::from(b) + u64::from(c);
    let r = u as u32;
    let s = i64::from(a as i32) + i64::from(b as i32) + i64::from(c);
    (r, u != u64::from(r), s != i64::from(r as i32))
}

fn lsl(v: u32, n: u32, c: bool) -> (u32, bool) {
    match n {
        0 => (v, c),
        1..=31 => (v << n, (v >> (32 - n)) & 1 != 0),
        32 => (0, v & 1 != 0),
        _ => (0, false),
    }
}

fn lsr(v: u32, n: u32, c: bool) -> (u32, bool) {
    match n {
        0 => (v, c),
        1..=31 => (v >> n, (v >> (n - 1)) & 1 != 0),
        32 => (0, v >> 31 != 0),
        _ => (0, false),
    }
}

fn asr(v: u32, n: u32, c: bool) -> (u32, bool) {
    match n {
        0 => (v, c),
        1..=31 => (((v as i32) >> n) as u32, (v >> (n - 1)) & 1 != 0),
        _ => (((v as i32) >> 31) as u32, v >> 31 != 0),
    }
}

fn ror(v: u32, n: u32, c: bool) -> (u32, bool) {
    if n == 0 {
        return (v, c);
    }
    let m = n % 32;
    if m == 0 {
        (v, v >> 31 != 0)
    } else {
        let r = v.rotate_right(m);
        (r, r >> 31 != 0)
    }
}

/// Ciclos extras de um acesso, por região: SIO não custa nada, APB custa mais.
fn ciclos_acesso(a: u32, escrita: bool) -> u32 {
    match a >> 28 {
        0xd => 0,
        4 => {
            if escrita {
                4
            } else {
                3
            }
        }
        _ => 1,
    }
}

#[derive(Debug, Clone)]
pub struct Cpu {
    /// R0-R12, SP ativo (R13), LR e PC. `r[15]` guarda o endereço da próxima instrução.
    pub r: [u32; 16],
    sp_outro: u32,
    pub n: bool,
    pub z: bool,
    pub c: bool,
    pub v: bool,
    pub primask: bool,
    spsel_processo: bool,
    pub npriv: bool,
    pub modo_handler: bool,
    pub ipsr: u32,
    pub ciclos: u64,
    /// Dormindo em `WFI`/`WFE`.
    pub espera: bool,
    pub evento: bool,
    pub parada: Option<MotivoParada>,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::novo()
    }
}

impl Cpu {
    pub fn novo() -> Self {
        let mut r = [0u32; 16];
        r[SP] = 0xffff_fffc;
        Cpu {
            r,
            sp_outro: 0xffff_fffc,
            n: false,
            z: false,
            c: false,
            v: false,
            primask: false,
            spsel_processo: false,
            npriv: false,
            modo_handler: false,
            ipsr: 0,
            ciclos: 0,
            espera: false,
            evento: false,
            parada: None,
        }
    }

    pub fn sp(&self) -> u32 {
        self.r[SP]
    }
    pub fn lr(&self) -> u32 {
        self.r[LR]
    }
    pub fn pc(&self) -> u32 {
        self.r[PC]
    }
    pub fn definir_pc(&mut self, pc: u32) {
        self.r[PC] = pc & !1;
    }
    fn definir_sp(&mut self, v: u32) {
        self.r[SP] = v & !3;
    }

    /// Reset do núcleo: pilha e PC vêm da tabela de vetores em `vtor`.
    pub fn reiniciar(&mut self, bus: &mut Barramento, vtor: u32) {
        *self = Cpu::novo();
        bus.nvic.vtor = vtor;
        let sp = bus.ler32(vtor);
        let pc = bus.ler32(vtor + 4);
        self.definir_sp(sp);
        self.definir_pc(pc);
    }

    pub fn apsr(&self) -> u32 {
        (u32::from(self.n) << 31)
            | (u32::from(self.z) << 30)
            | (u32::from(self.c) << 29)
            | (u32::from(self.v) << 28)
    }

    pub fn definir_apsr(&mut self, v: u32) {
        self.n = v & (1 << 31) != 0;
        self.z = v & (1 << 30) != 0;
        self.c = v & (1 << 29) != 0;
        self.v = v & (1 << 28) != 0;
    }

    pub fn xpsr(&self) -> u32 {
        self.apsr() | self.ipsr | (1 << 24)
    }

    fn sp_principal(&self) -> u32 {
        if self.spsel_processo {
            self.sp_outro
        } else {
            self.r[SP]
        }
    }
    fn sp_processo(&self) -> u32 {
        if self.spsel_processo {
            self.r[SP]
        } else {
            self.sp_outro
        }
    }
    fn definir_sp_principal(&mut self, v: u32) {
        if self.spsel_processo {
            self.sp_outro = v & !3;
        } else {
            self.r[SP] = v & !3;
        }
    }
    fn definir_sp_processo(&mut self, v: u32) {
        if self.spsel_processo {
            self.r[SP] = v & !3;
        } else {
            self.sp_outro = v & !3;
        }
    }
    fn trocar_pilha(&mut self, processo: bool) {
        if self.spsel_processo != processo {
            std::mem::swap(&mut self.r[SP], &mut self.sp_outro);
            self.spsel_processo = processo;
        }
    }

    fn condicao(&self, cond: u32) -> bool {
        let base = match cond >> 1 {
            0 => self.z,
            1 => self.c,
            2 => self.n,
            3 => self.v,
            4 => self.c && !self.z,
            5 => self.n == self.v,
            6 => self.n == self.v && !self.z,
            _ => true,
        };
        if cond & 1 != 0 && cond != 0xf {
            !base
        } else {
            base
        }
    }

    // ----------------------------------------------------------------- exceções

    fn entrada_excecao(&mut self, bus: &mut Barramento, numero: u32) {
        let usa_psp = self.spsel_processo && !self.modo_handler;
        let sp_atual = if usa_psp {
            self.sp_processo()
        } else {
            self.sp_principal()
        };
        let alinhamento = u32::from(sp_atual & 4 != 0);
        let quadro = sp_atual.wrapping_sub(0x20) & !4;
        if usa_psp {
            self.definir_sp_processo(quadro);
        } else {
            self.definir_sp_principal(quadro);
        }
        let psr = (self.xpsr() & !(1 << 9)) | (alinhamento << 9);
        let valores = [
            self.r[0],
            self.r[1],
            self.r[2],
            self.r[3],
            self.r[12],
            self.r[LR],
            self.r[PC] & !1,
            psr,
        ];
        for (i, v) in valores.iter().enumerate() {
            bus.escrever32(quadro + 4 * i as u32, *v);
        }
        self.r[LR] = if self.modo_handler {
            0xffff_fff1
        } else if !self.spsel_processo {
            0xffff_fff9
        } else {
            0xffff_fffd
        };
        self.modo_handler = true;
        self.ipsr = numero;
        bus.nvic.ipsr = numero;
        self.trocar_pilha(false);
        self.evento = true;
        let vetor = bus.ler32(bus.nvic.vtor.wrapping_add(4 * numero));
        self.r[PC] = vetor & !1;
    }

    fn retorno_excecao(&mut self, bus: &mut Barramento, exc_return: u32) {
        let mut quadro = self.sp_principal();
        match exc_return & 0xf {
            0b0001 => {
                self.modo_handler = true;
                self.trocar_pilha(false);
            }
            0b1001 => {
                self.modo_handler = false;
                self.trocar_pilha(false);
            }
            0b1101 => {
                quadro = self.sp_processo();
                self.modo_handler = false;
                self.trocar_pilha(true);
            }
            _ => {}
        }
        for i in [0usize, 1, 2, 3, 12] {
            let off = if i == 12 { 0x10 } else { 4 * i as u32 };
            self.r[i] = bus.ler32(quadro + off);
        }
        self.r[LR] = bus.ler32(quadro + 0x14);
        self.r[PC] = bus.ler32(quadro + 0x18) & !1;
        let psr = bus.ler32(quadro + 0x1c);
        let alinhamento = if psr & (1 << 9) != 0 { 4 } else { 0 };
        match exc_return & 0xf {
            0b0001 | 0b1001 => {
                let novo = self.sp_principal().wrapping_add(0x20) | alinhamento;
                self.definir_sp_principal(novo);
            }
            0b1101 => {
                let novo = self.sp_processo().wrapping_add(0x20) | alinhamento;
                self.definir_sp_processo(novo);
            }
            _ => {}
        }
        self.definir_apsr(psr);
        let forcar_thread = !self.modo_handler && self.npriv;
        self.ipsr = if forcar_thread { 0 } else { psr & 0x3f };
        bus.nvic.ipsr = self.ipsr;
        bus.nvic.atualizado = true;
        self.evento = true;
    }

    fn hardfault(&mut self, bus: &mut Barramento) {
        if self.ipsr == EXC_HARDFAULT {
            self.parada = Some(MotivoParada::Lockup);
        } else {
            self.entrada_excecao(bus, EXC_HARDFAULT);
        }
    }

    /// Avalia as exceções pendentes e entra na de maior prioridade, se puder.
    fn verificar_interrupcoes(&mut self, bus: &mut Barramento) -> bool {
        let atual = bus.nvic.prioridade_excecao(self.ipsr).min(if self.primask {
            0
        } else {
            PRIORIDADE_MAIS_BAIXA
        });
        match bus.nvic.escolher_excecao(atual) {
            Some(n) => {
                self.entrada_excecao(bus, n);
                true
            }
            None => {
                bus.nvic.atualizado = false;
                false
            }
        }
    }

    /// Algo acorda o `WFI`/`WFE`?
    pub fn deve_acordar(&self, bus: &Barramento) -> bool {
        self.deve_acordar_com(&bus.nvic)
    }

    /// O mesmo, com o NVIC deste núcleo dado (o núcleo que não está executando).
    pub fn deve_acordar_com(&self, nvic: &crate::nvic::Nvic) -> bool {
        nvic.acorda(nvic.prioridade_excecao(self.ipsr))
    }

    fn escrever_pc_bx(&mut self, bus: &mut Barramento, endereco: u32) {
        if self.modo_handler && endereco >> 28 == 0xf {
            self.retorno_excecao(bus, endereco & 0x0fff_ffff);
        } else {
            self.r[PC] = endereco & !1;
        }
    }

    // ------------------------------------------------------- registradores especiais

    fn ler_especial(&self, sysm: u32) -> u32 {
        match sysm {
            SYSM_APSR..=7 if sysm != 4 => {
                let mut v = 0;
                if sysm & 4 == 0 {
                    v |= self.apsr();
                }
                if sysm & 1 != 0 {
                    v |= self.ipsr;
                }
                if sysm == SYSM_XPSR {
                    v |= 1 << 24;
                }
                v
            }
            SYSM_MSP => self.sp_principal(),
            SYSM_PSP => self.sp_processo(),
            SYSM_PRIMASK => u32::from(self.primask),
            SYSM_CONTROL => (u32::from(self.spsel_processo) << 1) | u32::from(self.npriv),
            _ => 0,
        }
    }

    fn escrever_especial(&mut self, bus: &mut Barramento, sysm: u32, v: u32) {
        let privilegiado = self.modo_handler || !self.npriv;
        match sysm {
            SYSM_APSR | 1 | 2 | SYSM_XPSR => self.definir_apsr(v),
            SYSM_MSP if privilegiado => self.definir_sp_principal(v),
            SYSM_PSP if privilegiado => self.definir_sp_processo(v),
            SYSM_PRIMASK if privilegiado => {
                self.primask = v & 1 != 0;
                bus.nvic.atualizado = true;
            }
            SYSM_CONTROL if privilegiado => {
                self.npriv = v & 1 != 0;
                if !self.modo_handler {
                    self.trocar_pilha(v & 2 != 0);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------- memória

    fn ld32(&self, bus: &mut Barramento, a: u32) -> Result<u32, Falha> {
        if a & 3 != 0 {
            return Err(Falha::Desalinhado(a));
        }
        Ok(bus.ler32(a))
    }
    fn ld16(&self, bus: &mut Barramento, a: u32) -> Result<u32, Falha> {
        if a & 1 != 0 {
            return Err(Falha::Desalinhado(a));
        }
        Ok(bus.ler16(a))
    }
    fn st32(&self, bus: &mut Barramento, a: u32, v: u32) -> Result<(), Falha> {
        if a & 3 != 0 {
            return Err(Falha::Desalinhado(a));
        }
        bus.escrever32(a, v);
        Ok(())
    }
    fn st16(&self, bus: &mut Barramento, a: u32, v: u32) -> Result<(), Falha> {
        if a & 1 != 0 {
            return Err(Falha::Desalinhado(a));
        }
        bus.escrever16(a, v);
        Ok(())
    }

    fn definir_nz(&mut self, r: u32) {
        self.n = r >> 31 != 0;
        self.z = r == 0;
    }

    fn definir_nzcv(&mut self, r: (u32, bool, bool)) -> u32 {
        self.definir_nz(r.0);
        self.c = r.1;
        self.v = r.2;
        r.0
    }

    /// Valor de um registrador lido como operando (PC lê como endereço da instrução + 4).
    fn reg(&self, i: usize) -> u32 {
        if i == PC {
            self.r[PC].wrapping_add(2)
        } else {
            self.r[i]
        }
    }

    // ---------------------------------------------------------------- execução

    /// Executa uma instrução (ou entra numa exceção pendente antes dela). Devolve os ciclos.
    pub fn passo(&mut self, bus: &mut Barramento) -> u32 {
        let mut ciclos = 0;
        if bus.nvic.atualizado && self.verificar_interrupcoes(bus) {
            self.espera = false;
            ciclos += 15;
        }
        let pc = self.r[PC] & !1;
        let op = bus.ler16(pc);
        self.r[PC] = pc.wrapping_add(2);
        match self.executar(bus, op, pc) {
            Ok(c) => ciclos += c,
            Err(_) => {
                // a exceção guarda o endereço da instrução que falhou
                self.r[PC] = pc;
                self.hardfault(bus);
                ciclos += 15;
            }
        }
        ciclos += std::mem::take(&mut bus.ciclos_extra);
        self.ciclos += u64::from(ciclos);
        ciclos
    }

    #[allow(clippy::cognitive_complexity)]
    fn executar(&mut self, bus: &mut Barramento, op: u32, pc: u32) -> Result<u32, Falha> {
        let mut ciclos = 1u32;
        let rd0 = (op & 7) as usize;
        let rm3 = ((op >> 3) & 7) as usize;
        let rn_or_rm6 = ((op >> 6) & 7) as usize;
        match op >> 12 {
            // deslocamento por imediato, soma/subtração de 3 bits
            0b0000 | 0b0001 => match (op >> 11) & 3 {
                0 => {
                    let (r, c) = lsl(self.r[rm3], (op >> 6) & 0x1f, self.c);
                    self.r[rd0] = r;
                    self.definir_nz(r);
                    self.c = c;
                }
                1 => {
                    let n = (op >> 6) & 0x1f;
                    let (r, c) = lsr(self.r[rm3], if n == 0 { 32 } else { n }, self.c);
                    self.r[rd0] = r;
                    self.definir_nz(r);
                    self.c = c;
                }
                2 => {
                    let n = (op >> 6) & 0x1f;
                    let (r, c) = asr(self.r[rm3], if n == 0 { 32 } else { n }, self.c);
                    self.r[rd0] = r;
                    self.definir_nz(r);
                    self.c = c;
                }
                _ => {
                    let a = self.r[rm3];
                    let b = if op & (1 << 10) != 0 {
                        (op >> 6) & 7
                    } else {
                        self.r[rn_or_rm6]
                    };
                    let res = if op & (1 << 9) == 0 {
                        soma(a, b, false)
                    } else {
                        soma(a, !b, true)
                    };
                    self.r[rd0] = self.definir_nzcv(res);
                }
            },
            // MOVS/CMP/ADDS/SUBS com imediato de 8 bits
            0b0010 | 0b0011 => {
                let rd = ((op >> 8) & 7) as usize;
                let imm = op & 0xff;
                match (op >> 11) & 3 {
                    0 => {
                        self.r[rd] = imm;
                        self.definir_nz(imm);
                    }
                    1 => {
                        let r = soma(self.r[rd], !imm, true);
                        self.definir_nzcv(r);
                    }
                    2 => {
                        let r = soma(self.r[rd], imm, false);
                        self.r[rd] = self.definir_nzcv(r);
                    }
                    _ => {
                        let r = soma(self.r[rd], !imm, true);
                        self.r[rd] = self.definir_nzcv(r);
                    }
                }
            }
            0b0100 => match (op >> 10) & 3 {
                0 => self.dados(op, rd0, rm3)?,
                1 => {
                    let rm = ((op >> 3) & 0xf) as usize;
                    let rdn = (((op >> 4) & 8) | (op & 7)) as usize;
                    match (op >> 8) & 3 {
                        0 => {
                            let res = self.reg(rdn).wrapping_add(self.reg(rm));
                            match rdn {
                                PC => {
                                    self.r[PC] = res & !1;
                                    ciclos += 1;
                                }
                                SP => self.r[SP] = res & !3,
                                _ => self.r[rdn] = res,
                            }
                        }
                        1 => {
                            let r = soma(self.reg(rdn), !self.reg(rm), true);
                            self.definir_nzcv(r);
                        }
                        2 => {
                            let v = self.reg(rm);
                            match rdn {
                                PC => {
                                    self.r[PC] = v & !1;
                                    ciclos += 1;
                                }
                                SP => self.r[SP] = v & !3,
                                _ => self.r[rdn] = v,
                            }
                        }
                        _ => {
                            let rm = ((op >> 3) & 0xf) as usize;
                            if op & 7 != 0 {
                                return Err(Falha::Indefinida(op));
                            }
                            let alvo = self.reg(rm);
                            if op & 0x80 != 0 {
                                // BLX
                                self.r[LR] = self.r[PC] | 1;
                                self.r[PC] = alvo & !1;
                            } else {
                                self.escrever_pc_bx(bus, alvo);
                            }
                            ciclos += 1;
                        }
                    }
                }
                _ => {
                    // LDR (literal)
                    let rt = ((op >> 8) & 7) as usize;
                    let a = (pc.wrapping_add(4) & !3).wrapping_add((op & 0xff) << 2);
                    ciclos += ciclos_acesso(a, false);
                    self.r[rt] = self.ld32(bus, a)?;
                }
            },
            // carga/armazenamento com registrador de deslocamento
            0b0101 => {
                let a = self.r[rm3].wrapping_add(self.r[rn_or_rm6]);
                let rt = rd0;
                ciclos += ciclos_acesso(a, (op >> 9) & 7 < 3);
                match (op >> 9) & 7 {
                    0 => self.st32(bus, a, self.r[rt])?,
                    1 => self.st16(bus, a, self.r[rt])?,
                    2 => bus.escrever8(a, self.r[rt]),
                    3 => self.r[rt] = bus.ler8(a) as u8 as i8 as i32 as u32,
                    4 => self.r[rt] = self.ld32(bus, a)?,
                    5 => self.r[rt] = self.ld16(bus, a)?,
                    6 => self.r[rt] = bus.ler8(a),
                    _ => self.r[rt] = self.ld16(bus, a)? as u16 as i16 as i32 as u32,
                }
            }
            // STR/LDR/STRB/LDRB/STRH/LDRH com imediato
            0b0110..=0b1000 => {
                let imm5 = (op >> 6) & 0x1f;
                let carga = op & (1 << 11) != 0;
                let base = self.r[rm3];
                let rt = rd0;
                match op >> 12 {
                    0b0110 => {
                        let a = base.wrapping_add(imm5 << 2);
                        ciclos += ciclos_acesso(a, !carga);
                        if carga {
                            self.r[rt] = self.ld32(bus, a)?;
                        } else {
                            self.st32(bus, a, self.r[rt])?;
                        }
                    }
                    0b0111 => {
                        let a = base.wrapping_add(imm5);
                        ciclos += ciclos_acesso(a, !carga);
                        if carga {
                            self.r[rt] = bus.ler8(a);
                        } else {
                            bus.escrever8(a, self.r[rt]);
                        }
                    }
                    _ => {
                        let a = base.wrapping_add(imm5 << 1);
                        ciclos += ciclos_acesso(a, !carga);
                        if carga {
                            self.r[rt] = self.ld16(bus, a)?;
                        } else {
                            self.st16(bus, a, self.r[rt])?;
                        }
                    }
                }
            }
            // STR/LDR relativos ao SP
            0b1001 => {
                let rt = ((op >> 8) & 7) as usize;
                let a = self.r[SP].wrapping_add((op & 0xff) << 2);
                let carga = op & (1 << 11) != 0;
                ciclos += ciclos_acesso(a, !carga);
                if carga {
                    self.r[rt] = self.ld32(bus, a)?;
                } else {
                    self.st32(bus, a, self.r[rt])?;
                }
            }
            // ADR / ADD Rd, SP, #imm
            0b1010 => {
                let rd = ((op >> 8) & 7) as usize;
                let imm = (op & 0xff) << 2;
                self.r[rd] = if op & (1 << 11) == 0 {
                    (pc.wrapping_add(4) & !3).wrapping_add(imm)
                } else {
                    self.r[SP].wrapping_add(imm)
                };
            }
            0b1011 => ciclos = self.misc(bus, op)?,
            // STMIA/LDMIA
            0b1100 => {
                let rn = ((op >> 8) & 7) as usize;
                let lista = op & 0xff;
                if lista == 0 {
                    return Err(Falha::Indefinida(op));
                }
                let mut a = self.r[rn];
                let carga = op & (1 << 11) != 0;
                for i in 0..8usize {
                    if lista & (1 << i) != 0 {
                        if carga {
                            self.r[i] = self.ld32(bus, a)?;
                        } else {
                            self.st32(bus, a, self.r[i])?;
                        }
                        a = a.wrapping_add(4);
                        ciclos += 1;
                    }
                }
                if !carga || lista & (1 << rn) == 0 {
                    self.r[rn] = a;
                }
            }
            // desvio condicional, UDF, SVC
            0b1101 => {
                let cond = (op >> 8) & 0xf;
                match cond {
                    0xe => return Err(Falha::Indefinida(op)),
                    0xf => {
                        bus.nvic.svcall = true;
                        bus.nvic.atualizado = true;
                    }
                    _ => {
                        if self.condicao(cond) {
                            let off = ((op & 0xff) as u8 as i8 as i32) << 1;
                            self.r[PC] = pc.wrapping_add(4).wrapping_add(off as u32);
                            ciclos += 1;
                        }
                    }
                }
            }
            0b1110 => {
                if op & (1 << 11) != 0 {
                    // prefixo de instrução de 32 bits que o ARMv6-M não tem
                    return Err(Falha::Indefinida(op));
                }
                let off = (((op & 0x7ff) << 21) as i32 >> 20) as u32;
                self.r[PC] = pc.wrapping_add(4).wrapping_add(off);
                ciclos += 1;
            }
            _ => return self.largo(bus, op, pc),
        }
        Ok(ciclos)
    }

    /// Instruções de processamento de dados (010000xxxx).
    fn dados(&mut self, op: u32, rd: usize, rm: usize) -> Result<(), Falha> {
        let a = self.r[rd];
        let b = self.r[rm];
        match (op >> 6) & 0xf {
            0x0 => {
                let r = a & b;
                self.r[rd] = r;
                self.definir_nz(r);
            }
            0x1 => {
                let r = a ^ b;
                self.r[rd] = r;
                self.definir_nz(r);
            }
            0x2 => {
                let (r, c) = lsl(a, b & 0xff, self.c);
                self.r[rd] = r;
                self.definir_nz(r);
                self.c = c;
            }
            0x3 => {
                let (r, c) = lsr(a, b & 0xff, self.c);
                self.r[rd] = r;
                self.definir_nz(r);
                self.c = c;
            }
            0x4 => {
                let (r, c) = asr(a, b & 0xff, self.c);
                self.r[rd] = r;
                self.definir_nz(r);
                self.c = c;
            }
            0x5 => {
                let r = soma(a, b, self.c);
                self.r[rd] = self.definir_nzcv(r);
            }
            0x6 => {
                let r = soma(a, !b, self.c);
                self.r[rd] = self.definir_nzcv(r);
            }
            0x7 => {
                let (r, c) = ror(a, b & 0xff, self.c);
                self.r[rd] = r;
                self.definir_nz(r);
                self.c = c;
            }
            0x8 => self.definir_nz(a & b),
            // RSBS Rd, Rn, #0
            0x9 => {
                let r = soma(0, !b, true);
                self.r[rd] = self.definir_nzcv(r);
            }
            0xa => {
                let r = soma(a, !b, true);
                self.definir_nzcv(r);
            }
            0xb => {
                let r = soma(a, b, false);
                self.definir_nzcv(r);
            }
            0xc => {
                let r = a | b;
                self.r[rd] = r;
                self.definir_nz(r);
            }
            0xd => {
                let r = a.wrapping_mul(b);
                self.r[rd] = r;
                self.definir_nz(r);
            }
            0xe => {
                let r = a & !b;
                self.r[rd] = r;
                self.definir_nz(r);
            }
            _ => {
                let r = !b;
                self.r[rd] = r;
                self.definir_nz(r);
            }
        }
        Ok(())
    }

    /// Instruções diversas (1011xxxx).
    fn misc(&mut self, bus: &mut Barramento, op: u32) -> Result<u32, Falha> {
        let mut ciclos = 1;
        let rd = (op & 7) as usize;
        let rm = ((op >> 3) & 7) as usize;
        match (op >> 8) & 0xf {
            0b0000 => {
                let imm = (op & 0x7f) << 2;
                let sp = self.r[SP];
                self.r[SP] = if op & 0x80 == 0 {
                    sp.wrapping_add(imm)
                } else {
                    sp.wrapping_sub(imm)
                };
            }
            0b0010 => {
                let v = self.r[rm];
                self.r[rd] = match (op >> 6) & 3 {
                    0 => v as u16 as i16 as i32 as u32, // SXTH
                    1 => v as u8 as i8 as i32 as u32,   // SXTB
                    2 => v & 0xffff,                    // UXTH
                    _ => v & 0xff,                      // UXTB
                };
            }
            // PUSH
            0b0100 | 0b0101 => {
                let lista = op & 0xff;
                let com_lr = op & 0x100 != 0;
                let n = lista.count_ones() + u32::from(com_lr);
                if n == 0 {
                    return Err(Falha::Indefinida(op));
                }
                let mut a = self.r[SP].wrapping_sub(4 * n);
                let novo_sp = a;
                for i in 0..8usize {
                    if lista & (1 << i) != 0 {
                        self.st32(bus, a, self.r[i])?;
                        a = a.wrapping_add(4);
                        ciclos += 1;
                    }
                }
                if com_lr {
                    self.st32(bus, a, self.r[LR])?;
                    ciclos += 1;
                }
                self.r[SP] = novo_sp;
            }
            0b0110 => {
                // CPSIE i / CPSID i
                if op & 0xffef == 0xb662 {
                    self.primask = op & 0x10 != 0;
                    if !self.primask {
                        bus.nvic.atualizado = true;
                    }
                } else {
                    return Err(Falha::Indefinida(op));
                }
            }
            0b1010 => {
                let v = self.r[rm];
                self.r[rd] = match (op >> 6) & 3 {
                    0 => v.swap_bytes(),
                    1 => ((v & 0x00ff_00ff) << 8) | ((v >> 8) & 0x00ff_00ff),
                    3 => (v.swap_bytes() >> 16) as u16 as i16 as i32 as u32,
                    _ => return Err(Falha::Indefinida(op)),
                };
            }
            // POP
            0b1100 | 0b1101 => {
                let lista = op & 0xff;
                let com_pc = op & 0x100 != 0;
                if lista == 0 && !com_pc {
                    return Err(Falha::Indefinida(op));
                }
                let mut a = self.r[SP];
                for i in 0..8usize {
                    if lista & (1 << i) != 0 {
                        self.r[i] = self.ld32(bus, a)?;
                        a = a.wrapping_add(4);
                        ciclos += 1;
                    }
                }
                if com_pc {
                    let alvo = self.ld32(bus, a)?;
                    self.r[SP] = a.wrapping_add(4);
                    self.escrever_pc_bx(bus, alvo);
                    ciclos += 3;
                } else {
                    self.r[SP] = a;
                }
            }
            0b1110 => {
                self.parada = Some(MotivoParada::Breakpoint(op as u8));
            }
            0b1111 => match op & 0xff {
                0x20 => {
                    // WFE
                    if self.evento {
                        self.evento = false;
                    } else {
                        self.espera = true;
                    }
                }
                0x30 => self.espera = true, // WFI
                0x40 => {
                    // SEV: liga o evento dos dois núcleos
                    self.evento = true;
                    bus.sev = true;
                }
                _ => {} // NOP, YIELD e dicas reservadas
            },
            _ => return Err(Falha::Indefinida(op)),
        }
        Ok(ciclos)
    }

    /// Instruções de 32 bits do ARMv6-M: BL, MRS, MSR, DSB/DMB/ISB.
    fn largo(&mut self, bus: &mut Barramento, op: u32, pc: u32) -> Result<u32, Falha> {
        let op2 = bus.ler16(pc.wrapping_add(2));
        self.r[PC] = pc.wrapping_add(4);
        // BL
        if op >> 11 == 0b11110 && op2 >> 14 == 0b11 && (op2 >> 12) & 1 == 1 {
            let s = (op >> 10) & 1;
            let j1 = (op2 >> 13) & 1;
            let j2 = (op2 >> 11) & 1;
            let i1 = 1 - (s ^ j1);
            let i2 = 1 - (s ^ j2);
            let imm =
                (s << 24) | (i1 << 23) | (i2 << 22) | ((op & 0x3ff) << 12) | ((op2 & 0x7ff) << 1);
            let off = ((imm << 7) as i32 >> 7) as u32;
            self.r[LR] = self.r[PC] | 1;
            self.r[PC] = pc.wrapping_add(4).wrapping_add(off);
            return Ok(4);
        }
        // MSR
        if op & 0xfff0 == 0xf380 && op2 & 0xff00 == 0x8800 {
            let v = self.r[(op & 0xf) as usize];
            self.escrever_especial(bus, op2 & 0xff, v);
            return Ok(4);
        }
        // MRS
        if op == 0xf3ef && op2 & 0xf000 == 0x8000 {
            self.r[((op2 >> 8) & 0xf) as usize] = self.ler_especial(op2 & 0xff);
            return Ok(4);
        }
        // DSB / DMB / ISB
        if op == 0xf3bf && matches!(op2 & 0xfff0, 0x8f40 | 0x8f50 | 0x8f60) {
            return Ok(4);
        }
        Err(Falha::Indefinida(op))
    }
}

/// Nomes das exceções (para depuração).
pub fn nome_excecao(n: u32) -> &'static str {
    match n {
        EXC_NMI => "NMI",
        EXC_HARDFAULT => "HardFault",
        EXC_SVCALL => "SVCall",
        EXC_PENDSV => "PendSV",
        EXC_SYSTICK => "SysTick",
        n if n >= 16 => "IRQ",
        _ => "?",
    }
}
