//! Firmware de amostra montado à mão, para testes e demonstrações.
//!
//! Não há toolchain Xtensa no repositório nem exemplo de GPIO com licença livre pré-compilado
//! no esp32sim (só o hello_world). Então o programa "pisca um pino" é escrito aqui, instrução por
//! instrução (código do próprio projeto, MIT OR Apache-2.0), e embrulhado num ELF mínimo.
//!
//! O programa roda direto da IRAM (`0x40080400`), sem ROM nem bootloader:
//!
//! ```text
//!         l32r   a2, GPIO_BASE        ; 0x3FF44000
//!         l32r   a3, MASCARA          ; 1 << pino
//!         s32i   a3, a2, 0x24         ; GPIO_ENABLE_W1TS: pino vira saída
//! laco:   s32i   a3, a2, 0x08         ; GPIO_OUT_W1TS: nível alto
//!         movi   a4, ESPERA
//! e1:     addi   a4, a4, -1
//!         bnez   a4, e1
//!         s32i   a3, a2, 0x0C         ; GPIO_OUT_W1TC: nível baixo
//!         movi   a4, ESPERA
//! e2:     addi   a4, a4, -1
//!         bnez   a4, e2
//!         j      laco
//! ```

/// Onde o programa é carregado (IRAM do ESP32 clássico).
pub const ENDERECO_BLINK: u32 = 0x4008_0400;
/// Base dos registradores de GPIO do ESP32 clássico.
const GPIO_BASE: u32 = 0x3FF4_4000;

const fn l32r(t: u8, imm16: i16) -> [u8; 3] {
    let i = imm16 as u16;
    [(t << 4) | 0x1, (i & 0xFF) as u8, (i >> 8) as u8]
}
const fn movi(t: u8, imm12: u16) -> [u8; 3] {
    [
        (t << 4) | 0x2,
        0xA0 | ((imm12 >> 8) & 0xF) as u8,
        (imm12 & 0xFF) as u8,
    ]
}
const fn s32i(t: u8, s: u8, deslocamento: u16) -> [u8; 3] {
    [(t << 4) | 0x2, 0x60 | s, (deslocamento / 4) as u8]
}
const fn addi(t: u8, s: u8, imm8: i8) -> [u8; 3] {
    [(t << 4) | 0x2, 0xC0 | s, imm8 as u8]
}
const fn bnez(s: u8, imm12: i16) -> [u8; 3] {
    let i = (imm12 as u16) & 0xFFF;
    [0x56, (((i & 0xF) as u8) << 4) | s, (i >> 4) as u8]
}
const fn salto(imm18: i32) -> [u8; 3] {
    let palavra = (((imm18 as u32) & 0x3_FFFF) << 6) | 0x6;
    [palavra as u8, (palavra >> 8) as u8, (palavra >> 16) as u8]
}

/// Programa que pisca o `pino` (0 a 31) do ESP32 clássico, com `espera` voltas de 2 instruções em
/// cada metade do período (`espera` de 1 a 2047). Devolve os bytes e o ponto de entrada.
pub fn programa_blink(pino: u8, espera: u16) -> (Vec<u8>, u32) {
    assert!(pino < 32, "o programa de amostra só usa GPIO0 a GPIO31");
    assert!((1..=2047).contains(&espera));
    let mut c: Vec<u8> = Vec::new();
    c.extend_from_slice(&GPIO_BASE.to_le_bytes()); // +0: literal base
    c.extend_from_slice(&(1u32 << pino).to_le_bytes()); // +4: literal máscara
    assert_eq!(c.len(), 8);
    // l32r busca ((pc + 3) & !3) + imm * 4, para trás.
    c.extend(l32r(2, -2)); // +8: base +8, alvo +0
    c.extend(l32r(3, -2)); // +11: base +12, alvo +4
    c.extend(s32i(3, 2, 0x24)); // +14
    let laco = c.len() as i32; // +17
    c.extend(s32i(3, 2, 0x08));
    c.extend(movi(4, espera));
    c.extend(addi(4, 4, -1));
    c.extend(bnez(4, -7));
    c.extend(s32i(3, 2, 0x0C));
    c.extend(movi(4, espera));
    c.extend(addi(4, 4, -1));
    c.extend(bnez(4, -7));
    let aqui = c.len() as i32;
    c.extend(salto(laco - (aqui + 4)));
    (c, ENDERECO_BLINK + 8)
}

/// ELF32 mínimo de Xtensa com os segmentos `(endereço, bytes, tamanho_na_memória)`.
pub fn elf_minimo(entrada: u32, segmentos: &[(u32, &[u8], u32)]) -> Vec<u8> {
    let n = segmentos.len();
    let mut f = vec![0u8; 52 + 32 * n];
    f[..4].copy_from_slice(b"\x7fELF");
    f[4] = 1; // 32 bits
    f[5] = 1; // little-endian
    f[6] = 1;
    f[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    f[18..20].copy_from_slice(&94u16.to_le_bytes()); // Xtensa
    f[20..24].copy_from_slice(&1u32.to_le_bytes());
    f[24..28].copy_from_slice(&entrada.to_le_bytes());
    f[28..32].copy_from_slice(&52u32.to_le_bytes()); // phoff
    f[40..42].copy_from_slice(&52u16.to_le_bytes()); // ehsize
    f[42..44].copy_from_slice(&32u16.to_le_bytes()); // phentsize
    f[44..46].copy_from_slice(&(n as u16).to_le_bytes());
    let mut desloc = f.len();
    for (i, (end, dados, memsz)) in segmentos.iter().enumerate() {
        let p = 52 + 32 * i;
        f[p..p + 4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
        f[p + 4..p + 8].copy_from_slice(&(desloc as u32).to_le_bytes());
        f[p + 8..p + 12].copy_from_slice(&end.to_le_bytes());
        f[p + 12..p + 16].copy_from_slice(&end.to_le_bytes());
        f[p + 16..p + 20].copy_from_slice(&(dados.len() as u32).to_le_bytes());
        f[p + 20..p + 24].copy_from_slice(&memsz.to_le_bytes());
        f[p + 24..p + 28].copy_from_slice(&7u32.to_le_bytes()); // RWX
        desloc += dados.len();
    }
    for (_, dados, _) in segmentos {
        f.extend_from_slice(dados);
    }
    f
}

/// ELF do programa que pisca `pino` (ver [`programa_blink`]).
pub fn elf_blink(pino: u8, espera: u16) -> Vec<u8> {
    let (codigo, entrada) = programa_blink(pino, espera);
    elf_minimo(entrada, &[(ENDERECO_BLINK, &codigo, codigo.len() as u32)])
}
