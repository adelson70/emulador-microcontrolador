//! Testes dos Timer0/1/2: modos normal, CTC e PWM, interrupções e contagem de ciclos.

mod comum;
use comum::*;
use mcu_avr::Porta;

const TCCR0A: u16 = 0x44;
const TCCR0B: u16 = 0x45;
const OCR0A: u16 = 0x47;
const TIMSK0: u16 = 0x6E;
const TCCR1A: u16 = 0x80;
const TCCR1B: u16 = 0x81;
const TIMSK1: u16 = 0x6F;
const TCCR2B: u16 = 0xB1;
const OCR1AL: u16 = 0x88;
const OCR1AH: u16 = 0x89;
const ICR1L: u16 = 0x86;
const ICR1H: u16 = 0x87;

/// Laço principal parado: RJMP .-1.
fn parado() -> Prog {
    Prog::novo().p(rjmp(-1))
}

#[test]
fn timer0_normal_conta_a_cada_prescaler() {
    // Prescaler 64: TCNT0 sobe 1 a cada 64 ciclos de CPU.
    let p = escrever(Prog::novo(), TCCR0B, 3).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(3); // LDI + STS: o clock do timer começa quando o STS efetiva
    let t0 = m.ciclos();
    m.executar_ate(t0 + 64 * 10);
    let c = m.contador_timer(0) as i64;
    assert!((c - 10).abs() <= 1, "TCNT0 = {c}");
    m.executar_ate(t0 + 64 * 255);
    let c = m.contador_timer(0) as i64;
    assert!((c - 255).abs() <= 1, "TCNT0 = {c}");
    m.executar_ate(t0 + 64 * 260);
    let c = m.contador_timer(0) as i64;
    assert!((3..=6).contains(&c), "passou de 255: {c}");
}

#[test]
fn timer0_estouro_chama_a_interrupcao_com_periodo_certo() {
    // Prescaler 8: estouro a cada 256 * 8 = 2048 ciclos. O manipulador inverte PB5 (SBI PINB).
    let mut principal = Prog::novo().p(sbi(IO_DDRB, 5));
    principal = escrever(principal, TIMSK0, 1);
    principal = escrever(principal, TCCR0B, 2).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(sbi(IO_PINB, 5)).p(RETI);
    let p = com_vetores(&[(16, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(2048 * 20 + 500);
    let ev: Vec<_> = m
        .eventos_gpio()
        .into_iter()
        .filter(|e| e.mudou(5))
        .collect();
    let trocas: Vec<u64> = ev.iter().filter(|e| e.saida(5)).map(|e| e.ciclo).collect();
    assert!(trocas.len() >= 19, "{} trocas", trocas.len());
    for par in trocas.windows(2) {
        let d = par[1] - par[0];
        assert!((2048 - 2..=2048 + 2).contains(&d), "intervalo {d}");
    }
    // O período médio é exato: a latência da interrupção só varia ±2 ciclos entre chamadas.
    let medio = (trocas[trocas.len() - 1] - trocas[0]) as f64 / (trocas.len() - 1) as f64;
    assert!((medio - 2048.0).abs() < 0.2, "período médio {medio}");
}

#[test]
fn timer1_ctc_gera_interrupcao_a_cada_ocr1a_mais_1() {
    // CTC (WGM12), prescaler 8, OCR1A = 999 => compara a cada 1000 * 8 = 8000 ciclos (0,5 ms).
    let mut principal = Prog::novo().p(sbi(IO_DDRB, 5));
    principal = escrever(principal, OCR1AH, 0x03);
    principal = escrever(principal, OCR1AL, 0xE7);
    principal = escrever(principal, TIMSK1, 0x02); // OCIE1A
    principal = escrever(principal, TCCR1B, 0x08 | 0x02).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(sbi(IO_PINB, 5)).p(RETI);
    let p = com_vetores(&[(11, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_por(std::time::Duration::from_millis(10));
    let trocas: Vec<u64> = m
        .eventos_gpio()
        .iter()
        .filter(|e| e.mudou(5) && e.saida(5))
        .map(|e| e.ciclo)
        .collect();
    assert!(
        (19..=21).contains(&trocas.len()),
        "{} interrupções em 10 ms",
        trocas.len()
    );
    for par in trocas.windows(2) {
        let d = par[1] - par[0];
        assert!((8000 - 2..=8000 + 2).contains(&d), "intervalo {d}");
    }
    let medio = (trocas[trocas.len() - 1] - trocas[0]) as f64 / (trocas.len() - 1) as f64;
    assert!((medio - 8000.0).abs() < 0.2, "período médio {medio}");
}

#[test]
fn flag_de_comparacao_so_gera_interrupcao_se_habilitada() {
    // Sem OCIE1A o flag sobe, mas o manipulador não roda.
    let mut principal = Prog::novo();
    principal = escrever(principal, OCR1AL, 100);
    principal = escrever(principal, TCCR1B, 0x08 | 0x01).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(ldi(20, 1)).p(RETI);
    let p = com_vetores(&[(11, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(2000);
    assert_eq!(m.registrador(20), 0);
    assert_eq!(m.espiar_dados(0x36) & 0x02, 0x02, "OCF1A em TIFR1");
}

#[test]
fn escrever_1_no_tifr_limpa_a_flag() {
    let mut p = escrever(Prog::novo(), OCR1AL, 100);
    p = escrever(p, TCCR1B, 0x08 | 0x01);
    let p = p
        .p(sbis(0x16, 1)) // espera OCF1A
        .p(rjmp(-2))
        .p(in_(18, 0x16)) // r18 = TIFR1 com a flag
        .p(ldi(17, 0x02))
        .p(out(0x16, 17)) // escrever 1 limpa
        .p(in_(19, 0x16))
        .p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(400);
    assert_eq!(m.registrador(18) & 2, 2, "a flag subiu");
    assert_eq!(m.registrador(19) & 2, 0, "e OUT com 1 a apagou");
}

#[test]
fn timer1_le_e_escreve_16_bits_pelo_registrador_temporario() {
    // Escreve 0x1234 em TCNT1 (alto primeiro) com o timer parado e lê de volta (baixo primeiro).
    let p = Prog::novo()
        .p(ldi(16, 0x12))
        .sts(0x85, 16)
        .p(ldi(16, 0x34))
        .sts(0x84, 16)
        .lds(18, 0x84)
        .lds(19, 0x85)
        .p(rjmp(-1));
    let m = rodar(&p, 6);
    assert_eq!((m.registrador(19), m.registrador(18)), (0x12, 0x34));
}

#[test]
fn timer1_pwm_rapido_50hz_para_servo_em_oc1a() {
    // Modo 14 (fast PWM, TOP = ICR1), prescaler 8, ICR1 = 19999 => período 20000 * 8 = 160000
    // ciclos = 10 ms a 16 MHz. COM1A1 = não inversor; OCR1A = 1499.
    let mut principal = Prog::novo().p(sbi(IO_DDRB, 1));
    principal = escrever(principal, ICR1H, 0x4E);
    principal = escrever(principal, ICR1L, 0x1F);
    principal = escrever(principal, OCR1AH, 0x05);
    principal = escrever(principal, OCR1AL, 0xDB);
    principal = escrever(principal, TCCR1A, 0x80 | 0x02); // COM1A1 + WGM11
    principal = escrever(principal, TCCR1B, 0x18 | 0x02).p(rjmp(-1)); // WGM13:12 = 11, CS11
    let mut m = carregar(&principal);
    m.executar_ciclos(160_000 * 5 + 1000);
    let ev: Vec<_> = m
        .eventos_gpio()
        .into_iter()
        .filter(|e| e.porta == Porta::B && e.mudou(1) && e.saida(1))
        .collect();
    let subidas: Vec<u64> = ev.iter().filter(|e| e.nivel(1)).map(|e| e.ciclo).collect();
    let descidas: Vec<u64> = ev.iter().filter(|e| !e.nivel(1)).map(|e| e.ciclo).collect();
    assert!(subidas.len() >= 4 && descidas.len() >= 4, "{ev:?}");
    for par in subidas.windows(2) {
        assert_eq!(par[1] - par[0], 160_000, "período do servo");
    }
    // largura do pulso: OCR1A + 1 ticks de 8 ciclos (a convenção do modelo pode diferir em 1 tick)
    let largura = descidas
        .iter()
        .zip(subidas.iter())
        .map(|(d, s)| d.wrapping_sub(*s))
        .find(|l| *l < 160_000)
        .unwrap();
    assert!(
        (12_000 - 8..=12_000 + 8).contains(&largura),
        "largura {largura} ciclos (~0,75 ms)"
    );
}

#[test]
fn timer0_pwm_rapido_oc0a_em_pd6() {
    // analogWrite(6, 64): fast PWM 8 bits, prescaler 64 => período 256 * 64 = 16384 ciclos (~977 Hz).
    let mut principal = Prog::novo().p(sbi(IO_DDRD, 6));
    principal = escrever(principal, OCR0A, 64);
    principal = escrever(principal, TCCR0A, 0x80 | 0x03);
    principal = escrever(principal, TCCR0B, 0x03).p(rjmp(-1));
    let mut m = carregar(&principal);
    m.executar_ciclos(16_384 * 6);
    let ev: Vec<_> = m
        .eventos_gpio()
        .into_iter()
        .filter(|e| e.porta == Porta::D && e.mudou(6) && e.saida(6))
        .collect();
    let subidas: Vec<u64> = ev.iter().filter(|e| e.nivel(6)).map(|e| e.ciclo).collect();
    let descidas: Vec<u64> = ev.iter().filter(|e| !e.nivel(6)).map(|e| e.ciclo).collect();
    assert!(subidas.len() >= 4, "{ev:?}");
    for par in subidas.windows(2) {
        assert_eq!(par[1] - par[0], 16_384);
    }
    let largura = descidas.iter().find(|d| **d > subidas[1]).unwrap() - subidas[1];
    // 25% do período = 4096 ciclos (+1 tick de 64 pelo "casamento")
    assert!(
        (4096 - 64..=4096 + 64).contains(&largura),
        "largura {largura}"
    );
}

#[test]
fn timer2_normal_prescaler_128() {
    // TOV2 a cada 256 * 128 = 32768 ciclos.
    let p = escrever(Prog::novo(), TCCR2B, 5).p(rjmp(-1)); // CS22:0 = 101 => /128
    let mut m = carregar(&p);
    m.executar_ciclos(3);
    let t0 = m.ciclos();
    m.executar_ate(t0 + 32_768 - 200);
    assert_eq!(m.espiar_dados(0x37) & 1, 0, "ainda não estourou");
    m.executar_ate(t0 + 32_768 + 200);
    assert_eq!(m.espiar_dados(0x37) & 1, 1, "TOV2 levantado");
}

#[test]
fn timer1_ctc_com_icr1_e_prescaler_1024() {
    // Modo 12 (CTC, TOP = ICR1): ICR1 = 15624, prescaler 1024 => 1 s exato a 16 MHz.
    let mut principal = Prog::novo();
    principal = escrever(principal, ICR1H, 0x3D);
    principal = escrever(principal, ICR1L, 0x08);
    principal = escrever(principal, TCCR1B, 0x18 | 0x05).p(rjmp(-1)); // WGM13:12 = 11 -> modo 12
    let mut m = carregar(&principal);
    m.executar_ate(16_000_000 - 100);
    // TIFR1 bit 0 = TOV1 (em CTC sobe no MAX, não sobe), bit 5 = ICF1 (entrada de captura), nada
    assert_eq!(m.espiar_dados(0x36) & 0x01, 0);
    assert!(
        m.contador_timer(1) >= 15_620,
        "TCNT1 = {}",
        m.contador_timer(1)
    );
    m.executar_ate(16_000_000 + 100);
    assert!(m.contador_timer(1) < 10, "zerou: {}", m.contador_timer(1));
}

#[test]
fn contagem_de_ciclos_de_um_programa_de_espera() {
    // Rodar 1 s emulada gasta exatamente 16 milhões de ciclos de CPU.
    let mut m = carregar(&parado());
    m.executar_por(std::time::Duration::from_secs(1));
    assert!(m.ciclos() >= 16_000_000 && m.ciclos() <= 16_000_001);
    assert_eq!(m.tempo_emulado().as_secs(), 1);
}

#[test]
fn timer0_conta_pulsos_no_pino_t0() {
    // CS02:0 = 111: clock externo em PD4 (T0), borda de subida.
    let p = escrever(Prog::novo(), TCCR0B, 0x07).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(10);
    for _ in 0..5 {
        m.definir_pino(Porta::D, 4, Some(true));
        m.executar_ciclos(4);
        m.definir_pino(Porta::D, 4, Some(false));
        m.executar_ciclos(4);
    }
    assert_eq!(m.contador_timer(0), 5);
    // borda de descida (CS02:0 = 110)
    let p = escrever(Prog::novo(), TCCR0B, 0x06).p(rjmp(-1));
    let mut m = carregar(&p);
    m.definir_pino(Porta::D, 4, Some(true));
    m.executar_ciclos(10);
    for _ in 0..3 {
        m.definir_pino(Porta::D, 4, Some(false));
        m.executar_ciclos(4);
        m.definir_pino(Porta::D, 4, Some(true));
        m.executar_ciclos(4);
    }
    assert_eq!(m.contador_timer(0), 3);
}

#[test]
fn timer1_fase_correta_conta_para_cima_e_para_baixo() {
    // Modo 1 (PWM de fase correta 8 bits), prescaler 1: período de 510 ciclos.
    let mut p = escrever(Prog::novo(), TCCR1A, 0x01);
    p = escrever(p, TCCR1B, 0x01).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(6); // LDI+STS duas vezes: o clock começa no fim do segundo STS
    let t0 = m.ciclos();
    m.executar_ate(t0 + 100);
    assert!(
        (99..=101).contains(&m.contador_timer(1)),
        "subindo: {}",
        m.contador_timer(1)
    );
    m.executar_ate(t0 + 255 + 100);
    let c = m.contador_timer(1) as i64;
    assert!(
        (254 - 100 - 4..=254 - 100 + 4).contains(&c),
        "descendo: {c}"
    );
    m.executar_ate(t0 + 510 + 100);
    assert!(
        (99..=101).contains(&m.contador_timer(1)),
        "de novo subindo: {}",
        m.contador_timer(1)
    );
}
