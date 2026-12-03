//! Benchmark simples: 10 000 recálculos de um circuito típico de bancada.
//! Rode com: `cargo run --release -p eletrica --example desempenho`.

use eletrica::{Circuito, Cor, ModoPino, No, Rebote};
use std::time::Instant;

fn main() {
    let mut c = Circuito::novo();
    let v33 = c.no();
    c.fonte(v33, 3.3);
    let v5 = c.no();
    c.fonte(v5, 5.0);

    // 8 saídas, cada uma com resistor de 220 Ω e LED.
    let mut saidas = Vec::new();
    for _ in 0..8 {
        let g = c.no();
        let p = c.pino(g, 3.3);
        let m = c.no();
        c.resistor(g, m, 220.0);
        c.led(m, No::GND, Cor::Vermelho);
        saidas.push(p);
    }
    // 4 botões com pull-up interno.
    let mut botoes = Vec::new();
    for _ in 0..4 {
        let g = c.no();
        let p = c.pino(g, 3.3);
        c.definir_modo(p, ModoPino::EntradaPullUp);
        botoes.push(c.botao(g, No::GND, Rebote::TIPICO));
    }
    // Potenciômetro no ADC e divisor com LDR.
    let cursor = c.no();
    let pot = c.potenciometro(No::GND, cursor, v33, 10_000.0, 0.5);
    let meio = c.no();
    c.ldr(v33, meio, 100.0);
    c.resistor(meio, No::GND, 10_000.0);
    // Transistor chaveando LED de 5 V.
    let g = c.no();
    let pq = c.pino(g, 3.3);
    let base = c.no();
    c.resistor(g, base, 1_000.0);
    let anodo = c.no();
    c.resistor(v5, anodo, 220.0);
    let col = c.no();
    c.led(anodo, col, Cor::Verde);
    c.npn(col, base, No::GND);
    c.resolver();

    let n = 10_000;
    // 1) Cada recálculo muda de verdade (pino de saída alterna).
    let t = Instant::now();
    for i in 0..n {
        let alvo = i % 2 == 0;
        c.definir_modo(saidas[i % 8], ModoPino::Saida(alvo));
        c.definir_posicao(pot, (i % 100) as f64 / 100.0);
        c.definir_modo(pq, ModoPino::Saida(i % 3 == 0));
        c.resolver();
    }
    let completo = t.elapsed();

    // 2) Nada mudou: o cache responde.
    let t = Instant::now();
    let mut recalculou = 0;
    for _ in 0..n {
        if c.resolver() {
            recalculou += 1;
        }
    }
    let cache = t.elapsed();

    // 3) Botão com rebote (5 trocas) até assentar, 2 000 vezes.
    let t = Instant::now();
    let mut tempo = 0;
    let mut calculos = 0;
    for r in 0..2_000 {
        let b = botoes[r % 4];
        if r % 2 == 0 {
            c.botao_pressionar(b, tempo);
        } else {
            c.botao_soltar(botoes[(r - 1) % 4], tempo);
        }
        if c.resolver() {
            calculos += 1;
        }
        while let Some(prox) = c.proximo_evento_us() {
            tempo = prox;
            c.avancar_ate(prox);
            if c.resolver() {
                calculos += 1;
            }
        }
        tempo += 10_000;
    }
    let rebote = t.elapsed();

    println!("circuito de bancada típico: ~30 nós, 8 LEDs, 4 botões, pot, LDR, NPN");
    println!(
        "{n} recálculos reais:   {:>8.2?}  ({:.2} µs cada)",
        completo,
        completo.as_secs_f64() * 1e6 / n as f64
    );
    println!(
        "{n} chamadas sem mudança: {:>6.2?}  (recalculou {recalculou}; {:.3} µs cada)",
        cache,
        cache.as_secs_f64() * 1e6 / n as f64
    );
    println!(
        "2000 apertos/soltos com rebote: {:>8.2?}  ({calculos} cálculos, {:.2} µs cada)",
        rebote,
        rebote.as_secs_f64() * 1e6 / calculos.max(1) as f64
    );
}
