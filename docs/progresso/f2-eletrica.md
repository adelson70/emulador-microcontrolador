# Progresso — f2-eletrica (solver elétrico, D6)

Ramo `fase/f2-eletrica`. Data: 03/12/2026.

## O que foi feito

Crate novo `eletrica/` (membro do workspace, **sem dependências**): netlist + análise nodal.

- **Netlist:** `No` (GND = `No::GND`) e `Id` por elemento. Elementos: resistor, fio, fonte de
  tensão (3V3/5V/…), pino de MCU, LED, botão, potenciômetro, LDR, NTC, NPN, MOSFET-N.
- **Pino:** alta impedância, entrada, pull-up, pull-down (45 kΩ), saída push-pull (25 Ω),
  saída dreno aberto. Nível lido: `Baixo` (≤ 25% Vdd), `Alto` (≥ 75%), `Indefinido`, `Flutuante`.
- **LED:** Vf por cor (2,0 a 3,0 V) + 5 Ω. Brilho 0..1 (1 = 10 mA); aceso a partir de 0,2 mA.
- **Botão:** rebote configurável (`Rebote { duracao_us, repeticoes }`), determinístico.
  `botao_pressionar/soltar(id, t)`, `avancar_ate(t)`, `proximo_evento_us()`.
- **Pot / LDR / NTC:** `definir_posicao`, `definir_lux`, `definir_temperatura`; curvas em
  `eletrica::sensores`. `adc(no, bits, vref)` converte a tensão em contagens.
- **Transistor:** NPN com corte/ativo/saturado (β 100); MOSFET-N com Vth e Rds(on).
- **Avisos:** curto de fontes, pino > 40 mA, LED > 30 mA, fonte > 1 A, entrada fora de
  0..Vdd, entrada flutuante, não convergiu (`Aviso::nivel()` e `mensagem()` em pt-BR).
- **API por evento:** `resolver()` só recalcula se algo mudou; `resolver_com(|pino, nivel|)`
  avisa os pinos cujo nível lido mudou, sem alocar.

Docs: `docs/03` (D6, bloco "Estado"), `eletrica/README.md`.

## Como testar

```
cargo test -p eletrica                                   # 7 unitários + 27 de circuitos
cargo run --release -p eletrica --example desempenho     # benchmark
```

Os testes de `eletrica/testes/circuitos.rs` cobrem: divisor de tensão; LED + 220 Ω em 3,3 V
(5,8 mA, aceso) e pelo pino (5,2 mA); LED sem resistor (sobrecorrente do LED e do pino);
botão com pull-up lido 1/0, com pull-down, e rebote (5 trocas em ≤ 2 ms, assenta no alvo);
NPN saturado e na região ativa; MOSFET-N; potenciômetro no ADC (tensão e contagem proporcionais);
LDR e NTC; curto 3V3–GND (e 3V3–5V); saídas em conflito; 5 V em pino de 3,3 V; dreno aberto;
cache (não recalcula sem mudança); callback de nível; remoção de elemento; limites configuráveis.

## Benchmark (10 000 recálculos)

Release (LTO thin), Windows, 3 execuções. Circuito de bancada: ~30 nós, 8 LEDs com 220 Ω,
4 botões com pull-up, pot, LDR, NPN com LED de 5 V.

| Cenário | Tempo | Por chamada |
|---|---|---|
| 10 000 recálculos reais (pino/pot mudam a cada volta) | 47–66 ms | 4,7–6,7 µs |
| 10 000 chamadas sem mudança (cache) | ~20 µs | ~0,002 µs |
| 2 000 apertos/soltos com rebote (10 000 cálculos) | 32–37 ms | 3,2–3,7 µs |

Cabe folgado no orçamento: um evento de pino custa alguns µs.

## O que falta / limites

- **Não está ligado** ao `laboratorio` (`laboratorio/src/circuito.rs` ainda só tem os avisos
  por regra). Integração: traduzir `placa:*`/`pb:*` em `No`, peças em elementos e chamar
  `resolver_com` a cada `EventoPino`. Fica para o integrador/fase seguinte (fora da fronteira
  desta micro fase).
- `Nivel` é próprio do crate; o integrador converte para o `Nivel` do `nucleo` (f1-nucleo).
- Matriz densa O(n³): ok para dezenas de nós; para centenas, separar por componente conexo
  ou usar matriz esparsa (não medido).
- Sem PNP/MOSFET-P, capacitor, indutor, transitório, diodo do corpo do MOSFET nem diodo
  genérico/Zener. ADC ideal (sem a não linearidade do ESP32).
- Parâmetros dos modelos (25 Ω, 45 kΩ, Vf, β…) são valores típicos de datasheet, não
  calibrados contra hardware real.
- Não rodado: `security-audit` (é da entrega final, não desta micro fase); graphify (o
  orquestrador cuida).

## Verificação feita

`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` e
`cargo test --workspace` limpos (inclui os 34 testes novos).
