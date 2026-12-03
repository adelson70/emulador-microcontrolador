//! Montador mínimo para os testes: gera os opcodes do AVR à mão, sem toolchain.
//!
//! Cada função devolve a palavra de 16 bits da instrução (as de duas palavras vêm em `Prog`).
#![allow(dead_code)]

use mcu_avr::Atmega328p;

/// Programa em montagem: lista de palavras de 16 bits.
#[derive(Default, Clone)]
pub struct Prog(pub Vec<u16>);

impl Prog {
    pub fn novo() -> Self {
        Prog(Vec::new())
    }
    pub fn p(mut self, w: u16) -> Self {
        self.0.push(w);
        self
    }
    pub fn sts(mut self, addr: u16, r: u8) -> Self {
        self.0.push(0x9200 | ((r as u16) << 4));
        self.0.push(addr);
        self
    }
    pub fn lds(mut self, d: u8, addr: u16) -> Self {
        self.0.push(0x9000 | ((d as u16) << 4));
        self.0.push(addr);
        self
    }
    pub fn jmp(mut self, k: u16) -> Self {
        self.0.push(0x940C);
        self.0.push(k);
        self
    }
    pub fn call(mut self, k: u16) -> Self {
        self.0.push(0x940E);
        self.0.push(k);
        self
    }
    /// Posição atual (endereço de palavra).
    pub fn aqui(&self) -> usize {
        self.0.len()
    }
    pub fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
    /// Coloca o programa no endereço de palavra `ini` (o resto fica com RJMP .-1, laço parado).
    pub fn em(mut self, ini: usize) -> Self {
        let mut v = vec![rjmp(-1); ini];
        v.append(&mut self.0);
        Prog(v)
    }
}

fn rd_rr(base: u16, d: u8, r: u8) -> u16 {
    base | (((r & 0x10) as u16) << 5) | ((d as u16) << 4) | (r & 0xF) as u16
}
fn rd_k(base: u16, d: u8, k: u8) -> u16 {
    assert!((16..32).contains(&d));
    base | (((k & 0xF0) as u16) << 4) | (((d - 16) as u16) << 4) | (k & 0xF) as u16
}
fn rd_op(base: u16, d: u8) -> u16 {
    base | ((d as u16) << 4)
}

pub fn nop() -> u16 {
    0
}
pub fn add(d: u8, r: u8) -> u16 {
    rd_rr(0x0C00, d, r)
}
pub fn adc(d: u8, r: u8) -> u16 {
    rd_rr(0x1C00, d, r)
}
pub fn sub(d: u8, r: u8) -> u16 {
    rd_rr(0x1800, d, r)
}
pub fn sbc(d: u8, r: u8) -> u16 {
    rd_rr(0x0800, d, r)
}
pub fn and(d: u8, r: u8) -> u16 {
    rd_rr(0x2000, d, r)
}
pub fn eor(d: u8, r: u8) -> u16 {
    rd_rr(0x2400, d, r)
}
pub fn or(d: u8, r: u8) -> u16 {
    rd_rr(0x2800, d, r)
}
pub fn mov(d: u8, r: u8) -> u16 {
    rd_rr(0x2C00, d, r)
}
pub fn cp(d: u8, r: u8) -> u16 {
    rd_rr(0x1400, d, r)
}
pub fn cpc(d: u8, r: u8) -> u16 {
    rd_rr(0x0400, d, r)
}
pub fn cpse(d: u8, r: u8) -> u16 {
    rd_rr(0x1000, d, r)
}
pub fn mul(d: u8, r: u8) -> u16 {
    rd_rr(0x9C00, d, r)
}
pub fn muls(d: u8, r: u8) -> u16 {
    0x0200 | (((d - 16) as u16) << 4) | (r - 16) as u16
}
pub fn mulsu(d: u8, r: u8) -> u16 {
    0x0300 | (((d - 16) as u16) << 4) | (r - 16) as u16
}
pub fn fmul(d: u8, r: u8) -> u16 {
    0x0308 | (((d - 16) as u16) << 4) | (r - 16) as u16
}
pub fn movw(d: u8, r: u8) -> u16 {
    0x0100 | (((d / 2) as u16) << 4) | (r / 2) as u16
}
pub fn ldi(d: u8, k: u8) -> u16 {
    rd_k(0xE000, d, k)
}
pub fn cpi(d: u8, k: u8) -> u16 {
    rd_k(0x3000, d, k)
}
pub fn sbci(d: u8, k: u8) -> u16 {
    rd_k(0x4000, d, k)
}
pub fn subi(d: u8, k: u8) -> u16 {
    rd_k(0x5000, d, k)
}
pub fn ori(d: u8, k: u8) -> u16 {
    rd_k(0x6000, d, k)
}
pub fn andi(d: u8, k: u8) -> u16 {
    rd_k(0x7000, d, k)
}
pub fn com(d: u8) -> u16 {
    rd_op(0x9400, d)
}
pub fn neg(d: u8) -> u16 {
    rd_op(0x9401, d)
}
pub fn swap(d: u8) -> u16 {
    rd_op(0x9402, d)
}
pub fn inc(d: u8) -> u16 {
    rd_op(0x9403, d)
}
pub fn asr(d: u8) -> u16 {
    rd_op(0x9405, d)
}
pub fn lsr(d: u8) -> u16 {
    rd_op(0x9406, d)
}
pub fn ror(d: u8) -> u16 {
    rd_op(0x9407, d)
}
pub fn dec(d: u8) -> u16 {
    rd_op(0x940A, d)
}
pub fn push(d: u8) -> u16 {
    rd_op(0x920F, d)
}
pub fn pop(d: u8) -> u16 {
    rd_op(0x900F, d)
}
/// Registrador de E/S: `a` é o endereço de E/S (0..=63), não o de dados.
pub fn in_(d: u8, a: u8) -> u16 {
    0xB000 | (((a & 0x30) as u16) << 5) | ((d as u16) << 4) | (a & 0xF) as u16
}
pub fn out(a: u8, r: u8) -> u16 {
    0xB800 | (((a & 0x30) as u16) << 5) | ((r as u16) << 4) | (a & 0xF) as u16
}
pub fn sbi(a: u8, b: u8) -> u16 {
    0x9A00 | ((a as u16) << 3) | b as u16
}
pub fn cbi(a: u8, b: u8) -> u16 {
    0x9800 | ((a as u16) << 3) | b as u16
}
pub fn sbic(a: u8, b: u8) -> u16 {
    0x9900 | ((a as u16) << 3) | b as u16
}
pub fn sbis(a: u8, b: u8) -> u16 {
    0x9B00 | ((a as u16) << 3) | b as u16
}
pub fn rjmp(k: i16) -> u16 {
    0xC000 | (k as u16 & 0xFFF)
}
pub fn rcall(k: i16) -> u16 {
    0xD000 | (k as u16 & 0xFFF)
}
/// Desvio se o bit `s` do SREG está 1.
pub fn brbs(s: u8, k: i8) -> u16 {
    0xF000 | (((k as u16) & 0x7F) << 3) | s as u16
}
pub fn brbc(s: u8, k: i8) -> u16 {
    0xF400 | (((k as u16) & 0x7F) << 3) | s as u16
}
pub fn breq(k: i8) -> u16 {
    brbs(1, k)
}
pub fn brne(k: i8) -> u16 {
    brbc(1, k)
}
pub fn brcs(k: i8) -> u16 {
    brbs(0, k)
}
pub fn brcc(k: i8) -> u16 {
    brbc(0, k)
}
pub fn brlt(k: i8) -> u16 {
    brbs(4, k)
}
pub fn adiw(p: u8, k: u8) -> u16 {
    0x9600 | ((((p - 24) / 2) as u16) << 4) | (((k & 0x30) as u16) << 2) | (k & 0xF) as u16
}
pub fn sbiw(p: u8, k: u8) -> u16 {
    0x9700 | ((((p - 24) / 2) as u16) << 4) | (((k & 0x30) as u16) << 2) | (k & 0xF) as u16
}
pub fn bst(d: u8, b: u8) -> u16 {
    0xFA00 | ((d as u16) << 4) | b as u16
}
pub fn bld(d: u8, b: u8) -> u16 {
    0xF800 | ((d as u16) << 4) | b as u16
}
pub fn sbrc(d: u8, b: u8) -> u16 {
    0xFC00 | ((d as u16) << 4) | b as u16
}
pub fn sbrs(d: u8, b: u8) -> u16 {
    0xFE00 | ((d as u16) << 4) | b as u16
}
pub fn ld_x(d: u8) -> u16 {
    rd_op(0x900C, d)
}
pub fn ld_x_mais(d: u8) -> u16 {
    rd_op(0x900D, d)
}
pub fn ld_menos_x(d: u8) -> u16 {
    rd_op(0x900E, d)
}
pub fn ld_y_mais(d: u8) -> u16 {
    rd_op(0x9009, d)
}
pub fn ld_menos_y(d: u8) -> u16 {
    rd_op(0x900A, d)
}
pub fn ld_z_mais(d: u8) -> u16 {
    rd_op(0x9001, d)
}
pub fn ld_menos_z(d: u8) -> u16 {
    rd_op(0x9002, d)
}
pub fn st_x(r: u8) -> u16 {
    rd_op(0x920C, r)
}
pub fn st_x_mais(r: u8) -> u16 {
    rd_op(0x920D, r)
}
pub fn st_menos_x(r: u8) -> u16 {
    rd_op(0x920E, r)
}
pub fn st_y_mais(r: u8) -> u16 {
    rd_op(0x9209, r)
}
pub fn st_z_mais(r: u8) -> u16 {
    rd_op(0x9201, r)
}
fn disp(q: u8) -> u16 {
    ((q & 7) as u16) | (((q & 0x18) as u16) << 7) | (((q & 0x20) as u16) << 8)
}
/// LDD Rd,Y+q.
pub fn ldd_y(d: u8, q: u8) -> u16 {
    0x8008 | disp(q) | ((d as u16) << 4)
}
pub fn std_y(q: u8, r: u8) -> u16 {
    0x8208 | disp(q) | ((r as u16) << 4)
}
pub fn ldd_z(d: u8, q: u8) -> u16 {
    0x8000 | disp(q) | ((d as u16) << 4)
}
pub fn std_z(q: u8, r: u8) -> u16 {
    0x8200 | disp(q) | ((r as u16) << 4)
}
pub fn lpm_z(d: u8) -> u16 {
    rd_op(0x9004, d)
}
pub fn lpm_z_mais(d: u8) -> u16 {
    rd_op(0x9005, d)
}
pub const LPM_R0: u16 = 0x95C8;
pub const RET: u16 = 0x9508;
pub const RETI: u16 = 0x9518;
pub const SEI: u16 = 0x9478;
pub const CLI: u16 = 0x94F8;
pub const SEC: u16 = 0x9408;
pub const CLC: u16 = 0x9488;
pub const SLEEP: u16 = 0x9588;
pub const IJMP: u16 = 0x9409;
pub const ICALL: u16 = 0x9509;

// Endereços de E/S (instruções IN/OUT/SBI/CBI) dos registradores de uso comum.
pub const IO_PINB: u8 = 0x03;
pub const IO_DDRB: u8 = 0x04;
pub const IO_PORTB: u8 = 0x05;
pub const IO_PINC: u8 = 0x06;
pub const IO_DDRC: u8 = 0x07;
pub const IO_PORTC: u8 = 0x08;
pub const IO_PIND: u8 = 0x09;
pub const IO_DDRD: u8 = 0x0A;
pub const IO_PORTD: u8 = 0x0B;
pub const IO_SREG: u8 = 0x3F;
pub const IO_SPL: u8 = 0x3D;
pub const IO_SPH: u8 = 0x3E;

/// Cria um MCU a 16 MHz com o programa carregado.
pub fn carregar(p: &Prog) -> Atmega328p {
    let mut m = Atmega328p::novo();
    m.carregar_binario(&p.bytes()).unwrap();
    m
}

/// Executa `n` instruções e devolve o MCU.
pub fn rodar(p: &Prog, n: usize) -> Atmega328p {
    let mut m = carregar(p);
    for _ in 0..n {
        m.passo();
    }
    m
}

/// Atalho: programa só com palavras.
pub fn prog(ws: &[u16]) -> Prog {
    Prog(ws.to_vec())
}

/// Monta um programa com tabela de vetores de interrupção do ATmega328P (26 vetores de 2 palavras).
///
/// `vetores` liga o número do vetor ao código do manipulador. O código principal começa na palavra
/// 52, logo depois da tabela; os manipuladores vêm depois do principal. Cada slot da tabela tem um
/// RJMP para o destino (os manipuladores ficam perto o bastante).
pub fn com_vetores(vetores: &[(usize, Prog)], principal: &Prog) -> Prog {
    let mut tabela = vec![0u16; 52];
    let mut corpo = principal.0.clone();
    let mut destinos = Vec::new();
    for (n, h) in vetores {
        destinos.push((*n, 52 + corpo.len()));
        corpo.extend_from_slice(&h.0);
    }
    tabela[0] = rjmp(51);
    for (n, dest) in destinos {
        let slot = n * 2;
        tabela[slot] = rjmp(dest as i16 - (slot as i16 + 1));
    }
    tabela.extend(corpo);
    Prog(tabela)
}

/// Escreve `valor` no registrador de dados `addr` (via r16): LDI + STS.
pub fn escrever(p: Prog, addr: u16, valor: u8) -> Prog {
    p.p(ldi(16, valor)).sts(addr, 16)
}
