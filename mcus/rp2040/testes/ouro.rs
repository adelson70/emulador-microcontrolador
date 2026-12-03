//! Testes de ouro do RP2040: programas Thumb montados à mão (ver `montador.rs`), rodados no
//! emulador. Cobrem o conjunto Thumb do ARMv6-M, exceções, SysTick, GPIO, UART, TIMER, relógios,
//! UF2 e reset por watchdog.

mod montador;

use mcu_rp2040::gpio::EstadoPino;
use mcu_rp2040::{sha256_hex, uf2, Erro, Parada, Rp2040};
use montador::{Montado, Montador};

const A: u32 = 0x2000_0000;
const PS_1MS: u64 = 1_000_000_000;

// ------------------------------------------------------------------ utilidades

/// Programa em SRAM em `A`, pilha em `A + 0x1800`. Roda até um `BKPT` (ou 10 000 passos).
fn sram(prog: &[u16], ini: impl FnOnce(&mut Rp2040)) -> (Rp2040, Parada) {
    let mut p = Rp2040::novo();
    let bytes: Vec<u8> = prog.iter().flat_map(|h| h.to_le_bytes()).collect();
    p.carregar_em(A, &bytes).unwrap();
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x1800;
    ini(&mut p);
    let r = p.executar_passos(10_000);
    (p, r)
}

/// Igual a `sram`, mas exige que pare em `BKPT #0`.
fn rodar(prog: &[u16], ini: impl FnOnce(&mut Rp2040)) -> Rp2040 {
    let mut v = prog.to_vec();
    v.push(0xbe00);
    let (p, r) = sram(&v, ini);
    assert_eq!(
        r,
        Parada::Breakpoint(0),
        "o programa não chegou ao BKPT final"
    );
    p
}

fn alu(op: u16, rd: u16, rm: u16) -> u16 {
    0x4000 | op << 6 | rm << 3 | rd
}

fn flags(p: &Rp2040) -> (bool, bool, bool, bool) {
    (p.cpu.n, p.cpu.z, p.cpu.c, p.cpu.v)
}

/// Imagem da flash: boot2 vazio (256 bytes), tabela de vetores em 0x100, código em 0x200.
fn imagem_flash(m: &Montador, vetores: &[(usize, &str)]) -> Vec<u8> {
    let montado: Montado = m.montar(0x1000_0200);
    let mut img = vec![0u8; 0x200];
    let mut palavra =
        |i: usize, v: u32| img[0x100 + i * 4..0x104 + i * 4].copy_from_slice(&v.to_le_bytes());
    palavra(0, A + 0x42000);
    palavra(1, montado.endereco("inicio") | 1);
    for (i, r) in vetores {
        palavra(*i, montado.endereco(r) | 1);
    }
    img.extend_from_slice(&montado.bytes);
    img
}

fn pico_com(img: &[u8]) -> Rp2040 {
    let mut p = Rp2040::novo();
    p.carregar_binario(img).unwrap();
    p.reiniciar().unwrap();
    p
}

// ------------------------------------------------------------ programas inteiros

fn programa_blink() -> Vec<u8> {
    let mut m = Montador::novo();
    m.rotulo("inicio")
        .ldr_lit(0, 0x4000_c000) // RESETS
        .movs(1, 0)
        .str_i(1, 0, 0) // tira tudo do reset
        .ldr_lit(0, 0x4001_40cc) // IO_BANK0 GPIO25_CTRL
        .movs(1, 5)
        .str_i(1, 0, 0) // FUNCSEL = SIO
        .ldr_lit(0, 0xd000_0000) // SIO
        .ldr_lit(1, 1 << 25)
        .str_i(1, 0, 9) // GPIO_OE_SET
        .rotulo("laco")
        .str_i(1, 0, 7) // GPIO_OUT_XOR
        .ldr_lit(2, 1000)
        .rotulo("atraso")
        .subs_i(2, 1)
        .bcc(1, "atraso")
        .b("laco");
    imagem_flash(&m, &[])
}

#[test]
fn pisca_gpio25() {
    let img = programa_blink();
    let mut p = pico_com(&img);
    assert_eq!(p.executar_ate_ps(PS_1MS / 5), Parada::Tempo);
    let ev: Vec<_> = p
        .tomar_eventos_pino()
        .into_iter()
        .filter(|e| e.pino == 25)
        .collect();
    assert!(ev.len() >= 6, "esperava várias trocas, vieram {}", ev.len());
    // primeiro vira saída em nível baixo; depois alterna
    assert_eq!(ev[0].estado, EstadoPino::Baixo);
    for par in ev.windows(2) {
        assert_ne!(par[0].estado, par[1].estado);
    }
    // meio período: ~1000 voltas de (SUBS 1 ciclo + BNE 2 ciclos) = ~24 µs a 125 MHz
    let intervalos: Vec<u64> = ev
        .windows(2)
        .skip(1)
        .map(|p| p[1].tempo_ps - p[0].tempo_ps)
        .collect();
    for i in &intervalos {
        assert!(
            (23_000_000..26_000_000).contains(i),
            "intervalo fora do esperado: {i} ps"
        );
    }
    let (min, max) = (
        intervalos.iter().min().unwrap(),
        intervalos.iter().max().unwrap(),
    );
    assert!(max - min <= 40_000, "intervalos irregulares: {min}..{max}");
}

#[test]
fn pisca_por_uf2_e_por_binario_igual() {
    let img = programa_blink();
    let uf2_bytes = uf2::montar(0x1000_0000, &img);
    let mut a = Rp2040::novo();
    assert_eq!(a.carregar_uf2(&uf2_bytes).unwrap(), img.len().div_ceil(256));
    a.reiniciar().unwrap();
    let mut b = pico_com(&img);
    a.executar_ate_ps(PS_1MS / 10);
    b.executar_ate_ps(PS_1MS / 10);
    assert_eq!(a.tomar_eventos_pino(), b.tomar_eventos_pino());
    assert_eq!(a.cpu.pc(), b.cpu.pc());
}

#[test]
fn pino_aplicado_pelo_circuito_aparece_no_gpio_in() {
    let mut p = Rp2040::novo();
    // GPIO4 como SIO, entrada
    p.bus.escrever32(0x4001_4000 + 4 * 8 + 4, 5);
    assert_eq!(p.bus.ler32(0xd000_0004) & (1 << 4), 0);
    p.aplicar_pino(4, true);
    assert_eq!(p.bus.ler32(0xd000_0004) & (1 << 4), 1 << 4);
    // pull-up nunca vira evento de saída
    assert!(p.tomar_eventos_pino().is_empty());
}

#[test]
fn uart_imprime_ola() {
    let mut m = Montador::novo();
    m.rotulo("inicio")
        .ldr_lit(0, 0x4000_c000)
        .movs(1, 0)
        .str_i(1, 0, 0) // RESETS = 0
        .ldr_lit(0, 0x4003_4000) // UART0
        .ldr_lit(1, 67)
        .str_i(1, 0, 9) // IBRD
        .ldr_lit(1, 52)
        .str_i(1, 0, 10) // FBRD
        .ldr_lit(1, 0x301)
        .str_i(1, 0, 12) // CR = UARTEN | TXE | RXE
        .adr(1, "txt")
        .rotulo("laco")
        .ldrb_i(2, 1, 0)
        .cmp_i(2, 0)
        .bcc(0, "fim")
        .rotulo("espera")
        .ldr_i(3, 0, 6) // FR
        .movs(4, 0x20) // TXFF
        .tst(3, 4)
        .bcc(1, "espera")
        .str_i(2, 0, 0) // DR
        .adds_i(1, 1)
        .b("laco")
        .rotulo("fim")
        .bkpt(0)
        .dados("txt", b"Ola\0");
    let mut p = pico_com(&imagem_flash(&m, &[]));
    assert_eq!(p.executar_passos(10_000), Parada::Breakpoint(0));
    assert_eq!(p.uart_saida(0), b"Ola");
    assert!(p.uart_saida(1).is_empty());
    let baud = p.bus.uart[0].baud(p.bus.clk_peri);
    assert!((115_000..115_400).contains(&baud), "baud {baud}");
    assert_eq!(p.bus.uart[0].bits_por_palavra(), 5);
}

#[test]
fn uart_recebe_byte_e_gera_irq() {
    let mut p = Rp2040::novo();
    p.bus.escrever32(0x4003_4000 + 0x30, 0x301);
    p.bus.escrever32(0x4003_4000 + 0x38, 1 << 4); // IMSC: RX
    p.bus.escrever32(0xe000_e100, 1 << 20); // NVIC: UART0
    assert_eq!(p.bus.nvic.pendentes() & (1 << 20), 0);
    p.uart_receber(0, b'x');
    assert_ne!(p.bus.nvic.pendentes() & (1 << 20), 0);
    assert_eq!(p.bus.ler32(0x4003_4000) & 0xff, u32::from(b'x'));
    assert_eq!(
        p.bus.nvic.pendentes() & (1 << 20),
        0,
        "ler o FIFO limpa a linha"
    );
}

#[test]
fn systick_conta_e_o_nucleo_dorme_no_wfi() {
    let mut m = Montador::novo();
    m.rotulo("inicio")
        .ldr_lit(0, 0xe000_e000)
        .ldr_lit(1, 12_499)
        .str_i(1, 0, 5) // SYST_RVR: 12 500 ciclos = 100 µs
        .movs(1, 0)
        .str_i(1, 0, 6) // SYST_CVR
        .movs(1, 7)
        .str_i(1, 0, 4) // SYST_CSR: enable | tickint | clock do processador
        .rotulo("laco")
        .wfi()
        .b("laco")
        .rotulo("tratador")
        .ldr_lit(0, A)
        .ldr_i(1, 0, 0)
        .adds_i(1, 1)
        .str_i(1, 0, 0)
        .bx(14);
    let mut p = pico_com(&imagem_flash(&m, &[(15, "tratador")]));
    assert_eq!(p.executar_ate_ps(PS_1MS), Parada::Tempo);
    let ticks = p.bus.ler32(A);
    assert!((9..=10).contains(&ticks), "ticks = {ticks}");
    assert!(
        p.cpu.ciclos * 10 < p.bus.ciclos_total,
        "o núcleo deveria dormir quase todo o tempo"
    );
    assert_eq!(p.cpu.ipsr, 0);
}

#[test]
fn alarme_do_timer_chama_irq_uma_vez() {
    let mut m = Montador::novo();
    m.rotulo("inicio")
        .ldr_lit(0, 0xe000_e100)
        .movs(1, 1)
        .str_i(1, 0, 0) // NVIC ISER: TIMER_IRQ_0
        .ldr_lit(0, 0x4005_4000)
        .movs(1, 1)
        .str_i(1, 0, 14) // INTE (0x38): alarme 0
        .ldr_i(1, 0, 10) // TIMERAWL (0x28)
        .adds_i(1, 100)
        .str_i(1, 0, 4) // ALARM0 (0x10): daqui a 100 µs
        .rotulo("laco")
        .wfi()
        .b("laco")
        .rotulo("tratador")
        .ldr_lit(0, 0x4005_4000)
        .movs(1, 1)
        .str_i(1, 0, 13) // INTR (0x34): limpa o alarme
        .ldr_lit(0, A)
        .ldr_i(1, 0, 0)
        .adds_i(1, 1)
        .str_i(1, 0, 0)
        .bx(14);
    let mut p = pico_com(&imagem_flash(&m, &[(16, "tratador")]));
    p.executar_ate_ps(PS_1MS);
    assert_eq!(p.bus.ler32(A), 1);
    let us = p.bus.ler32(0x4005_400c);
    assert!((999..=1001).contains(&us), "TIMELR = {us}");
}

#[test]
fn watchdog_reinicia_e_preserva_scratch_e_sram() {
    let mut m = Montador::novo();
    m.rotulo("inicio").b("inicio");
    let mut p = pico_com(&imagem_flash(&m, &[]));
    p.bus.escrever32(A + 0x100, 0xcafe_f00d);
    p.bus.escrever32(0x4005_800c, 0x1234_5678); // SCRATCH0
    p.bus.escrever32(0x4005_8004, 100); // LOAD: 100 contagens de 0,5 µs
    p.bus.escrever32(0x4005_8000, 1 << 30); // CTRL: ENABLE
    p.executar_ate_ps(PS_1MS);
    assert_eq!(p.resets_watchdog, 1);
    assert_eq!(p.bus.ler32(0x4005_800c), 0x1234_5678);
    assert_eq!(p.bus.ler32(A + 0x100), 0xcafe_f00d);
    assert_ne!(p.bus.ler32(0x4005_8008) & 1, 0, "REASON: timer");
    assert!(p.tempo_ps() >= PS_1MS, "a hora não volta atrás");
}

// ------------------------------------------------------------- conjunto Thumb

#[test]
fn deslocamentos_e_somas() {
    // LSLS por imediato
    let p = rodar(&[0x20c8, 0x0081], |_| {});
    assert_eq!(p.cpu.r[1], 800);
    // LSRS/ASRS #0 significam deslocar 32
    let p = rodar(&[0x2001, 0x07c0, 0x1001, 0x0802], |_| {});
    assert_eq!((p.cpu.r[1], p.cpu.r[2]), (0xffff_ffff, 0));
    assert!(p.cpu.c && p.cpu.z);
    // ADDS com vai-um
    let p = rodar(&[0x2000, alu(15, 0, 0), 0x2101, 0x1842], |_| {});
    assert_eq!(p.cpu.r[2], 0);
    assert_eq!(flags(&p), (false, true, true, false));
    // ADDS com estouro com sinal
    let p = rodar(&[0x2001, 0x07c0, 0x3801, 0x2101, 0x1842], |_| {});
    assert_eq!(p.cpu.r[2], 0x8000_0000);
    assert_eq!(flags(&p), (true, false, false, true));
    // SUBS com empréstimo
    let p = rodar(&[0x2005, 0x2107, 0x1a42], |_| {});
    assert_eq!(p.cpu.r[2], 0xffff_fffe);
    assert_eq!(flags(&p), (true, false, false, false));
    // ADDS/SUBS imediato de 3 bits
    let p = rodar(&[0x200a, 0x1dc1, 0x1ec2], |_| {});
    assert_eq!((p.cpu.r[1], p.cpu.r[2]), (17, 7));
    // CMP / ADDS / SUBS imediato de 8 bits
    let p = rodar(&[0x2005, 0x2805], |_| {});
    assert_eq!(flags(&p), (false, true, true, false));
    let p = rodar(&[0x2064, 0x30c8, 0x3846], |_| {});
    assert_eq!(p.cpu.r[0], 100 + 200 - 70);
}

#[test]
fn operacoes_da_ula() {
    // (op, r0, r1, carry de entrada, r0 esperado, n z c esperados se houver)
    #[allow(clippy::type_complexity)]
    let casos: &[(u16, u32, u32, bool, u32, Option<(bool, bool, bool)>)] = &[
        (0, 0xf0, 0x3c, false, 0x30, Some((false, false, false))), // ANDS
        (1, 0xf0, 0x3c, false, 0xcc, None),                        // EORS
        (2, 1, 4, false, 16, None),                                // LSLS
        (2, 1, 32, false, 0, Some((false, true, true))),
        (2, 1, 33, false, 0, Some((false, true, false))),
        (3, 0x80, 4, false, 8, None), // LSRS
        (3, 0x8000_0000, 32, false, 0, Some((false, true, true))),
        (
            4,
            0x8000_0000,
            4,
            false,
            0xf800_0000,
            Some((true, false, false)),
        ), // ASRS
        (
            4,
            0x8000_0000,
            40,
            false,
            0xffff_ffff,
            Some((true, false, true)),
        ),
        (5, 1, 2, true, 4, None), // ADCS
        (5, 0xffff_ffff, 0, true, 0, Some((false, true, true))),
        (6, 5, 2, true, 3, None), // SBCS
        (6, 5, 2, false, 2, None),
        (
            7,
            0x1234_5678,
            8,
            false,
            0x7812_3456,
            Some((false, false, false)),
        ), // RORS
        (
            7,
            0x1234_5678,
            0,
            true,
            0x1234_5678,
            Some((false, false, true)),
        ),
        (8, 0x80, 0x80, false, 0x80, Some((false, false, false))), // TST (r0 não muda)
        (8, 0x01, 0x80, false, 0x01, Some((false, true, false))),
        (9, 0, 5, false, 0xffff_fffb, Some((true, false, false))), // RSBS (NEGS)
        (10, 5, 5, false, 5, Some((false, true, true))),           // CMP
        (
            11,
            0xffff_ffff,
            1,
            false,
            0xffff_ffff,
            Some((false, true, true)),
        ), // CMN
        (12, 0xf0, 0x0f, false, 0xff, None),                       // ORRS
        (13, 0x10000, 0x10001, false, 0x0001_0000, None),          // MULS (32 bits baixos)
        (13, 7, 6, false, 42, None),
        (14, 0xff, 0x0f, false, 0xf0, None), // BICS
        (15, 0, 0, false, 0xffff_ffff, Some((true, false, false))), // MVNS
    ];
    for &(op, a, b, cin, esperado, nzc) in casos {
        let p = rodar(&[alu(op, 0, 1)], |p| {
            p.cpu.r[0] = a;
            p.cpu.r[1] = b;
            p.cpu.c = cin;
        });
        assert_eq!(p.cpu.r[0], esperado, "op {op} com {a:#x}, {b:#x}");
        if let Some((n, z, c)) = nzc {
            assert_eq!(
                (p.cpu.n, p.cpu.z, p.cpu.c),
                (n, z, c),
                "flags da op {op} com {a:#x}, {b:#x}"
            );
        }
    }
}

#[test]
fn registradores_altos_bx_e_blx() {
    // MOV r8,r0 ; MOVS r1,#1 ; ADD r8,r1 ; MOV r2,r8 ; CMP r8,r2 ; MOV r3,pc
    let p = rodar(&[0x4680, 0x2101, 0x4488, 0x4642, 0x4590, 0x467b], |p| {
        p.cpu.r[0] = 0x11
    });
    assert_eq!(p.cpu.r[8], 0x12);
    assert_eq!(p.cpu.r[2], 0x12);
    assert!(p.cpu.z);
    assert_eq!(
        p.cpu.r[3],
        A + 10 + 4,
        "ler PC dá o endereço da instrução + 4"
    );
    // MOV sp,r0 alinha em 4
    let p = rodar(&[0x4685], |p| p.cpu.r[0] = 0x2000_1003);
    assert_eq!(p.cpu.sp(), 0x2000_1000);
    // BX
    let p = rodar(&[0x4700, 0xbe01], |p| p.cpu.r[0] = (A + 4) | 1);
    assert_eq!(p.cpu.pc(), A + 6);
    // BLX
    let p = rodar(&[0x4780, 0xbe01], |p| p.cpu.r[0] = (A + 4) | 1);
    assert_eq!(p.cpu.lr(), (A + 2) | 1);
}

#[test]
fn leituras_e_escritas() {
    let base = A + 0x1000;
    // palavra, byte, meia-palavra com imediato
    let p = rodar(
        &[
            0x215a, 0x6041, 0x6842, // STR/LDR r1 -> r2 em [r0,#4]
            0x7241, 0x7a43, // STRB/LDRB em [r0,#9]
            0x80c1, 0x88c4, // STRH/LDRH em [r0,#6]
        ],
        |p| p.cpu.r[0] = base,
    );
    assert_eq!((p.cpu.r[2], p.cpu.r[3], p.cpu.r[4]), (0x5a, 0x5a, 0x5a));
    // por registrador, com extensão de sinal
    let p = rodar(
        &[
            0x215a, 0x2508, 0x5141, 0x5946, // STR/LDR [r0,r5]
            0x2180, 0x5541, 0x5747, // STRB 0x80; LDRSB
            0x2180, 0x0209, 0x5341, 0x5f42, // r1 = 0x8000; STRH; LDRSH
        ],
        |p| p.cpu.r[0] = base,
    );
    assert_eq!(p.cpu.r[6], 0x5a);
    assert_eq!(p.cpu.r[7], 0xffff_ff80);
    assert_eq!(p.cpu.r[2], 0xffff_8000);
    // relativo à pilha
    let p = rodar(&[0x2155, 0x9101, 0x9b01], |_| {});
    assert_eq!(p.cpu.r[3], 0x55);
    assert_eq!(p.bus.sram[0x1804], 0x55);
    // LDR literal: lê a palavra em A+4
    let p = rodar(&[0x4800, 0xe001, 0xbeef, 0xdead], |_| {});
    assert_eq!(p.cpu.r[0], 0xdead_beef);
}

#[test]
fn pilha_adr_e_extensoes() {
    // SUB sp,#16 ; ADD sp,#8 ; ADD r0,sp,#16
    let p = rodar(&[0xb084, 0xb002, 0xa804], |_| {});
    assert_eq!(p.cpu.sp(), A + 0x17f8);
    assert_eq!(p.cpu.r[0], A + 0x17f8 + 16);
    // ADR r1,#0 na posição 0: (PC+4)&~3
    let p = rodar(&[0xa100], |_| {});
    assert_eq!(p.cpu.r[1], A + 4);
    // extensões e inversão de bytes
    let p = rodar(
        &[0xb201, 0xb242, 0xb283, 0xb2c4, 0xba05, 0xba46, 0xbac7],
        |p| p.cpu.r[0] = 0x8081_8283,
    );
    assert_eq!(p.cpu.r[1], 0xffff_8283); // SXTH
    assert_eq!(p.cpu.r[2], 0xffff_ff83); // SXTB
    assert_eq!(p.cpu.r[3], 0x8283); // UXTH
    assert_eq!(p.cpu.r[4], 0x83); // UXTB
    assert_eq!(p.cpu.r[5], 0x8382_8180); // REV
    assert_eq!(p.cpu.r[6], 0x8180_8382); // REV16
    assert_eq!(p.cpu.r[7], 0xffff_8382); // REVSH
}

#[test]
fn push_pop_stmia_ldmia() {
    let p = rodar(&[0xb430, 0xbc03], |p| {
        p.cpu.r[4] = 0x44;
        p.cpu.r[5] = 0x55;
    });
    assert_eq!((p.cpu.r[0], p.cpu.r[1]), (0x44, 0x55));
    assert_eq!(p.cpu.sp(), A + 0x1800);
    assert_eq!(
        p.bus.sram[0x17f8], 0x44,
        "o menor registrador fica no menor endereço"
    );
    // PUSH {lr} ; POP {pc}
    let (p, r) = sram(&[0xb500, 0xbd00, 0xbe01, 0xbe01, 0xbe00], |p| {
        p.cpu.r[14] = (A + 8) | 1
    });
    assert_eq!(r, Parada::Breakpoint(0));
    assert_eq!(p.cpu.sp(), A + 0x1800);
    // STMIA r0!,{r1,r2} ; LDMIA r3!,{r4,r5}
    let base = A + 0x1000;
    let p = rodar(&[0xc006, 0xcb30], |p| {
        p.cpu.r[0] = base;
        p.cpu.r[1] = 0x11;
        p.cpu.r[2] = 0x22;
        p.cpu.r[3] = base;
    });
    assert_eq!(p.cpu.r[0], base + 8);
    assert_eq!((p.cpu.r[4], p.cpu.r[5]), (0x11, 0x22));
    assert_eq!(p.cpu.r[3], base + 8);
    // LDMIA com a base na lista: sem escrita de volta
    let p = rodar(&[0xcb18], |p| {
        p.cpu.r[3] = base;
        p.bus.escrever32(base, 0xabcd);
        p.bus.escrever32(base + 4, 0x77);
    });
    assert_eq!((p.cpu.r[3], p.cpu.r[4]), (0xabcd, 0x77));
}

#[test]
fn condicoes_de_desvio() {
    // cond, (n, z, c, v), toma o desvio?
    #[allow(clippy::type_complexity)]
    let casos: &[(u16, (bool, bool, bool, bool), bool)] = &[
        (0, (false, true, false, false), true), // EQ
        (0, (false, false, false, false), false),
        (1, (false, false, false, false), true), // NE
        (2, (false, false, true, false), true),  // CS
        (3, (false, false, true, false), false), // CC
        (4, (true, false, false, false), true),  // MI
        (5, (true, false, false, false), false), // PL
        (6, (false, false, false, true), true),  // VS
        (7, (false, false, false, true), false), // VC
        (8, (false, false, true, false), true),  // HI
        (8, (false, true, true, false), false),
        (9, (false, true, true, false), true),  // LS
        (10, (true, false, false, true), true), // GE
        (10, (true, false, false, false), false),
        (11, (true, false, false, false), true),  // LT
        (12, (false, false, false, false), true), // GT
        (12, (false, true, false, false), false),
        (13, (false, true, false, false), true), // LE
    ];
    for &(cond, (n, z, c, v), toma) in casos {
        // o desvio pula exatamente a instrução seguinte (MOVS r1,#1)
        let p = rodar(&[0xd000 | cond << 8, 0x2101], |p| {
            p.cpu.n = n;
            p.cpu.z = z;
            p.cpu.c = c;
            p.cpu.v = v;
        });
        assert_eq!(
            p.cpu.r[1] == 0,
            toma,
            "cond {cond} com nzcv = {n} {z} {c} {v}"
        );
    }
    // B incondicional
    let p = rodar(&[0xe000, 0x2101], |_| {});
    assert_eq!(p.cpu.r[1], 0);
}

#[test]
fn bl_para_frente_e_para_tras() {
    let mut m = Montador::novo();
    m.b("inicio")
        .rotulo("soma7")
        .adds_i(0, 7)
        .bx(14)
        .rotulo("inicio")
        .movs(0, 0)
        .bl("soma7") // para trás
        .bl("dobra") // para frente
        .bkpt(0)
        .rotulo("dobra")
        .adds_i(0, 0)
        .lsls_i(0, 0, 1)
        .bx(14);
    let mut p = Rp2040::novo();
    let montado = m.montar(A);
    p.carregar_em(A, &montado.bytes).unwrap();
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x1800;
    assert_eq!(p.executar_passos(100), Parada::Breakpoint(0));
    assert_eq!(p.cpu.r[0], 14);
}

#[test]
fn msr_mrs_cps_barreiras_e_dicas() {
    let p = rodar(
        &[
            0x2001, 0xf380, 0x8810, // MOVS r0,#1 ; MSR PRIMASK,r0
            0xf3ef, 0x8110, // MRS r1,PRIMASK
            0xb662, 0xf3ef, 0x8210, // CPSIE i ; MRS r2,PRIMASK
            0xb672, 0xf3ef, 0x8310, // CPSID i ; MRS r3,PRIMASK
            0xf3ef, 0x8408, // MRS r4,MSP
            0xf3bf, 0x8f4f, 0xf3bf, 0x8f5f, 0xf3bf, 0x8f6f, // DSB, DMB, ISB
            0xbf00, 0xbf10, 0xbf40, 0xbf20, // NOP, YIELD, SEV, WFE (o SEV deixa passar)
        ],
        |_| {},
    );
    assert_eq!((p.cpu.r[1], p.cpu.r[2], p.cpu.r[3]), (1, 0, 1));
    assert_eq!(p.cpu.r[4], A + 0x1800);
    assert!(p.cpu.primask);
}

#[test]
fn wfe_sem_evento_dorme_e_acorda_com_irq_mesmo_mascarada() {
    // WFE sem SEV: dorme. Um pendsv pendente acorda (mesmo com PRIMASK).
    let mut p = Rp2040::novo();
    p.carregar_em(A, &[0x72, 0xb6, 0x20, 0xbf, 0x01, 0x21, 0x00, 0xbe])
        .unwrap(); // cpsid i ; wfe ; movs r1,#1 ; bkpt
    p.cpu.definir_pc(A);
    p.executar_passos(2);
    assert!(p.cpu.espera);
    p.executar_ate_ps(PS_1MS);
    assert!(p.cpu.espera, "nada acorda: segue dormindo");
    p.bus.escrever32(0xe000_ed04, 1 << 28); // ICSR.PENDSVSET
    assert_eq!(p.executar_passos(5), Parada::Breakpoint(0));
    assert_eq!(p.cpu.r[1], 1);
}

#[test]
fn excecao_svc_entra_e_volta() {
    let setup = |p: &mut Rp2040, handler: &[u16]| {
        let bytes: Vec<u8> = handler.iter().flat_map(|h| h.to_le_bytes()).collect();
        p.carregar_em(A + 0x200, &bytes).unwrap();
        p.bus.escrever32(A + 0x100 + 4 * 11, (A + 0x200) | 1);
        p.bus.escrever32(0xe000_ed08, A + 0x100); // VTOR
    };
    // trata e volta: MOVS r4,#9 ; BX LR
    let p = rodar(&[0x2103, 0xdf00, 0x2204], |p| setup(p, &[0x2409, 0x4770]));
    // r4 não é empilhado; r0-r3 voltam ao valor que tinham
    assert_eq!((p.cpu.r[4], p.cpu.r[1], p.cpu.r[2]), (9, 3, 4));
    assert_eq!(p.cpu.ipsr, 0);
    assert_eq!(p.cpu.sp(), A + 0x1800);
    // dentro do tratador: quadro empilhado e LR de EXC_RETURN
    let (p, r) = sram(&[0x2103, 0xdf00, 0xbe00], |p| setup(p, &[0xbe03]));
    assert_eq!(r, Parada::Breakpoint(3));
    assert_eq!(p.cpu.ipsr, 11);
    assert_eq!(p.cpu.lr(), 0xffff_fff9);
    assert_eq!(p.cpu.sp(), A + 0x1800 - 32);
    let q = p.cpu.sp() - A;
    let ler = |o: u32| p.bus.sram[(q + o) as usize..(q + o) as usize + 4].to_vec();
    assert_eq!(ler(4), 3u32.to_le_bytes(), "r1 empilhado");
    assert_eq!(
        ler(0x18),
        (A + 4).to_le_bytes(),
        "PC de retorno: depois do SVC"
    );
    assert_ne!(
        u32::from_le_bytes(ler(0x1c).try_into().unwrap()) & (1 << 24),
        0,
        "xPSR com T"
    );
}

#[test]
fn falhas_viram_hardfault() {
    let setup = |p: &mut Rp2040| {
        p.carregar_em(A + 0x200, &0xbe03u16.to_le_bytes()).unwrap();
        p.bus.escrever32(A + 0x100 + 4 * 3, (A + 0x200) | 1);
        p.bus.escrever32(0xe000_ed08, A + 0x100);
    };
    // instrução indefinida (UDF)
    let (mut p, r) = sram(&[0xde00], setup);
    assert_eq!((r, p.cpu.ipsr), (Parada::Breakpoint(3), 3));
    assert_eq!(
        p.bus.ler32(p.cpu.sp() + 0x18),
        A,
        "PC empilhado é o da instrução que falhou"
    );
    // acesso desalinhado
    let (p, r) = sram(&[0x6801], |p| {
        setup(p);
        p.cpu.r[0] = A + 0x1002;
    });
    assert_eq!((r, p.cpu.ipsr), (Parada::Breakpoint(3), 3));
}

#[test]
fn pendsv_por_icsr_roda_antes_da_proxima_instrucao() {
    let mut m = Montador::novo();
    m.ldr_lit(0, 0xe000_ed04)
        .ldr_lit(1, 1 << 28)
        .str_i(1, 0, 0) // ICSR.PENDSVSET
        .movs(2, 1)
        .bkpt(0)
        .rotulo("pendsv")
        .movs(4, 7)
        .bx(14);
    let montado = m.montar(A);
    let mut p = Rp2040::novo();
    p.carregar_em(A, &montado.bytes).unwrap();
    p.bus
        .escrever32(A + 0x400 + 4 * 14, montado.endereco("pendsv") | 1);
    p.bus.escrever32(0xe000_ed08, A + 0x400);
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x1800;
    assert_eq!(p.executar_passos(100), Parada::Breakpoint(0));
    assert_eq!((p.cpu.r[2], p.cpu.r[4]), (1, 7));
}

// ------------------------------------------------------------------ periféricos

#[test]
fn sio_divisor_por_hardware() {
    let mut p = Rp2040::novo();
    p.bus.escrever32(0xd000_0060, 100);
    p.bus.escrever32(0xd000_0064, 7);
    assert_eq!(
        (p.bus.ler32(0xd000_0070), p.bus.ler32(0xd000_0074)),
        (14, 2)
    );
    p.bus.escrever32(0xd000_0068, (-100i32) as u32);
    p.bus.escrever32(0xd000_006c, 7);
    assert_eq!(p.bus.ler32(0xd000_0070) as i32, -14);
    assert_eq!(p.bus.ler32(0xd000_0074) as i32, -2);
    p.bus.escrever32(0xd000_0060, 5);
    p.bus.escrever32(0xd000_0064, 0);
    assert_eq!(p.bus.ler32(0xd000_0070), 0xffff_ffff);
}

#[test]
fn sio_gpio_saida_gera_eventos_e_estado() {
    let mut p = Rp2040::novo();
    p.bus.escrever32(0x4001_4000 + 3 * 8 + 4, 5); // GPIO3 -> SIO
    p.bus.escrever32(0xd000_0024, 1 << 3); // OE_SET
    p.bus.escrever32(0xd000_0014, 1 << 3); // OUT_SET
    assert_eq!(p.estado_pino(3), Some(EstadoPino::Alto));
    p.bus.escrever32(0xd000_0018, 1 << 3); // OUT_CLR
    assert_eq!(p.estado_pino(3), Some(EstadoPino::Baixo));
    let ev = p.tomar_eventos_pino();
    let estados: Vec<_> = ev
        .iter()
        .filter(|e| e.pino == 3)
        .map(|e| e.estado)
        .collect();
    assert_eq!(
        estados,
        [EstadoPino::Baixo, EstadoPino::Alto, EstadoPino::Baixo]
    );
    assert_eq!(p.estado_pino(30), None);
}

#[test]
fn interrupcao_de_pino_por_borda() {
    let mut p = Rp2040::novo();
    p.bus.escrever32(0x4001_4000 + 4 * 8 + 4, 5); // GPIO4 -> SIO, entrada
    p.bus.escrever32(0x4001_4100, 1 << (4 * 4 + 3)); // PROC0_INTE0: borda de subida do GPIO4
    p.bus.escrever32(0xe000_e100, 1 << 13); // NVIC: IO_BANK0
    assert_eq!(p.bus.nvic.pendentes() & (1 << 13), 0);
    p.aplicar_pino(4, true);
    assert_ne!(p.bus.nvic.pendentes() & (1 << 13), 0);
    p.bus.escrever32(0x4001_40f0, 1 << (4 * 4 + 3)); // INTR0: limpa a borda
    assert_eq!(p.bus.nvic.pendentes() & (1 << 13), 0);
}

#[test]
fn apelidos_atomicos_xor_set_clr() {
    let mut p = Rp2040::novo();
    let inte = 0x4005_4038;
    p.bus.escrever32(inte, 0b0001);
    p.bus.escrever32(inte + 0x2000, 0b0110); // SET
    assert_eq!(p.bus.ler32(inte), 0b0111);
    p.bus.escrever32(inte + 0x3000, 0b0010); // CLR
    assert_eq!(p.bus.ler32(inte), 0b0101);
    p.bus.escrever32(inte + 0x1000, 0b0011); // XOR
    assert_eq!(p.bus.ler32(inte), 0b0110);
}

#[test]
fn relogios_trocam_clk_sys() {
    let mut p = Rp2040::novo();
    assert_eq!(p.bus.clk_sys, 125_000_000);
    p.bus.escrever32(0x4002_4000, 0x00fa_baa0); // XOSC CTRL: ENABLE
    p.bus.escrever32(0x4000_8030, 2); // CLK_REF = XOSC
    p.bus.escrever32(0x4000_803c, 0); // CLK_SYS = CLK_REF
    assert_eq!(p.bus.clk_sys, 12_000_000);
    // PLL_SYS: 12 MHz * 133 / (6 * 2) = 133 MHz
    p.bus.escrever32(0x4002_8000, 1);
    p.bus.escrever32(0x4002_8008, 133);
    p.bus.escrever32(0x4002_800c, (6 << 16) | (2 << 12));
    p.bus.escrever32(0x4000_803c, 1); // CLK_SYS = aux (PLL_SYS)
    assert_eq!(p.bus.clk_sys, 133_000_000);
    assert_eq!(p.bus.ps_por_ciclo(), 7518);
}

#[test]
fn interpolador_soma_base_e_acumulador() {
    let mut p = Rp2040::novo();
    p.bus.escrever32(0xd000_0080, 5); // INTERP0.ACCUM0
    p.bus.escrever32(0xd000_0088, 3); // BASE0
    p.bus.escrever32(0xd000_00ac, 31 << 10); // CTRL_LANE0: máscara de 32 bits
    assert_eq!(p.bus.ler32(0xd000_00a0), 8, "PEEK_LANE0 = ACCUM0 + BASE0");
    assert_eq!(p.bus.ler32(0xd000_0094), 8, "POP_LANE0");
    assert_eq!(p.bus.ler32(0xd000_0080), 8, "o POP acumula");
}

#[test]
fn mapa_de_memoria_flash_xip_e_cpuid() {
    let mut p = Rp2040::novo();
    p.carregar_em(0x1000_0000, &[1, 2, 3, 4, 5, 6, 7, 8])
        .unwrap();
    assert_eq!(p.bus.ler32(0x1000_0000), 0x0403_0201);
    assert_eq!(p.bus.ler32(0x1100_0004), 0x0807_0605, "XIP tem 4 espelhos");
    assert_eq!(p.bus.ler16(0x1000_0002), 0x0403);
    assert_eq!(p.bus.ler8(0x1000_0005), 6);
    p.bus.escrever32(0x1000_0000, 0xffff_ffff);
    assert_eq!(
        p.bus.ler32(0x1000_0000),
        0x0403_0201,
        "escrita no XIP é ignorada"
    );
    p.bus.escrever8(A + 3, 0xab);
    assert_eq!(p.bus.ler32(A), 0xab00_0000);
    assert_eq!(p.bus.ler32(0xe000_ed00), 0x410c_c601);
    assert_eq!(
        p.bus.ler32(0x4000_0000 + 0x4000_0000),
        0xffff_ffff,
        "sem nada mapeado"
    );
    assert_eq!(p.bus.acessos_invalidos, 1);
}

// ----------------------------------------------------------------- carregamento

#[test]
fn sem_firmware_nao_inicia() {
    let mut p = Rp2040::novo();
    assert_eq!(p.reiniciar(), Err(Erro::SemFirmware));
}

#[test]
fn uf2_ruim_e_enderecos_fora_sao_recusados() {
    let mut p = Rp2040::novo();
    assert!(matches!(p.carregar_uf2(&[0u8; 100]), Err(Erro::Uf2(_))));
    assert!(matches!(
        p.carregar_em(0x3000_0000, &[1]),
        Err(Erro::EnderecoFora { .. })
    ));
    assert!(matches!(
        p.carregar_binario(&vec![0; 17 * 1024 * 1024]),
        Err(Erro::BinarioGrande(_))
    ));
    // UF2 que grava em SRAM também vale
    let uf2_bytes = uf2::montar(A, &[9, 8, 7]);
    assert_eq!(p.carregar_uf2(&uf2_bytes), Ok(1));
    assert_eq!(&p.bus.sram[..3], &[9, 8, 7]);
}

#[test]
fn bootrom_so_entra_com_sha256_conferido() {
    let rom = vec![0x5au8; 16 * 1024];
    let mut p = Rp2040::novo();
    assert!(matches!(
        p.carregar_bootrom(&rom, Some(&"0".repeat(64))),
        Err(Erro::BootromInvalida { .. })
    ));
    assert!(!p.bus.bootrom_carregada);
    assert!(matches!(
        p.carregar_bootrom(&rom[1..], None),
        Err(Erro::BootromTamanho(_))
    ));
    let sha = sha256_hex(&rom);
    assert_eq!(sha.len(), 64);
    p.carregar_bootrom(&rom, Some(&sha.to_uppercase())).unwrap();
    assert!(p.bus.bootrom_carregada);
    assert_eq!(p.bus.ler32(0), 0x5a5a_5a5a);
}

#[test]
fn sha256_de_referencia() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
