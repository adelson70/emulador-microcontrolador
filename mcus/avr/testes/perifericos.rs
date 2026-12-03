//! Testes de ADC, EEPROM, sono e regras de interrupção (prioridade, latência, SEI).

mod comum;
use comum::*;

const ADCL: u16 = 0x78;
const ADCH: u16 = 0x79;
const ADCSRA: u16 = 0x7A;
const ADMUX: u16 = 0x7C;
const EECR: u16 = 0x3F;
const TIMSK0: u16 = 0x6E;
const TIMSK1: u16 = 0x6F;
const TCCR0B: u16 = 0x45;
const TCCR1B: u16 = 0x81;
const OCR1AL: u16 = 0x88;
const SMCR: u16 = 0x53;

#[test]
fn adc_converte_meio_da_escala() {
    // AVcc como referência, canal 0 a 2,5 V => 512. ADPS = 7 (/128): 1ª conversão = 25 * 128 = 3200 ciclos.
    let mut m = carregar(&{
        let mut p = escrever(Prog::novo(), ADMUX, 0x40);
        p = escrever(p, ADCSRA, 0xC7); // ADEN | ADSC | /128
        p.p(rjmp(-1))
    });
    m.adc_definir_canal(0, 2.5);
    m.executar_ciclos(3000);
    assert_eq!(m.espiar_dados(ADCSRA) & 0x40, 0x40, "ADSC ainda ligado");
    m.executar_ciclos(300);
    assert_eq!(m.espiar_dados(ADCSRA) & 0x40, 0, "ADSC desligou");
    assert_eq!(m.espiar_dados(ADCSRA) & 0x10, 0x10, "ADIF ligado");
    assert_eq!((m.espiar_dados(ADCH), m.espiar_dados(ADCL)), (0x02, 0x00));
}

#[test]
fn adc_escala_e_ajuste_a_esquerda() {
    // 1,0 V de 5 V => 204 (0x0CC). ADLAR: ADCH = 0x33, ADCL = 0x00.
    for (admux, h, l) in [(0x40u8, 0x00u8, 0xCCu8), (0x60, 0x33, 0x00)] {
        let mut p = escrever(Prog::novo(), ADMUX, admux);
        p = escrever(p, ADCSRA, 0xC7).p(rjmp(-1));
        let mut m = carregar(&p);
        m.adc_definir_canal(0, 1.0);
        m.executar_ciclos(4000);
        assert_eq!(
            (m.espiar_dados(ADCH), m.espiar_dados(ADCL)),
            (h, l),
            "ADMUX = {admux:#04x}"
        );
    }
    // AREF diferente e canal 3
    let mut p = escrever(Prog::novo(), ADMUX, 0x03); // REFS = 00: AREF
    p = escrever(p, ADCSRA, 0xC7).p(rjmp(-1));
    let mut m = carregar(&p);
    m.adc_definir_referencias(5.0, 3.3);
    m.adc_definir_canal(3, 3.3);
    m.executar_ciclos(4000);
    assert_eq!(
        (m.espiar_dados(ADCH), m.espiar_dados(ADCL)),
        (0x03, 0xFF),
        "limitado a 1023"
    );
}

#[test]
fn adc_interrupcao_e_rodar_livre() {
    // ADIE + ADATE (rodar livre): conversões seguidas; a ISR conta e guarda o último valor.
    let mut principal = escrever(Prog::novo(), ADMUX, 0x40);
    principal = escrever(principal, ADCSRA, 0xE0 | 0x08 | 0x07); // ADEN | ADSC | ADATE | ADIE | /128
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).lds(21, ADCH).p(RETI);
    let p = com_vetores(&[(21, isr)], &principal);
    let mut m = carregar(&p);
    m.adc_definir_canal(0, 5.0);
    m.executar_ciclos(3200 + 1664 * 4 + 200);
    assert_eq!(
        m.registrador(20),
        5,
        "1 conversão longa + 4 de 13 ciclos de ADC"
    );
    assert_eq!(m.registrador(21), 0x03);
}

#[test]
fn eeprom_leitura() {
    let mut p = escrever(Prog::novo(), 0x41, 10); // EEARL
    p = p.p(sbi(0x1F, 0)).p(in_(17, 0x20)).p(rjmp(-1)); // EECR.EERE ; r17 = EEDR
    let mut m = carregar(&p);
    m.eeprom_mut()[10] = 0x99;
    m.executar_ciclos(20);
    assert_eq!(m.registrador(17), 0x99);
}

#[test]
fn eeprom_gravacao_demora_e_so_vale_no_fim() {
    let mut p = escrever(Prog::novo(), 0x41, 5); // EEARL = 5
    p = escrever(p, 0x40, 0x42); // EEDR = 0x42
    let p = p
        .p(sbi(0x1F, 2)) // EEMPE
        .p(sbi(0x1F, 1)) // EEPE (dentro de 4 ciclos)
        .p(rjmp(-1));
    let mut m = carregar(&p);
    assert_eq!(m.eeprom()[5], 0xFF);
    m.executar_ciclos(1000);
    assert_eq!(
        m.espiar_dados(EECR) & 0x02,
        0x02,
        "EEPE ligado durante a gravação"
    );
    assert_eq!(m.eeprom()[5], 0xFF, "ainda não gravou");
    m.executar_ciclos(16_000 * 4); // > 3,6 ms
    assert_eq!(m.espiar_dados(EECR) & 0x02, 0, "EEPE desligou");
    assert_eq!(m.eeprom()[5], 0x42);
}

#[test]
fn eeprom_sem_a_janela_do_eempe_nao_grava() {
    let mut p = escrever(Prog::novo(), 0x40, 0x11);
    // 8 NOPs entre EEMPE e EEPE: a janela de 4 ciclos expirou
    p = p.p(sbi(0x1F, 2));
    for _ in 0..8 {
        p = p.p(nop());
    }
    let p = p.p(sbi(0x1F, 1)).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(100_000);
    assert!(m.eeprom().iter().all(|b| *b == 0xFF));
}

#[test]
fn eeprom_pronta_gera_interrupcao() {
    // EERIE com EEPE = 0 pede interrupção; a ISR desliga EERIE e conta.
    let mut principal = Prog::novo();
    principal = escrever(principal, EECR, 0x08);
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(ldi(16, 0)).sts(EECR, 16).p(RETI);
    let p = com_vetores(&[(22, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(200);
    assert_eq!(m.registrador(20), 1);
}

#[test]
fn sleep_dorme_ate_a_interrupcao_do_timer() {
    // Modo idle: SMCR = SE. Timer1 CTC de 8000 ciclos acorda a CPU; a ISR conta.
    let mut principal = escrever(Prog::novo(), SMCR, 0x01);
    principal = escrever(principal, OCR1AL, 249); // 250 ticks de 32? usa /8 => 250*8 = 2000 ciclos
    principal = escrever(principal, TIMSK1, 0x02);
    principal = escrever(principal, TCCR1B, 0x08 | 0x02).p(SEI);
    let principal = principal.p(SLEEP).p(rjmp(-2)); // dorme de novo a cada acordada
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let p = com_vetores(&[(11, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(2000 * 50 + 500);
    assert_eq!(m.registrador(20), 50);
    assert!(
        m.instrucoes() < 600,
        "dormindo quase não executa instruções: {}",
        m.instrucoes()
    );
    // e dorme de verdade entre as interrupções
    let mut dormiu = false;
    for _ in 0..200 {
        m.passo();
        dormiu |= m.dormindo();
    }
    assert!(dormiu);
}

#[test]
fn sleep_sem_se_nao_dorme() {
    let mut m = carregar(&prog(&[SLEEP, ldi(16, 1), rjmp(-1)]));
    m.passo();
    assert!(!m.dormindo());
    m.passo();
    assert_eq!(m.registrador(16), 1);
}

#[test]
fn interrupcao_custa_4_ciclos_e_limpa_o_flag_i() {
    // Timer0 TOV (vetor 16, endereço 32), prescaler 1: estoura em 256 ciclos.
    let mut principal = escrever(Prog::novo(), TIMSK0, 1);
    principal = escrever(principal, TCCR0B, 1).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(RETI);
    let p = com_vetores(&[(16, isr)], &principal);
    let mut m = carregar(&p);
    let mut visto = false;
    for _ in 0..1000 {
        let antes = m.pc();
        let c = m.passo();
        if m.pc() == 32 && antes != 31 {
            assert_eq!(c, 4, "latência da interrupção");
            assert_eq!(m.sreg() & 0x80, 0, "I zerado na entrada");
            assert_eq!(m.sp(), 0x8FD, "PC empilhado");
            visto = true;
            break;
        }
    }
    assert!(visto, "a interrupção ocorreu");
    m.passo(); // RJMP do vetor
    assert_eq!(m.passo(), 4, "RETI");
    assert_eq!(m.sreg() & 0x80, 0x80, "RETI religa o I");
}

#[test]
fn sei_so_vale_depois_da_instrucao_seguinte() {
    // Timer0 já estourou com I = 0. SEI; LDI r20 -> o LDI roda antes da ISR.
    let mut principal = escrever(Prog::novo(), TIMSK0, 1);
    principal = escrever(principal, TCCR0B, 1);
    // espera ~1000 ciclos com I = 0
    principal = principal
        .p(ldi(24, 0xFA))
        .p(ldi(25, 0))
        .p(sbiw(24, 1))
        .p(brne(-2));
    let principal = principal.p(SEI).p(ldi(20, 0x11)).p(rjmp(-1));
    let isr = Prog::novo().p(mov(21, 20)).p(RETI);
    let p = com_vetores(&[(16, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(3000);
    assert_eq!(m.registrador(21), 0x11, "a ISR viu o resultado do LDI");
}

#[test]
fn vetor_menor_tem_prioridade() {
    // Timer1 COMPA (11) e Timer0 TOV (16) pendentes com I = 0; ao ligar o I, 11 vem primeiro.
    let mut principal = Prog::novo().p(ldi(26, 0x00)).p(ldi(27, 0x03)); // X = 0x300
    principal = escrever(principal, OCR1AL, 10);
    principal = escrever(principal, TIMSK1, 0x02);
    principal = escrever(principal, TIMSK0, 0x01);
    principal = escrever(principal, TCCR1B, 0x08 | 0x01);
    principal = escrever(principal, TCCR0B, 0x01);
    // espera com I = 0
    principal = principal
        .p(ldi(24, 0))
        .p(ldi(25, 0))
        .p(sbiw(24, 1))
        .p(brne(-2));
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr_a = escrever(Prog::novo(), TIMSK1, 0) // desliga a si mesma
        .p(ldi(16, b'A'))
        .p(st_x_mais(16))
        .p(RETI);
    let isr_b = escrever(Prog::novo(), TIMSK0, 0)
        .p(ldi(16, b'B'))
        .p(st_x_mais(16))
        .p(RETI);
    let p = com_vetores(&[(11, isr_a), (16, isr_b)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(400_000);
    assert_eq!((m.espiar_dados(0x300), m.espiar_dados(0x301)), (b'A', b'B'));
    assert_eq!(m.espiar_dados(0x302), 0);
}

#[test]
fn reiniciar_mantem_a_flash_e_zera_o_resto() {
    let mut m = carregar(&prog(&[ldi(16, 5), rjmp(-1)]));
    m.executar_ciclos(10);
    assert_eq!(m.registrador(16), 5);
    m.reiniciar();
    assert_eq!(
        (m.registrador(16), m.pc(), m.ciclos(), m.sp()),
        (0, 0, 0, 0x8FF)
    );
    m.executar_ciclos(10);
    assert_eq!(m.registrador(16), 5, "a flash ficou");
}
