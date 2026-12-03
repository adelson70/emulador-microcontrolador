# eletrica

Solver elétrico do emulador (decisão D6 em `docs/03-decisoes-tecnicas.md`). Sem dependências.

- Netlist: `Circuito::no()`, `fonte`, `fio`, `resistor`, `ldr`, `ntc`, `pino`, `led`, `botao`,
  `potenciometro`, `npn`, `nmos`.
- Eventos: `definir_modo` (pino), `botao_pressionar/soltar` + `avancar_ate` (rebote),
  `definir_posicao` (pot), `definir_lux`/`definir_temperatura`/`definir_resistencia`.
- Cálculo: `resolver()` (só recalcula se algo mudou) ou `resolver_com(|pino, nivel| ..)`.
- Leitura: `tensao`, `corrente`, `nivel_pino`, `adc`, `led_aceso`, `brilho_led`,
  `estado_transistor`, `mosfet_ligado`, `avisos`.

Testes: `cargo test -p eletrica`. Benchmark: `cargo run --release -p eletrica --example desempenho`.
