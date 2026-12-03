//! Testes de SPI, TWI, watchdog, modos de sono, captura de entrada, comparador, gatilhos do ADC
//! e do ATmega2560 (PC de 22 bits, portas estendidas, USART1, Timer3, INT4, MUX5), com
//! programas montados à mão.

mod comum;
use comum::*;
use mcu_avr::{EventoGpio, McuAvr, Porta, TipoEventoI2c, ATMEGA2560};

const SPCR: u16 = 0x4C;
const SPSR: u16 = 0x4D;
const SPDR: u16 = 0x4E;
const ACSR: u16 = 0x50;
const SMCR: u16 = 0x53;
const MCUSR: u16 = 0x54;
const RAMPZ: u16 = 0x5B;
const EIND: u16 = 0x5C;
const WDTCSR: u16 = 0x60;
const EICRA: u16 = 0x69;
const EICRB: u16 = 0x6A;
const EIMSK: u16 = 0x3D;
const TIMSK0: u16 = 0x6E;
const TCCR0B: u16 = 0x45;
const TCCR1A: u16 = 0x80;
const TCCR1B: u16 = 0x81;
const ICR1L: u16 = 0x86;
const ICR1H: u16 = 0x87;
const OCR1AH: u16 = 0x89;
const OCR1AL: u16 = 0x88;
const OCR1CL: u16 = 0x8C;
const TIFR1: u16 = 0x36;
const ADCL: u16 = 0x78;
const ADCH: u16 = 0x79;
const ADCSRA: u16 = 0x7A;
const ADCSRB: u16 = 0x7B;
const ADMUX: u16 = 0x7C;
const TWBR: u16 = 0xB8;
const TWSR: u16 = 0xB9;
const TWCR: u16 = 0xBC;

/// SCK e MOSI decodificados: o valor de MOSI em cada subida de SCK.
fn mosi_nas_subidas(ev: &[EventoGpio], porta: Porta, sck: u8, mosi: u8) -> Vec<u8> {
    let mut antes = None;
    let mut bits = vec![];
    for e in ev.iter().filter(|e| e.porta == porta && e.saida(sck)) {
        let s = e.nivel(sck);
        if antes == Some(false) && s {
            bits.push(e.nivel(mosi) as u8);
        }
        antes = Some(s);
    }
    bits
}

fn byte_de(bits: &[u8], lsb: bool) -> u8 {
    let mut v = 0u8;
    for (i, b) in bits.iter().enumerate() {
        let pos = if lsb { i } else { 7 - i };
        v |= b << pos;
    }
    v
}

fn spi_prog(spcr: u8, byte: u8) -> Prog {
    let p = Prog::novo()
        .p(sbi(IO_DDRB, 5))
        .p(sbi(IO_DDRB, 3))
        .p(sbi(IO_DDRB, 2));
    let p = escrever(p, SPCR, spcr);
    escrever(p, SPDR, byte).p(rjmp(-1))
}

#[test]
fn spi_modo_0_fosc_4_tira_8_bits_em_32_ciclos() {
    let mut m = carregar(&spi_prog(0x50, 0xA5)); // SPE | MSTR
    m.definir_pino(Porta::B, 4, Some(true)); // MISO em 1
    m.executar_ciclos(200);
    let tr = m.spi_transferencias();
    assert_eq!(tr.len(), 1);
    assert_eq!(tr[0].fim - tr[0].inicio, 32);
    assert_eq!((tr[0].enviado, tr[0].recebido), (0xA5, 0xFF));
    assert_eq!(m.espiar_dados(SPSR) & 0x80, 0x80, "SPIF");
    assert_eq!(m.espiar_dados(SPDR), 0xFF);
    let ev = m.eventos_gpio();
    let bits = mosi_nas_subidas(&ev, Porta::B, 5, 3);
    assert_eq!(bits.len(), 8);
    assert_eq!(byte_de(&bits, false), 0xA5);
    // SCK termina em repouso (0 no modo 0).
    assert!(!m.nivel_pino(Porta::B, 5));
}

#[test]
fn spi_modo_3_lsb_primeiro_e_miso_lido_do_pino() {
    // SPE | MSTR | DORD | CPOL | CPHA, fosc/16.
    let mut m = carregar(&spi_prog(0x7D, 0x31));
    m.definir_pino(Porta::B, 4, Some(false));
    m.executar_ciclos(400);
    let tr = m.spi_transferencias();
    assert_eq!(tr[0].fim - tr[0].inicio, 128);
    assert_eq!(tr[0].recebido, 0x00);
    // Ao ligar o SPI com CPOL = 1, o SCK vai do 0 da porta para o repouso em 1 (uma subida
    // real, antes da transferência). Só contam as bordas da transferência.
    let ev: Vec<_> = m
        .eventos_gpio()
        .into_iter()
        .filter(|e| e.ciclo >= tr[0].inicio)
        .collect();
    // Modo 3: amostra na subida (segunda borda); repouso em 1.
    let bits = mosi_nas_subidas(&ev, Porta::B, 5, 3);
    assert_eq!(bits.len(), 8);
    assert_eq!(byte_de(&bits, true), 0x31);
    assert!(m.nivel_pino(Porta::B, 5), "SCK em repouso alto");
}

#[test]
fn spi_escrever_durante_a_transferencia_marca_wcol() {
    // fosc/128: a transferência dura 1024 ciclos; a segunda escrita chega no meio dela.
    let base = spi_prog(0x53, 0x11).0;
    let p = escrever(Prog(base[..base.len() - 1].to_vec()), SPDR, 0x22);
    let mut m = carregar(&p.p(rjmp(-1)));
    m.executar_ciclos(2000);
    let tr = m.spi_transferencias();
    assert_eq!(tr.len(), 1, "a segunda escrita foi ignorada");
    assert_eq!(tr[0].enviado, 0x11);
    assert_eq!(m.espiar_dados(SPSR) & 0x40, 0x40, "WCOL");
}

#[test]
fn spi_interrupcao_limpa_spif_ao_atender() {
    let principal = spi_prog(0xD0, 0x5A).0; // SPIE | SPE | MSTR
    let mut principal = Prog(principal[..principal.len() - 1].to_vec());
    principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let mut m = carregar(&com_vetores(&[(17, isr)], &principal));
    m.executar_ciclos(300);
    assert_eq!(m.registrador(20), 1);
    assert_eq!(m.espiar_dados(SPSR) & 0x80, 0, "SPIF limpo pelo hardware");
}

/// Espera TWINT (LDS r17,TWCR; SBRS r17,7; RJMP de volta).
fn esperar_twint(p: Prog) -> Prog {
    p.lds(17, TWCR).p(sbrs(17, 7)).p(rjmp(-4))
}

#[test]
fn twi_start_e_stop_nos_pinos_com_tempo_do_twbr() {
    let mut p = escrever(Prog::novo(), TWBR, 72); // 100 kHz a 16 MHz: 160 ciclos por bit
    p = escrever(p, TWCR, 0xA4); // TWINT | TWSTA | TWEN
    p = esperar_twint(p);
    p = escrever(p, TWCR, 0x94); // TWINT | TWSTO | TWEN
    let mut m = carregar(&p.p(rjmp(-1)));
    m.executar_ciclos(1000);
    assert_eq!(m.espiar_dados(TWSR) & 0xF8, 0xF8, "barramento livre");
    assert_eq!(
        m.espiar_dados(TWCR) & 0x10,
        0,
        "TWSTO volta a 0 depois do STOP"
    );
    let ev = m.eventos_gpio();
    // SDA = PC4, SCL = PC5. Linha "baixa" = pino como saída em 0 (dreno aberto).
    let baixo = |e: &EventoGpio, b: u8| e.saida(b) && !e.nivel(b);
    let mut sda = false;
    let mut scl = false;
    let mut marcos = vec![];
    for e in ev.iter().filter(|e| e.porta == Porta::C) {
        let (nsda, nscl) = (baixo(e, 4), baixo(e, 5));
        if nsda != sda {
            marcos.push((e.ciclo, if nsda { "SDA↓" } else { "SDA↑" }, scl));
        }
        if nscl != scl {
            marcos.push((e.ciclo, if nscl { "SCL↓" } else { "SCL↑" }, nsda));
        }
        sda = nsda;
        scl = nscl;
    }
    let nomes: Vec<_> = marcos.iter().map(|m| m.1).collect();
    assert_eq!(nomes, ["SDA↓", "SCL↓", "SCL↑", "SDA↑"]);
    // START: SDA desce com SCL alto; meio bit depois SCL desce.
    assert!(!marcos[0].2, "SCL alto no START");
    assert_eq!(marcos[1].0 - marcos[0].0, 80);
    // STOP: SDA sobe com SCL alto, meio bit depois de SCL subir.
    assert_eq!(marcos[3].0 - marcos[2].0, 80);
    let tipos: Vec<_> = m.eventos_i2c().into_iter().map(|e| e.tipo).collect();
    assert_eq!(tipos, [TipoEventoI2c::Inicio, TipoEventoI2c::Parada]);
}

// ------------------------------------------------------------------ watchdog

/// Liga o watchdog com a sequência do WDCE (STS WDTCSR duas vezes).
fn ligar_watchdog(p: Prog, valor: u8) -> Prog {
    escrever(escrever(p, WDTCSR, 0x18), WDTCSR, valor)
}

#[test]
fn watchdog_reinicia_em_16_ms_e_marca_wdrf() {
    let p = ligar_watchdog(Prog::novo().p(inc(20)), 0x08).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(255_000);
    assert_eq!(m.resets_watchdog(), 0);
    m.executar_ciclos(2_000);
    assert_eq!(
        m.resets_watchdog(),
        1,
        "2048 ciclos de 128 kHz = 256 000 a 16 MHz"
    );
    assert_eq!(m.espiar_dados(MCUSR) & 0x08, 0x08, "WDRF");
    assert_eq!(
        m.espiar_dados(WDTCSR) & 0x08,
        0x08,
        "continua ligado depois do reset"
    );
    assert_eq!(
        m.registrador(20),
        1,
        "registradores zerados e o programa recomeçou"
    );
}

#[test]
fn wdr_adia_o_reset() {
    // Laço com WDR a cada ~1000 ciclos.
    let laco = [ldi(24, 250), 0x95A8, dec(24), brne(-2), rjmp(-5)];
    let p = ligar_watchdog(Prog::novo(), 0x08);
    let p = laco.iter().fold(p, |p, &w| p.p(w));
    let mut m = carregar(&p);
    m.executar_ciclos(2_000_000);
    assert_eq!(m.resets_watchdog(), 0);
}

#[test]
fn watchdog_nao_desliga_sem_a_sequencia() {
    let p = escrever(ligar_watchdog(Prog::novo(), 0x08), WDTCSR, 0x00).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(300_000);
    assert_eq!(m.resets_watchdog(), 1);
}

#[test]
fn watchdog_desliga_com_a_sequencia() {
    let p = ligar_watchdog(ligar_watchdog(Prog::novo(), 0x08), 0x00).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(600_000);
    assert_eq!(m.resets_watchdog(), 0);
}

// ------------------------------------------------------------------ sono

fn sono_com_timer0(smcr: u8) -> McuAvr {
    let p = escrever(Prog::novo(), TCCR0B, 1);
    let p = escrever(p, SMCR, smcr).p(SLEEP).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(1_000);
    m
}

#[test]
fn idle_mantem_o_timer0_e_power_down_para() {
    let mut m = sono_com_timer0(0x01); // idle
    let a = m.contador_timer(0);
    m.executar_ciclos(100);
    assert_ne!(m.contador_timer(0), a, "idle: timer anda");
    for smcr in [0x05u8, 0x07, 0x0D, 0x0F, 0x03] {
        // power-down, power-save, standby, extended standby, redução de ruído do ADC
        let mut m = sono_com_timer0(smcr);
        assert!(m.dormindo());
        let a = m.contador_timer(0);
        m.executar_ciclos(100_000);
        assert_eq!(m.contador_timer(0), a, "SMCR = {smcr:#04x}: timer parado");
    }
}

#[test]
fn power_down_nao_acorda_com_timer_e_acorda_com_int0_em_nivel() {
    // Timer0 com interrupção de estouro e INT0 por nível baixo; dorme em power-down.
    let mut p = escrever(Prog::novo(), TIMSK0, 1);
    p = escrever(p, TCCR0B, 1);
    p = escrever(p, EICRA, 0);
    p = escrever(p, EIMSK, 1);
    p = escrever(p, SMCR, 0x05).p(SEI).p(SLEEP).p(rjmp(-1));
    let isr_int0 = escrever(Prog::novo().p(inc(21)), EIMSK, 0).p(RETI);
    let isr_t0 = Prog::novo().p(inc(22)).p(RETI);
    let mut m = carregar(&com_vetores(&[(1, isr_int0), (16, isr_t0)], &p));
    // INT0 por nível baixo: PD2 em 1 até a hora de acordar (pino solto lê 0 e dispararia já).
    m.definir_pino(Porta::D, 2, Some(true));
    m.executar_ciclos(100_000);
    assert!(m.dormindo());
    assert_eq!(
        m.registrador(22),
        0,
        "estouro do timer não acorda power-down"
    );
    let t0 = m.ciclos();
    m.definir_pino(Porta::D, 2, Some(false));
    while m.registrador(21) == 0 {
        m.passo();
        assert!(m.ciclos() - t0 < 100_000);
    }
    // 16K ciclos de partida do cristal + 4 de acordar + 4 da interrupção.
    assert!(m.ciclos() - t0 >= 16_384 + 8, "{}", m.ciclos() - t0);
}

#[test]
fn reducao_de_ruido_comeca_a_conversao_do_adc() {
    let mut p = escrever(Prog::novo(), ADMUX, 0x40);
    p = escrever(p, ADCSRA, 0x8F); // ADEN | ADIE | /128
    p = escrever(p, SMCR, 0x03).p(SEI).p(SLEEP).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let mut m = carregar(&com_vetores(&[(21, isr)], &p));
    m.adc_definir_canal(0, 2.5);
    m.executar_ciclos(4_000);
    assert_eq!(m.registrador(20), 1, "a conversão terminou e acordou a CPU");
    assert_eq!((m.espiar_dados(ADCH), m.espiar_dados(ADCL)), (0x02, 0x00));
}

// ------------------------------------------------------------------ ADC, captura, comparador

#[test]
fn adc_disparado_pelo_estouro_do_timer0() {
    let mut p = escrever(Prog::novo(), ADMUX, 0x40);
    p = escrever(p, ADCSRB, 4); // ADTS = estouro do Timer0
    p = escrever(p, ADCSRA, 0xA7); // ADEN | ADATE | /128, sem ADSC
    p = escrever(p, TCCR0B, 1).p(rjmp(-1));
    let mut m = carregar(&p);
    m.adc_definir_canal(0, 1.0);
    m.executar_ciclos(200);
    assert_eq!(m.espiar_dados(ADCSRA) & 0x40, 0, "ainda não disparou");
    m.executar_ciclos(150);
    assert_eq!(
        m.espiar_dados(ADCSRA) & 0x40,
        0x40,
        "TOV0 disparou a conversão"
    );
    m.executar_ciclos(4_000);
    assert_eq!(
        u16::from(m.espiar_dados(ADCH)) << 8 | u16::from(m.espiar_dados(ADCL)),
        204
    );
}

#[test]
fn captura_de_entrada_na_borda_de_descida() {
    let mut p = escrever(Prog::novo(), TCCR1A, 0);
    p = escrever(p, TCCR1B, 0x01).p(rjmp(-1)); // ICES1 = 0 (descida), prescaler 1
    let mut m = carregar(&p);
    m.definir_pino(Porta::B, 0, Some(true));
    m.executar_ciclos(1_000);
    assert_eq!(m.espiar_dados(TIFR1) & 0x20, 0, "subida não captura");
    let c = m.ciclos();
    m.definir_pino(Porta::B, 0, Some(false));
    assert_eq!(m.espiar_dados(TIFR1) & 0x20, 0x20, "ICF1");
    let icr = u16::from(m.espiar_dados(ICR1H)) << 8 | u16::from(m.espiar_dados(ICR1L));
    // O Timer1 começa no fim do STS de TCCR1B: LDI + STS (TCCR1A) + LDI + STS = 6 ciclos.
    assert!(
        (c as i64 - 6 - icr as i64).abs() <= 1,
        "ICR1 = {icr}, ciclo {c}"
    );
}

#[test]
fn comparador_com_bandgap_captura_no_timer1() {
    let mut p = escrever(Prog::novo(), TCCR1B, 0x41); // ICES1 = subida, prescaler 1
    p = escrever(p, ACSR, 0x44).p(rjmp(-1)); // ACBG | ACIC
    let mut m = carregar(&p);
    m.comparador_definir(1, 2.0); // AIN1 > 1,1 V: ACO = 0
    m.executar_ciclos(500);
    assert!(!m.comparador_saida());
    m.comparador_definir(1, 0.5); // 1,1 V > 0,5 V: ACO sobe
    assert!(m.comparador_saida());
    assert_eq!(m.espiar_dados(ACSR) & 0x10, 0x10, "ACI");
    assert_eq!(
        m.espiar_dados(TIFR1) & 0x20,
        0x20,
        "captura pelo comparador"
    );
    let icr = u16::from(m.espiar_dados(ICR1H)) << 8 | u16::from(m.espiar_dados(ICR1L));
    assert!((490..=500).contains(&icr), "{icr}");
}

// ------------------------------------------------------------------ ATmega2560

fn mega(p: &Prog) -> McuAvr {
    let mut m = McuAvr::com_modelo(&ATMEGA2560, 16_000_000);
    m.carregar_binario(&p.bytes()).unwrap();
    m
}

/// Tabela de 57 vetores (114 palavras) do ATmega2560 com RJMP para as rotinas.
fn com_vetores_mega(vetores: &[(usize, Prog)], principal: &Prog) -> Prog {
    let n = 114;
    let mut tabela = vec![0u16; n];
    let mut corpo = principal.0.clone();
    let mut destinos = Vec::new();
    for (v, h) in vetores {
        destinos.push((*v, n + corpo.len()));
        corpo.extend_from_slice(&h.0);
    }
    tabela[0] = rjmp(n as i16 - 1);
    for (v, dest) in destinos {
        let slot = v * 2;
        tabela[slot] = rjmp(dest as i16 - (slot as i16 + 1));
    }
    tabela.extend(corpo);
    Prog(tabela)
}

#[test]
fn mega_call_e_ret_empilham_3_bytes_e_custam_5_ciclos() {
    let p = Prog::novo().call(4).p(rjmp(-1)).p(nop()).p(RET);
    let mut m = mega(&p);
    assert_eq!(m.sp(), 0x21FF);
    assert_eq!(m.passo(), 5, "CALL");
    assert_eq!(m.pc(), 4);
    assert_eq!(m.sp(), 0x21FC);
    assert_eq!(m.espiar_dados(0x21FF), 2, "byte baixo do retorno no topo");
    assert_eq!(m.espiar_dados(0x21FD), 0, "byte alto (bits 16..21)");
    assert_eq!(m.passo(), 5, "RET");
    assert_eq!(m.pc(), 2);
    assert_eq!(m.sp(), 0x21FF);
}

#[test]
fn mega_eijmp_eicall_e_elpm_passam_dos_64_k() {
    let mut p = escrever(Prog::novo(), RAMPZ, 1);
    p = p.p(ldi(30, 0x02)).p(ldi(31, 0x00)); // Z = 2 => byte 0x10002
    p = p.p(0x95D8); // ELPM: R0 <- flash[RAMPZ:Z]
    p = p.p(0x9017); // ELPM R1, Z+
    p = escrever(p, EIND, 1);
    p = p.p(ldi(30, 0x10)).p(ldi(31, 0x00));
    p = p.p(0x9519); // EICALL para 0x10010
    let mut bytes = p.bytes();
    bytes.resize(0x20040, 0xFF);
    bytes[0x10002] = 0xAB;
    bytes[0x10003] = 0xCD;
    // Em 0x10010 (palavra): LDI R20, 0x77 ; RJMP .-1
    let alvo = 0x10010 * 2;
    bytes[alvo..alvo + 4].copy_from_slice(&[0x47, 0xE7, 0xFF, 0xCF]);
    let mut m = McuAvr::com_modelo(&ATMEGA2560, 16_000_000);
    m.carregar_binario(&bytes).unwrap();
    m.executar_ciclos(100);
    assert_eq!(m.registrador(0), 0xAB);
    // O ELPM implícito (R0) não avança o Z: o `ELPM R1, Z+` lê o mesmo 0x10002.
    assert_eq!(m.registrador(1), 0xAB);
    assert_eq!(m.registrador(30), 0x10, "Z recarregado depois do Z+");
    assert_eq!(m.registrador(20), 0x77, "EICALL chegou em 0x10010");
    assert_eq!(m.espiar_dados(0x21FD), 0, "retorno de EICALL tem 3 bytes");
    assert_eq!(m.instrucoes_desconhecidas(), 0);
}

#[test]
fn eijmp_nao_existe_no_atmega328p() {
    let mut m = carregar(&prog(&[0x9419, ldi(16, 1), rjmp(-1)]));
    m.executar_ciclos(10);
    assert_eq!(m.registrador(16), 1);
    assert_eq!(m.instrucoes_desconhecidas(), 1);
}

#[test]
fn mega_interrupcao_custa_5_ciclos_e_usa_o_vetor_23() {
    let mut p = escrever(Prog::novo(), TIMSK0, 1);
    p = escrever(p, TCCR0B, 1).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let mut m = mega(&com_vetores_mega(&[(23, isr)], &p));
    let mut visto = false;
    for _ in 0..1000 {
        let antes = m.pc();
        let c = m.passo();
        if m.pc() == 46 && antes != 45 {
            assert_eq!(c, 5, "latência");
            assert_eq!(m.sp(), 0x21FC, "3 bytes na pilha");
            visto = true;
            break;
        }
    }
    assert!(visto);
    // Prescaler 1: o próximo estouro vem 256 ciclos depois; 100 bastam para a ISR terminar.
    m.executar_ciclos(100);
    assert_eq!(m.registrador(20), 1);
}

#[test]
fn mega_portas_h_e_l_na_es_estendida() {
    let mut p = escrever(Prog::novo(), 0x10A, 0xFF); // DDRL
    p = escrever(p, 0x10B, 0x55); // PORTL
    p = escrever(p, 0x101, 0x01); // DDRH
    p = escrever(p, 0x100, 0x01).p(rjmp(-1)); // PINH: inverte PORTH0
    let mut m = mega(&p);
    m.executar_ciclos(50);
    let ev = m.eventos_gpio();
    let l: Vec<_> = ev.iter().filter(|e| e.porta == Porta::L).collect();
    assert_eq!(l.last().unwrap().valor, 0x55);
    assert!(m.nivel_pino(Porta::H, 0));
    assert_eq!(m.estado_pino(Porta::L, 1), mcu_avr::EstadoPino::Baixo);
    assert_eq!(m.estado_pino(Porta::L, 0), mcu_avr::EstadoPino::Alto);
}

#[test]
fn mega_usart1_envia() {
    let mut p = escrever(Prog::novo(), 0xCC, 103); // UBRR1L: 9600 baud
    p = escrever(p, 0xC9, 0x08); // UCSR1B = TXEN
    p = escrever(p, 0xCE, b'A').p(rjmp(-1)); // UDR1
    let mut m = mega(&p);
    m.executar_ciclos(20_000);
    assert_eq!(m.serial_texto_de(1), b"A");
    assert!(m.serial_texto_de(0).is_empty());
    assert_eq!(m.baud_serial_de(1), 9615);
}

#[test]
fn mega_timer3_ctc_alterna_oc3a_em_pe3() {
    let mut p = escrever(Prog::novo(), 0x2D, 0x08); // DDRE bit 3
    p = escrever(p, 0x98, 99); // OCR3AL
    p = escrever(p, 0x90, 0x40); // TCCR3A: COM3A0 (alterna)
    p = escrever(p, 0x91, 0x09).p(rjmp(-1)); // TCCR3B: WGM32 (CTC) | CS30
    let mut m = mega(&p);
    m.executar_ciclos(1_000);
    let ev = m.eventos_gpio();
    let b: Vec<u64> = ev
        .iter()
        .filter(|e| e.porta == Porta::E && e.mudou(3))
        .map(|e| e.ciclo)
        .collect();
    assert!(b.len() >= 8);
    for w in b[1..].windows(2) {
        assert_eq!(w[1] - w[0], 100);
    }
}

#[test]
fn mega_oc1c_em_pb7() {
    let mut p = escrever(Prog::novo(), 0x24, 0x80); // DDRB bit 7
    p = escrever(p, OCR1AH, 0);
    p = escrever(p, OCR1AL, 199);
    p = escrever(p, OCR1CL, 50);
    p = escrever(p, TCCR1A, 0x04); // COM1C0: alterna OC1C
    p = escrever(p, TCCR1B, 0x09).p(rjmp(-1)); // CTC, prescaler 1
    let mut m = mega(&p);
    m.executar_ciclos(2_000);
    let ev = m.eventos_gpio();
    let b: Vec<u64> = ev
        .iter()
        .filter(|e| e.porta == Porta::B && e.mudou(7))
        .map(|e| e.ciclo)
        .collect();
    assert!(b.len() >= 8);
    for w in b.windows(2) {
        assert_eq!(w[1] - w[0], 200);
    }
    assert_eq!(m.espiar_dados(TIFR1) & 0x08, 0x08, "OCF1C");
}

#[test]
fn mega_int4_na_borda_de_descida_de_pe4() {
    let mut p = escrever(Prog::novo(), EICRB, 0x02); // ISC41: descida
    p = escrever(p, EIMSK, 0x10).p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let mut m = mega(&com_vetores_mega(&[(5, isr)], &p));
    m.definir_pino(Porta::E, 4, Some(true));
    m.executar_ciclos(100);
    assert_eq!(m.registrador(20), 0);
    m.definir_pino(Porta::E, 4, Some(false));
    m.executar_ciclos(100);
    assert_eq!(m.registrador(20), 1);
}

#[test]
fn mega_adc_canal_8_com_mux5() {
    let mut p = escrever(Prog::novo(), ADCSRB, 0x08); // MUX5
    p = escrever(p, ADMUX, 0x40);
    p = escrever(p, ADCSRA, 0xC7).p(rjmp(-1));
    let mut m = mega(&p);
    m.adc_definir_canal(8, 1.25);
    m.adc_definir_canal(0, 4.0);
    m.executar_ciclos(4_000);
    assert_eq!(
        u16::from(m.espiar_dados(ADCH)) << 8 | u16::from(m.espiar_dados(ADCL)),
        256
    );
}
