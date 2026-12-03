//! Testes de GPIO: piscar PB5 com tempos certos a 16 MHz, entradas, pull-up e eventos datados.

mod comum;
use comum::*;
use mcu_avr::{pino_arduino, EstadoPino, Porta};

/// Pisca PB5 com atraso de `3 * n` ciclos (laço DEC/BRNE de um registrador, n <= 255).
fn piscar_curto(n: u8) -> Prog {
    prog(&[
        sbi(IO_DDRB, 5),  // 0
        sbi(IO_PORTB, 5), // 1  <- laço
        ldi(16, n),       // 2
        dec(16),          // 3
        brne(-2),         // 4
        cbi(IO_PORTB, 5), // 5
        ldi(16, n),       // 6
        dec(16),          // 7
        brne(-2),         // 8
        rjmp(-9),         // 9  -> 1
    ])
}

/// Atraso de 24 bits: SUBI/SBCI/SBCI/BRNE gasta 5 ciclos por volta (n voltas = 5n + 2 com os LDI).
fn piscar_meio_segundo() -> Prog {
    let n: u32 = 1_600_000; // 5 * n + 2 ciclos ~ 0,5 s a 16 MHz
    let (b0, b1, b2) = (
        (n & 0xFF) as u8,
        ((n >> 8) & 0xFF) as u8,
        ((n >> 16) & 0xFF) as u8,
    );
    let mut p = prog(&[sbi(IO_DDRB, 5)]); // 0
                                          // 1: SBI PORTB.5
    p = p.p(sbi(IO_PORTB, 5));
    for _ in 0..2 {
        // LDI x3, depois laço de 4 instruções (SUBI, SBCI, SBCI, BRNE -4)
        p = p.p(ldi(24, b0)).p(ldi(25, b1)).p(ldi(26, b2));
        p = p.p(subi(24, 1)).p(sbci(25, 0)).p(sbci(26, 0)).p(brne(-4));
        if p.aqui() < 10 {
            p = p.p(cbi(IO_PORTB, 5));
        }
    }
    let ate_aqui = p.aqui() as i16;
    p.p(rjmp(1 - (ate_aqui + 1)))
}

#[test]
fn pisca_pb5_com_periodo_exato_em_ciclos() {
    let n = 100u8;
    let mut m = carregar(&piscar_curto(n));
    m.executar_ciclos(5000);
    let ev: Vec<_> = m
        .eventos_gpio()
        .into_iter()
        .filter(|e| e.porta == Porta::B && e.mudou(5))
        .collect();
    // o primeiro evento é DDRB (vira saída, nível 0 ainda); depois sobe, desce, sobe...
    let subidas: Vec<u64> = ev
        .iter()
        .filter(|e| e.nivel(5) && e.saida(5))
        .map(|e| e.ciclo)
        .collect();
    let descidas: Vec<u64> = ev
        .iter()
        .filter(|e| !e.nivel(5) && e.saida(5))
        .map(|e| e.ciclo)
        .collect();
    assert!(subidas.len() >= 5 && !descidas.is_empty(), "{ev:?}");
    let n = n as u64;
    // período = SBI 2 + 3n + CBI 2 + 3n + RJMP 2
    for par in subidas.windows(2) {
        assert_eq!(par[1] - par[0], 6 * n + 6);
    }
    // nível alto = 3n + 2 ; nível baixo = 3n + 4
    assert_eq!(descidas[0] - subidas[0], 3 * n + 2);
    assert_eq!(subidas[1] - descidas[0], 3 * n + 4);
}

#[test]
fn pisca_pb5_a_meio_segundo_em_16_mhz() {
    let mut m = carregar(&piscar_meio_segundo());
    m.executar_por(std::time::Duration::from_millis(2100));
    let ev = m.eventos_gpio();
    let subidas: Vec<u64> = ev
        .iter()
        .filter(|e| e.mudou(5) && e.nivel(5) && e.saida(5))
        .map(|e| e.ciclo)
        .collect();
    let descidas: Vec<u64> = ev
        .iter()
        .filter(|e| e.mudou(5) && !e.nivel(5) && e.saida(5))
        .map(|e| e.ciclo)
        .collect();
    assert!(subidas.len() >= 2 && descidas.len() >= 2, "{ev:?}");
    // cada atraso = 3 LDI + 5 * n - 1 = 5n + 2 ciclos
    let n = 1_600_000u64;
    assert_eq!(descidas[0] - subidas[0], 5 * n + 2 + 2);
    assert_eq!(subidas[1] - descidas[0], 5 * n + 2 + 2 + 2);
    let alto_ns = m.ciclo_para_ns(descidas[0]) - m.ciclo_para_ns(subidas[0]);
    assert!(
        (alto_ns as i64 - 500_000_000).abs() < 2_000,
        "alto = {alto_ns} ns"
    );
}

#[test]
fn estado_do_pino_saida_entrada_e_pullup() {
    let mut m = carregar(&prog(&[
        sbi(IO_DDRB, 5),
        sbi(IO_PORTB, 5),
        sbi(IO_PORTB, 0), // PB0 entrada com pull-up
        nop(),
    ]));
    assert_eq!(m.estado_pino(Porta::B, 5), EstadoPino::Entrada);
    m.passo();
    assert_eq!(m.estado_pino(Porta::B, 5), EstadoPino::Baixo);
    m.passo();
    assert_eq!(m.estado_pino(Porta::B, 5), EstadoPino::Alto);
    m.passo();
    assert_eq!(m.estado_pino(Porta::B, 0), EstadoPino::EntradaPullUp);
    assert!(m.nivel_pino(Porta::B, 0), "pull-up flutuando lê 1");
    m.definir_pino(Porta::B, 0, Some(false));
    assert!(!m.nivel_pino(Porta::B, 0), "botão puxa para 0");
    m.definir_pino(Porta::B, 0, None);
    assert!(m.nivel_pino(Porta::B, 0));
}

#[test]
fn entrada_lida_por_in_e_sbic() {
    // Lê PIND em r16 e PINC.2 com SBIC.
    let p = prog(&[in_(16, IO_PIND), sbic(IO_PINC, 2), ldi(17, 0xAA), nop()]);
    let mut m = carregar(&p);
    m.definir_pino(Porta::D, 3, Some(true));
    m.definir_pino(Porta::C, 2, Some(true));
    m.passo();
    m.passo();
    m.passo();
    assert_eq!(m.registrador(16), 0b0000_1000);
    assert_eq!(m.registrador(17), 0xAA, "SBIC com bit 1 não pulou");
}

#[test]
fn escrever_1_em_pin_inverte_port() {
    let mut m = carregar(&prog(&[
        sbi(IO_DDRB, 5),
        sbi(IO_PINB, 5), // toggle
        sbi(IO_PINB, 5), // toggle de volta
    ]));
    m.passo();
    m.passo();
    assert_eq!(m.espiar_dados(0x25), 0x20);
    assert!(m.nivel_pino(Porta::B, 5));
    m.passo();
    assert_eq!(m.espiar_dados(0x25), 0x00);
}

#[test]
fn eventos_trazem_ddr_e_valor_anterior() {
    let mut m = carregar(&prog(&[
        ldi(16, 0x0F),
        out(IO_DDRB, 16),
        out(IO_PORTB, 16),
        ldi(16, 0x01),
        out(IO_PORTB, 16),
    ]));
    m.executar_ciclos(10);
    let ev = m.eventos_gpio();
    let ultimo = ev.last().unwrap();
    assert_eq!(
        (ultimo.porta, ultimo.valor, ultimo.anterior, ultimo.ddr),
        (Porta::B, 0x01, 0x0F, 0x0F)
    );
    // OUT efetiva no fim do seu primeiro (e único) ciclo: LDI(1) + OUT(1) => ciclo 2
    assert_eq!(ev[0].ciclo, 2);
    let ciclos: Vec<u64> = ev.iter().map(|e| e.ciclo).collect();
    assert!(ciclos.windows(2).all(|w| w[0] <= w[1]), "em ordem de ciclo");
    assert!(m.eventos_gpio().is_empty(), "retirar esvazia a fila");
}

#[test]
fn mapeamento_dos_pinos_do_arduino() {
    assert_eq!(pino_arduino(13), Some((Porta::B, 5)));
    assert_eq!(pino_arduino(0), Some((Porta::D, 0)));
    assert_eq!(pino_arduino(7), Some((Porta::D, 7)));
    assert_eq!(pino_arduino(8), Some((Porta::B, 0)));
    assert_eq!(pino_arduino(14), Some((Porta::C, 0)));
    assert_eq!(pino_arduino(19), Some((Porta::C, 5)));
    assert_eq!(pino_arduino(20), None);
}

#[test]
fn mudanca_de_pino_dispara_pcint() {
    // PCINT0 (porta B): PCICR bit 0, PCMSK0 bit 4. Vetor 3 em 0x0006.
    let mut p = Prog::novo()
        .p(rjmp(7)) // 0: reset -> 8
        .p(nop()) // 1
        .p(nop()) // 2
        .p(nop()) // 3
        .p(nop()) // 4
        .p(nop()) // 5
        .p(rjmp(1)) // 6: vetor PCINT0 -> 8? (substituído abaixo)
        .p(nop());
    p.0[6] = rjmp(10); // vetor 3 está na palavra 6 -> manipulador em 17
                       // 8..: configura
    p = p
        .p(ldi(16, 0x01)) // 8
        .sts(0x68, 16) // 9,10 PCICR
        .p(ldi(16, 0x10)) // 11
        .sts(0x6B, 16) // 12,13 PCMSK0
        .p(SEI) // 14
        .p(rjmp(-1)) // 15 laço
        .p(nop()); // 16
    p = p.p(ldi(20, 0x77)).p(RETI); // 17,18
    let mut m = carregar(&p);
    m.executar_ciclos(100);
    assert_eq!(m.registrador(20), 0);
    m.definir_pino(Porta::B, 4, Some(true));
    m.executar_ciclos(100);
    assert_eq!(m.registrador(20), 0x77, "o manipulador de PCINT0 rodou");
}

#[test]
fn int0_por_borda_de_descida() {
    // EICRA = ISC01 (borda de descida), EIMSK = INT0; vetor 1 na palavra 2.
    let p = Prog::novo()
        .p(rjmp(15)) // 0 -> 16
        .p(nop()) // 1
        .p(rjmp(2)) // 2: vetor INT0 -> 5? (palavra 2+1+2 = 5)
        .p(nop()) // 3
        .p(nop()) // 4
        .p(ldi(20, 0x55)) // 5 manipulador
        .p(RETI) // 6
        .em(0);
    let mut p = p;
    // completa até 16
    while p.0.len() < 16 {
        p.0.push(nop());
    }
    let p = p
        .p(ldi(16, 0x02))
        .sts(0x69, 16) // EICRA
        .p(ldi(16, 0x01))
        .p(out(0x1D, 16)) // EIMSK (E/S 0x1D = dados 0x3D)
        .p(SEI)
        .p(rjmp(-1));
    let mut m = carregar(&p);
    m.definir_pino(Porta::D, 2, Some(true));
    m.executar_ciclos(50);
    assert_eq!(m.registrador(20), 0, "nível alto não dispara");
    m.definir_pino(Porta::D, 2, Some(false));
    m.executar_ciclos(50);
    assert_eq!(m.registrador(20), 0x55, "borda de descida disparou INT0");
}
