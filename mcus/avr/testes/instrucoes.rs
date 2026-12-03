//! Testes das instruções: resultado, flags do SREG e ciclos (valores do datasheet do ATmega328P).

mod comum;
use comum::*;

const C: u8 = 0x01;
const Z: u8 = 0x02;
const N: u8 = 0x04;
const V: u8 = 0x08;
const S: u8 = 0x10;
const H: u8 = 0x20;
const T: u8 = 0x40;

fn r(m: &mcu_avr::Atmega328p, i: usize) -> u8 {
    m.registrador(i)
}

#[test]
fn estado_inicial_do_reset() {
    let m = carregar(&prog(&[nop()]));
    assert_eq!(m.pc(), 0);
    assert_eq!(m.sp(), 0x8FF);
    assert_eq!(m.sreg(), 0);
    assert_eq!(m.frequencia(), 16_000_000);
}

#[test]
fn add_estouro_com_sinal() {
    let m = rodar(&prog(&[ldi(16, 0x7F), ldi(17, 1), add(16, 17)]), 3);
    assert_eq!(r(&m, 16), 0x80);
    assert_eq!(m.sreg(), H | V | N);
}

#[test]
fn add_vai_um() {
    let m = rodar(&prog(&[ldi(16, 0xFF), ldi(17, 1), add(16, 17)]), 3);
    assert_eq!(r(&m, 16), 0);
    assert_eq!(m.sreg(), H | Z | C);
}

#[test]
fn soma_de_16_bits_com_adc() {
    // 0x01FF + 0x0001
    let p = prog(&[
        ldi(16, 0xFF),
        ldi(17, 0x01),
        ldi(18, 0x01),
        ldi(19, 0x00),
        add(16, 18),
        adc(17, 19),
    ]);
    let m = rodar(&p, 6);
    assert_eq!((r(&m, 17), r(&m, 16)), (0x02, 0x00));
}

#[test]
fn sub_com_emprestimo() {
    let m = rodar(&prog(&[ldi(16, 0x10), ldi(17, 0x20), sub(16, 17)]), 3);
    assert_eq!(r(&m, 16), 0xF0);
    assert_eq!(m.sreg(), C | N | S);
}

#[test]
fn sub_estouro_com_sinal() {
    // 0x80 - 0x01 = 0x7F: V = 1, N = 0, S = 1; meio-carry: !d3 & r3 não, r3&res3 ... H = 1
    let m = rodar(&prog(&[ldi(16, 0x80), ldi(17, 0x01), sub(16, 17)]), 3);
    assert_eq!(r(&m, 16), 0x7F);
    assert_eq!(m.sreg(), H | S | V);
}

#[test]
fn cp_e_cpc_mantem_z_em_16_bits() {
    // 0x0100 comparado com 0x0100 => Z; com 0x0101 => não Z
    let igual = prog(&[
        ldi(16, 0),
        ldi(17, 1),
        ldi(18, 0),
        ldi(19, 1),
        cp(16, 18),
        cpc(17, 19),
    ]);
    let m = rodar(&igual, 6);
    assert_eq!(m.sreg() & Z, Z);
    let diferente = prog(&[
        ldi(16, 0),
        ldi(17, 1),
        ldi(18, 1),
        ldi(19, 1),
        cp(16, 18),
        cpc(17, 19),
    ]);
    let m = rodar(&diferente, 6);
    assert_eq!(m.sreg() & Z, 0);
    assert_eq!(m.sreg() & C, C, "0x0100 < 0x0101");
}

#[test]
fn sbc_e_sbci_usam_o_carry() {
    let m = rodar(&prog(&[SEC, ldi(16, 5), ldi(17, 2), sbc(16, 17)]), 4);
    assert_eq!(r(&m, 16), 2);
    let m = rodar(&prog(&[SEC, ldi(16, 5), sbci(16, 2)]), 3);
    assert_eq!(r(&m, 16), 2);
}

#[test]
fn subi_e_cpi() {
    let m = rodar(&prog(&[ldi(16, 10), subi(16, 3)]), 2);
    assert_eq!(r(&m, 16), 7);
    let m = rodar(&prog(&[ldi(16, 10), cpi(16, 10)]), 2);
    assert_eq!(r(&m, 16), 10);
    assert_eq!(m.sreg() & Z, Z);
}

#[test]
fn inc_e_dec_overflow() {
    let m = rodar(&prog(&[ldi(16, 0x7F), inc(16)]), 2);
    assert_eq!(r(&m, 16), 0x80);
    assert_eq!(m.sreg(), N | V);
    let m = rodar(&prog(&[ldi(16, 0x80), dec(16)]), 2);
    assert_eq!(r(&m, 16), 0x7F);
    assert_eq!(m.sreg(), V | S);
    // INC e DEC não mexem no carry
    let m = rodar(&prog(&[SEC, ldi(16, 0xFF), inc(16)]), 3);
    assert_eq!(m.sreg(), C | Z);
}

#[test]
fn logicas_zeram_v() {
    let m = rodar(&prog(&[ldi(16, 0xF0), andi(16, 0x0F)]), 2);
    assert_eq!((r(&m, 16), m.sreg()), (0, Z));
    let m = rodar(&prog(&[ldi(16, 0x80), ori(16, 0x01)]), 2);
    assert_eq!((r(&m, 16), m.sreg()), (0x81, N | S));
    let m = rodar(&prog(&[ldi(16, 0xAA), ldi(17, 0xAA), eor(16, 17)]), 3);
    assert_eq!((r(&m, 16), m.sreg()), (0, Z));
    let m = rodar(
        &prog(&[ldi(16, 0xF0), ldi(17, 0x0F), or(16, 17), and(16, 17)]),
        4,
    );
    assert_eq!(r(&m, 16), 0x0F);
}

#[test]
fn com_e_neg() {
    let m = rodar(&prog(&[ldi(16, 0x0F), com(16)]), 2);
    assert_eq!(r(&m, 16), 0xF0);
    assert_eq!(m.sreg(), C | N | S);
    let m = rodar(&prog(&[ldi(16, 0x01), neg(16)]), 2);
    assert_eq!(r(&m, 16), 0xFF);
    assert_eq!(m.sreg(), H | S | N | C);
    let m = rodar(&prog(&[ldi(16, 0x80), neg(16)]), 2);
    assert_eq!(r(&m, 16), 0x80);
    assert_eq!(m.sreg(), V | N | C);
    let m = rodar(&prog(&[ldi(16, 0x00), neg(16)]), 2);
    assert_eq!(m.sreg(), Z);
}

#[test]
fn deslocamentos() {
    let m = rodar(&prog(&[ldi(16, 0x03), lsr(16)]), 2);
    assert_eq!((r(&m, 16), m.sreg()), (1, C | V | S));
    let m = rodar(&prog(&[ldi(16, 0x81), asr(16)]), 2);
    assert_eq!((r(&m, 16), m.sreg()), (0xC0, C | N | S));
    let m = rodar(&prog(&[SEC, ldi(16, 0x02), ror(16)]), 3);
    assert_eq!((r(&m, 16), m.sreg()), (0x81, N | V));
    let m = rodar(&prog(&[ldi(16, 0xA5), swap(16)]), 2);
    assert_eq!(r(&m, 16), 0x5A);
}

#[test]
fn multiplicacoes() {
    // MUL 200 * 3 = 600 = 0x0258
    let mut m = rodar(&prog(&[ldi(16, 200), ldi(17, 3), mul(16, 17)]), 3);
    assert_eq!((r(&m, 1), r(&m, 0)), (0x02, 0x58));
    assert_eq!(m.sreg() & (C | Z), 0);
    assert_eq!(m.ciclos(), 4, "LDI, LDI, MUL(2)");
    // MUL com resultado >= 0x8000 liga o carry
    m = rodar(&prog(&[ldi(16, 200), ldi(17, 200), mul(16, 17)]), 3);
    assert_eq!((r(&m, 1), r(&m, 0)), (0x9C, 0x40));
    assert_eq!(m.sreg() & C, C);
    // MULS -2 * 3 = -6
    m = rodar(&prog(&[ldi(16, 0xFE), ldi(17, 3), muls(16, 17)]), 3);
    assert_eq!((r(&m, 1), r(&m, 0)), (0xFF, 0xFA));
    assert_eq!(m.sreg() & C, C);
    // MULSU -2 * 200 = -400 = 0xFE70
    m = rodar(&prog(&[ldi(16, 0xFE), ldi(17, 200), mulsu(16, 17)]), 3);
    assert_eq!((r(&m, 1), r(&m, 0)), (0xFE, 0x70));
    // FMUL 0x40 * 0x40 = 0x1000, deslocado 1 = 0x2000
    m = rodar(&prog(&[ldi(16, 0x40), ldi(17, 0x40), fmul(16, 17)]), 3);
    assert_eq!((r(&m, 1), r(&m, 0)), (0x20, 0x00));
    // zero liga Z
    m = rodar(&prog(&[ldi(16, 0), ldi(17, 9), mul(16, 17)]), 3);
    assert_eq!(m.sreg() & Z, Z);
}

#[test]
fn adiw_e_sbiw() {
    let m = rodar(&prog(&[ldi(24, 0xFF), ldi(25, 0x00), adiw(24, 1)]), 3);
    assert_eq!((r(&m, 25), r(&m, 24)), (0x01, 0x00));
    assert_eq!(m.ciclos(), 4);
    let m = rodar(&prog(&[ldi(30, 0x00), ldi(31, 0x00), sbiw(30, 1)]), 3);
    assert_eq!((r(&m, 31), r(&m, 30)), (0xFF, 0xFF));
    assert_eq!(m.sreg(), C | N | S);
    let m = rodar(&prog(&[ldi(26, 63), ldi(27, 0), sbiw(26, 63)]), 3);
    assert_eq!(m.sreg(), Z);
    let m = rodar(&prog(&[ldi(28, 0xFF), ldi(29, 0xFF), adiw(28, 63)]), 3);
    assert_eq!((r(&m, 29), r(&m, 28)), (0x00, 62));
    assert_eq!(m.sreg() & C, C);
}

#[test]
fn mov_e_movw() {
    let m = rodar(&prog(&[ldi(16, 0x12), mov(5, 16)]), 2);
    assert_eq!(r(&m, 5), 0x12);
    let m = rodar(&prog(&[ldi(24, 0x34), ldi(25, 0x12), movw(2, 24)]), 3);
    assert_eq!((r(&m, 3), r(&m, 2)), (0x12, 0x34));
}

#[test]
fn bst_bld_e_sreg_por_in_out() {
    let m = rodar(&prog(&[ldi(16, 0x08), bst(16, 3), bld(17, 7)]), 3);
    assert_eq!(m.sreg() & T, T);
    assert_eq!(r(&m, 17), 0x80);
    let m = rodar(
        &prog(&[ldi(16, 0x81), out(IO_SREG, 16), in_(17, IO_SREG)]),
        3,
    );
    assert_eq!(m.sreg(), 0x81);
    assert_eq!(r(&m, 17), 0x81);
}

#[test]
fn laco_dec_brne_conta_ciclos() {
    // LDI(1) + 3 x DEC(1) + 2 desvios tomados(2) + 1 não tomado(1) = 9
    let m = rodar(&prog(&[ldi(16, 3), dec(16), brne(-2)]), 1 + 3 + 3);
    assert_eq!(r(&m, 16), 0);
    assert_eq!(m.ciclos(), 9);
    assert_eq!(m.pc(), 3);
}

#[test]
fn desvios_condicionais() {
    // BRCS, BRCC, BREQ, BRLT: pula LDI r17,1 quando a condição vale
    let casos: [(Vec<u16>, bool); 4] = [
        (vec![SEC, brcs(1), ldi(17, 1)], true),
        (vec![CLC, brcc(1), ldi(17, 1)], true),
        (vec![ldi(16, 0), cpi(16, 0), breq(1), ldi(17, 1)], true),
        (vec![ldi(16, 1), cpi(16, 5), brlt(1), ldi(17, 1)], true),
    ];
    for (ws, pula) in casos {
        let m = rodar(&Prog(ws.clone()), ws.len());
        assert_eq!(r(&m, 17) == 0, pula, "{ws:04X?}");
    }
    // não toma o desvio
    let m = rodar(&prog(&[CLC, brcs(1), ldi(17, 1)]), 3);
    assert_eq!(r(&m, 17), 1);
}

#[test]
fn saltos_pulam_com_cpse_sbrc_sbrs() {
    // CPSE iguais pula uma instrução de 1 palavra: 2 ciclos
    let mut m = carregar(&prog(&[
        ldi(16, 5),
        ldi(17, 5),
        cpse(16, 17),
        ldi(18, 1),
        nop(),
    ]));
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 2);
    assert_eq!(m.pc(), 4);
    // CPSE iguais pula uma instrução de 2 palavras (STS): 3 ciclos
    let mut m = carregar(
        &Prog::novo()
            .p(ldi(16, 5))
            .p(ldi(17, 5))
            .p(cpse(16, 17))
            .sts(0x200, 16)
            .p(nop()),
    );
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 3);
    assert_eq!(m.pc(), 5);
    // diferentes: 1 ciclo, não pula
    let mut m = carregar(&prog(&[ldi(16, 5), ldi(17, 6), cpse(16, 17), ldi(18, 1)]));
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 1);
    assert_eq!(m.pc(), 3);
    // SBRC / SBRS
    let m = rodar(
        &prog(&[ldi(16, 0x01), sbrc(16, 0), ldi(17, 1), ldi(18, 2)]),
        4,
    );
    assert_eq!((r(&m, 17), r(&m, 18)), (1, 2), "bit setado: SBRC não pula");
    let m = rodar(
        &prog(&[ldi(16, 0x01), sbrs(16, 0), ldi(17, 1), ldi(18, 2)]),
        3,
    );
    assert_eq!((r(&m, 17), r(&m, 18)), (0, 2), "bit setado: SBRS pula");
}

#[test]
fn rcall_e_ret() {
    // 0: RCALL +2 -> 3 ; 1: LDI r17,1 ; 2: RJMP .-1 ; 3: LDI r16,7 ; 4: RET
    let p = prog(&[rcall(2), ldi(17, 1), rjmp(-1), ldi(16, 7), RET]);
    let mut m = carregar(&p);
    assert_eq!(m.passo(), 3);
    assert_eq!(m.pc(), 3);
    assert_eq!(m.sp(), 0x8FD, "empilhou 2 bytes");
    assert_eq!(
        m.espiar_dados(0x8FF),
        0x01,
        "endereço de retorno, byte baixo"
    );
    assert_eq!(m.espiar_dados(0x8FE), 0x00);
    m.passo();
    assert_eq!(m.passo(), 4);
    assert_eq!(m.pc(), 1);
    assert_eq!(m.sp(), 0x8FF);
    m.passo();
    assert_eq!((r(&m, 16), r(&m, 17)), (7, 1));
}

#[test]
fn jmp_call_ijmp_icall_ciclos() {
    // JMP 3 ciclos
    let mut m = carregar(&Prog::novo().jmp(5));
    assert_eq!(m.passo(), 3);
    assert_eq!(m.pc(), 5);
    // CALL 4 ciclos, retorna para depois da instrução de duas palavras
    let mut m = carregar(&Prog::novo().call(4).p(nop()).p(nop()).p(RET));
    assert_eq!(m.passo(), 4);
    assert_eq!(m.pc(), 4);
    assert_eq!(m.passo(), 4);
    assert_eq!(m.pc(), 2);
    // IJMP 2 ciclos
    let mut m = carregar(&prog(&[ldi(30, 8), ldi(31, 0), IJMP]));
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 2);
    assert_eq!(m.pc(), 8);
    // ICALL 3 ciclos
    let mut m = carregar(&prog(&[ldi(30, 8), ldi(31, 0), ICALL]));
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 3);
    assert_eq!(m.pc(), 8);
    assert_eq!(m.sp(), 0x8FD);
}

#[test]
fn push_e_pop() {
    let mut m = carregar(&prog(&[ldi(16, 0xAB), push(16), pop(17)]));
    m.passo();
    assert_eq!(m.passo(), 2);
    assert_eq!(m.sp(), 0x8FE);
    assert_eq!(m.espiar_dados(0x8FF), 0xAB);
    assert_eq!(m.passo(), 2);
    assert_eq!(m.sp(), 0x8FF);
    assert_eq!(r(&m, 17), 0xAB);
}

#[test]
fn sts_lds_e_ponteiros() {
    let p = Prog::novo()
        .p(ldi(16, 0x5A))
        .sts(0x0200, 16)
        .lds(17, 0x0200)
        .p(ldi(26, 0x00)) // X = 0x0300
        .p(ldi(27, 0x03))
        .p(st_x_mais(16)) // [0x300] = 0x5A, X = 0x301
        .p(st_x_mais(17)) // [0x301] = 0x5A, X = 0x302
        .p(ld_menos_x(18)) // X = 0x301, r18 = [0x301]
        .p(ld_menos_x(19)); // X = 0x300, r19 = [0x300]
    let mut m = carregar(&p);
    m.passo();
    assert_eq!(m.passo(), 2, "STS gasta 2 ciclos");
    assert_eq!(m.espiar_dados(0x200), 0x5A);
    assert_eq!(m.passo(), 2, "LDS gasta 2 ciclos");
    assert_eq!(r(&m, 17), 0x5A);
    for _ in 0..6 {
        m.passo();
    }
    assert_eq!((r(&m, 18), r(&m, 19)), (0x5A, 0x5A));
    assert_eq!((r(&m, 27), r(&m, 26)), (0x03, 0x00));
}

#[test]
fn ldd_std_y_e_z() {
    let p = prog(&[
        ldi(28, 0x00),
        ldi(29, 0x03), // Y = 0x300
        ldi(16, 0x11),
        std_y(40, 16), // [0x328] = 0x11 (q = 40 usa os 3 grupos de bits do deslocamento)
        ldd_y(17, 40),
        ldi(30, 0x00),
        ldi(31, 0x04), // Z = 0x400
        ldi(18, 0x22),
        std_z(63, 18), // [0x43F]
        ldd_z(19, 63),
        ld_y_mais(20),
        ld_menos_y(21),
    ]);
    let mut m = carregar(&p);
    for _ in 0..4 {
        m.passo();
    }
    assert_eq!(m.espiar_dados(0x328), 0x11);
    m.passo();
    assert_eq!(r(&m, 17), 0x11);
    for _ in 0..7 {
        m.passo();
    }
    assert_eq!(m.espiar_dados(0x43F), 0x22);
    assert_eq!(r(&m, 19), 0x22);
    assert_eq!((r(&m, 29), r(&m, 28)), (0x03, 0x00), "Y+ e -Y se compensam");
}

#[test]
fn lpm_le_a_flash() {
    // Dados na flash a partir da palavra 8: bytes 0x34, 0x12
    let mut p = prog(&[ldi(30, 16), ldi(31, 0), lpm_z_mais(16), lpm_z(17), LPM_R0]).0;
    p.resize(8, nop());
    p.push(0x1234);
    let p = Prog(p);
    let mut m = carregar(&p);
    m.passo();
    m.passo();
    assert_eq!(m.passo(), 3, "LPM gasta 3 ciclos");
    assert_eq!(r(&m, 16), 0x34);
    assert_eq!((r(&m, 31), r(&m, 30)), (0, 17), "Z+ incrementou");
    m.passo();
    assert_eq!(r(&m, 17), 0x12);
    m.passo();
    assert_eq!(
        r(&m, 0),
        0x12,
        "LPM sem operando lê em R0 o byte apontado por Z"
    );
}

#[test]
fn sbi_cbi_sbic_sbis() {
    let mut m = carregar(&prog(&[
        sbi(IO_PORTB, 3),
        sbic(IO_PORTB, 3),
        ldi(16, 1),
        sbis(IO_PORTB, 3),
        ldi(17, 1),
        cbi(IO_PORTB, 3),
    ]));
    assert_eq!(m.passo(), 2, "SBI gasta 2 ciclos");
    assert_eq!(m.espiar_dados(0x25), 0x08);
    m.passo(); // SBIC com bit 1: não pula
    m.passo(); // LDI r16
    assert_eq!(r(&m, 16), 1);
    assert_eq!(m.passo(), 2, "SBIS com bit 1 pula 1 palavra");
    assert_eq!(m.passo(), 2, "CBI gasta 2 ciclos");
    assert_eq!(m.espiar_dados(0x25), 0);
    assert_eq!(r(&m, 17), 0);
}

#[test]
fn opcode_inexistente_vira_nop_e_e_contado() {
    let mut m = carregar(&prog(&[0x95F8, nop()])); // SPM não existe sem a seção de boot
    m.passo();
    assert_eq!(m.instrucoes_desconhecidas(), 1);
    assert_eq!(m.pc(), 1);
}

#[test]
fn cli_e_sei_alteram_so_o_flag_i() {
    const I: u8 = 0x80;
    let m = rodar(&prog(&[SEI]), 1);
    assert_eq!(m.sreg(), I);
    let m = rodar(&prog(&[SEI, CLI]), 2);
    assert_eq!(m.sreg(), 0, "CLI limpa o flag I (não o liga)");
    // BSET/BCLR dos outros flags: SET (T), CLT, SEZ, CLZ, SEN, SES, SEV, SEH
    let m = rodar(&prog(&[0x9468]), 1); // SET
    assert_eq!(m.sreg(), T);
    let m = rodar(&prog(&[0x9468, 0x94E8]), 2); // SET, CLT
    assert_eq!(m.sreg(), 0);
    let m = rodar(&prog(&[0x9418, 0x9428, 0x9438, 0x9448, 0x9458]), 5); // SEZ SEN SEV SES SEH
    assert_eq!(m.sreg(), Z | N | V | S | H);
    let m = rodar(
        &prog(&[0x9418, 0x9428, 0x9438, 0x9448, 0x9458, 0x9498, 0x94A8]),
        7,
    ); // CLZ CLN
    assert_eq!(m.sreg(), V | S | H);
}

type Montador = fn(u8, u8) -> u16;
type Logica = fn(u8, u8) -> u8;

/// Roda `ops(16, 17)` com os valores dados e o SREG inicial; devolve (resultado, SREG).
fn rodar_binaria(m: &mut mcu_avr::Atmega328p, d: u8, r: u8, sreg: u8) -> (u8, u8) {
    m.definir_registrador(16, d);
    m.definir_registrador(17, r);
    m.poke_dados(0x5F, sreg);
    m.passo(); // a operação
    let res = (m.registrador(16), m.sreg());
    m.passo(); // RJMP de volta
    res
}

/// Confere as flags contra a definição do datasheet escrita de outro jeito (aritmética larga),
/// para todos os 65 536 pares de operandos e as duas entradas de carry.
#[test]
fn flags_da_ula_para_todos_os_operandos() {
    let somas: [(&str, Montador, bool); 2] = [("ADD", add, false), ("ADC", adc, true)];
    for (nome, op, usa_carry) in somas {
        let mut m = carregar(&prog(&[op(16, 17), rjmp(-2)]));
        for c in 0..=(usa_carry as u8) {
            for d in 0..=255u16 {
                for r in 0..=255u16 {
                    let (res, sreg) = rodar_binaria(&mut m, d as u8, r as u8, c);
                    let total = d + r + c as u16;
                    let esperado_res = total as u8;
                    let h = ((d & 0xF) + (r & 0xF) + c as u16) > 0xF;
                    let sv = d as u8 as i8 as i16 + r as u8 as i8 as i16 + c as i16;
                    let v = !(-128..=127).contains(&sv);
                    let n = esperado_res & 0x80 != 0;
                    let esperado = (total > 0xFF) as u8
                        | ((esperado_res == 0) as u8) << 1
                        | (n as u8) << 2
                        | (v as u8) << 3
                        | ((n ^ v) as u8) << 4
                        | (h as u8) << 5;
                    assert_eq!(
                        (res, sreg),
                        (esperado_res, esperado),
                        "{nome} {d:#x} + {r:#x} + {c}"
                    );
                }
            }
        }
    }
    let subs: [(&str, Montador, bool, bool, bool); 4] = [
        ("SUB", sub, false, false, true),
        ("SBC", sbc, true, true, true),
        ("CP", cp, false, false, false),
        ("CPC", cpc, true, true, false),
    ];
    for (nome, op, usa_carry, mantem_z, grava) in subs {
        let mut m = carregar(&prog(&[op(16, 17), rjmp(-2)]));
        for c in 0..=(usa_carry as u8) {
            for zant in 0..=(mantem_z as u8) {
                for d in 0..=255u16 {
                    for r in 0..=255u16 {
                        let (res, sreg) = rodar_binaria(&mut m, d as u8, r as u8, c | (zant << 1));
                        let dif = d as i16 - r as i16 - c as i16;
                        let esperado_res = dif as u8;
                        let h = ((d & 0xF) as i16 - (r & 0xF) as i16 - c as i16) < 0;
                        let sv = d as u8 as i8 as i16 - r as u8 as i8 as i16 - c as i16;
                        let v = !(-128..=127).contains(&sv);
                        let n = esperado_res & 0x80 != 0;
                        let z = esperado_res == 0 && (!mantem_z || zant == 1);
                        let esperado = (dif < 0) as u8
                            | (z as u8) << 1
                            | (n as u8) << 2
                            | (v as u8) << 3
                            | ((n ^ v) as u8) << 4
                            | (h as u8) << 5;
                        let valor = if grava { esperado_res } else { d as u8 };
                        assert_eq!(
                            (res, sreg),
                            (valor, esperado),
                            "{nome} {d:#x} - {r:#x} - {c} (Z antes {zant})"
                        );
                    }
                }
            }
        }
    }
    let logicas: [(&str, Montador, Logica); 3] = [
        ("AND", and, |a, b| a & b),
        ("OR", or, |a, b| a | b),
        ("EOR", eor, |a, b| a ^ b),
    ];
    for (nome, op, f) in logicas {
        let mut m = carregar(&prog(&[op(16, 17), rjmp(-2)]));
        for d in 0..=255u8 {
            for r in (0..=255u8).step_by(3) {
                let (res, sreg) = rodar_binaria(&mut m, d, r, C | H | T);
                let e = f(d, r);
                let n = e & 0x80 != 0;
                let esperado = C | H | T | ((e == 0) as u8) << 1 | (n as u8) << 2 | (n as u8) << 4;
                assert_eq!((res, sreg), (e, esperado), "{nome} {d:#x} {r:#x}");
            }
        }
    }
}
