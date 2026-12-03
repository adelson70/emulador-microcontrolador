//! Mede quantos MHz de ATmega328P o emulador roda numa thread só.
//!
//! Use sempre em release: `cargo run --release -p mcu-avr --example desempenho`.
//! Cada cenário roda `SEGUNDOS` segundos emulados (a 16 MHz) e imprime o ritmo em MHz emulados.

#[path = "../testes/comum/mod.rs"]
mod comum;

use comum::*;
use mcu_avr::Atmega328p;
use std::time::Instant;

const SEGUNDOS: u64 = 5;

fn cenario(nome: &str, p: &Prog) {
    let mut mcu = carregar(p);
    let alvo = mcu.frequencia() as u64 * SEGUNDOS;
    let t = Instant::now();
    mcu.executar_ate(alvo);
    let dt = t.elapsed().as_secs_f64();
    report(nome, &mut mcu, dt);
}

fn report(nome: &str, mcu: &mut Atmega328p, dt: f64) {
    let mhz = mcu.ciclos() as f64 / dt / 1e6;
    let minstr = mcu.instrucoes() as f64 / dt / 1e6;
    let eventos = mcu.eventos_gpio().len();
    println!(
        "{nome:<44} {mhz:>8.1} MHz emulados ({:>5.1}x o tempo real) {minstr:>6.1} Minstr/s, {eventos} eventos de GPIO",
        mhz / (mcu.frequencia() as f64 / 1e6)
    );
}

fn main() {
    println!("ATmega328P a 16 MHz, {SEGUNDOS} s emulados por cenário, 1 thread\n");

    // 1. Laço de ULA puro: contador de 24 bits (SUBI/SBCI/SBCI/BRNE) recarregado sem parar.
    let laco = prog(&[
        ldi(24, 0xFF),
        ldi(25, 0xFF),
        ldi(26, 0xFF),
        subi(24, 1),
        sbci(25, 0),
        sbci(26, 0),
        brne(-4),
        rjmp(-8),
    ]);
    cenario("laço de ULA (SUBI/SBCI/BRNE)", &laco);

    // 2. Piscar PB5 com pausa curta: GPIO gerando eventos datados o tempo todo.
    let piscar = prog(&[
        sbi(IO_DDRB, 5),
        sbi(IO_PORTB, 5),
        ldi(16, 100),
        dec(16),
        brne(-2),
        cbi(IO_PORTB, 5),
        ldi(16, 100),
        dec(16),
        brne(-2),
        rjmp(-9),
    ]);
    cenario("piscar PB5 (1 evento a cada ~300 ciclos)", &piscar);

    // 3. Timer0 estourando a cada 256 ciclos com ISR curta: muita interrupção.
    let principal = escrever(escrever(Prog::novo(), 0x6E, 1), 0x45, 1)
        .p(SEI)
        .p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    cenario(
        "Timer0 OVF a cada 256 ciclos + ISR",
        &com_vetores(&[(16, isr)], &principal),
    );

    // 4. Timer1 em CTC comparando a cada 20 ciclos: carga de interrupção extrema.
    let mut principal = escrever(Prog::novo(), 0x88, 19);
    principal = escrever(principal, 0x6F, 0x02);
    principal = escrever(principal, 0x81, 0x09).p(SEI).p(rjmp(-1)); // WGM12 | CS10
    let isr = Prog::novo().p(inc(20)).p(RETI);
    cenario(
        "Timer1 CTC a cada 20 ciclos + ISR",
        &com_vetores(&[(11, isr)], &principal),
    );

    // 5. Dormindo: SLEEP com o Timer1 acordando a cada 2048 ciclos (a CPU salta o tempo).
    let mut principal = escrever(Prog::novo(), 0x53, 1);
    principal = escrever(principal, 0x88, 0xFF);
    principal = escrever(principal, 0x6F, 0x02);
    principal = escrever(principal, 0x81, 0x0A).p(SEI).p(SLEEP).p(rjmp(-2)); // WGM12 | CS11
    let isr = Prog::novo().p(inc(20)).p(RETI);
    cenario(
        "SLEEP acordando a cada 2048 ciclos",
        &com_vetores(&[(11, isr)], &principal),
    );

    // 6. Serial a 115200 baud enviando sem parar (UART + laço de espera).
    let mut principal = escrever(Prog::novo(), 0xC4, 8); // UBRR = 8 (115200 com 16 MHz, U2X = 0 daria 111111)
    principal = escrever(principal, 0xC1, 0x08);
    let principal = principal
        .p(ldi(16, b'x'))
        .lds(17, 0xC0) // espera UDRE
        .p(sbrs(17, 5))
        .p(rjmp(-4))
        .sts(0xC6, 16)
        .p(rjmp(-8));
    let mut mcu = carregar(&principal);
    let alvo = mcu.frequencia() as u64 * SEGUNDOS;
    let t = Instant::now();
    mcu.executar_ate(alvo);
    let dt = t.elapsed().as_secs_f64();
    let enviados = mcu.serial_saida().len();
    report(
        &format!("UART 115200 enviando ({enviados} bytes)"),
        &mut mcu,
        dt,
    );
}
