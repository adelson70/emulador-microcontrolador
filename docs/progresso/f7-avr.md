# Progresso — f7-avr (AVR, ATmega328P / Arduino Uno)

Ramo `fase/f7-avr`, 03/12/2026. Crate `mcus/avr` (`mcu-avr`). Detalhes de uso, instruções e
limites em [`mcus/avr/README.md`](../../mcus/avr/README.md).

## O que foi feito

- Port do núcleo do avr8js (MIT) para Rust, sem dependências: CPU com todas as instruções do
  ATmega328P, GPIO com eventos datados por ciclo, Timer0/1/2 (normal, CTC, PWM rápido, PWM de
  fase correta, clock externo), USART0, ADC, EEPROM, interrupções com os 26 vetores e Intel HEX.
- Os timers e o sono saltam entre eventos em vez de contar tick a tick.
- Atribuição: cabeçalho de cada arquivo, `THIRD_PARTY_LICENSES` e `docs/07`.
- API própria (`Atmega328p`), porque o crate `nucleo` ainda não está na `main`. O integrador
  escreve o adaptador para o trait `Microcontrolador`.
- 84 testes em `mcus/avr/testes/` com programas montados à mão (montador mínimo em
  `testes/comum/mod.rs`): piscar PB5 com tempos exatos a 16 MHz, USART imprimindo "Ola",
  Timer1 CTC gerando interrupção, entre outros.
- Exemplo de desempenho: `cargo run --release -p mcu-avr --example desempenho`.

## Bugs achados pelos testes no código que já estava no ramo

1. `CLI`, `CLC`, `CLT` e os outros `BCLR` agiam como `BSET` (a máscara `0xFF0F` ignorava o
   bit 7 do opcode). Corrigido para `0xFF8F`. Sem isso nenhum firmware conseguia desligar
   interrupções.
2. O flag TOV de um timer em modo normal nunca subia quando o contador saía de 0 até o fim
   em um só salto (OCR fora do caminho). Corrigido em `timer.rs` (`do_max` olhava o início do
   salto, não o valor de onde ele voltou a zero).

## Como testar

```
cargo test -p mcu-avr                       # 84 testes + 1 teste de documentação
cargo clippy -p mcu-avr --all-targets -- -D warnings
cargo run --release -p mcu-avr --example desempenho
```

(no Windows, com `--target-dir` compartilhado e `nice`, como em `AGENTS.md`.)

## Desempenho medido (release, 1 thread, máquina compartilhada)

Laço de ULA 164 MHz emulados; piscar PB5 201 MHz; Timer0 + ISR a cada 256 ciclos 294 MHz;
Timer1 + ISR a cada 20 ciclos 89 MHz; UART 235 MHz; ocioso com `SLEEP` 10 144 MHz.
Tempo real é 16 MHz.

## O que falta

- SPI, TWI (I2C), comparador analógico, watchdog e captura de entrada (ICP1). Os registradores
  existem como memória comum. SPI e TWI aparecem nas peças (displays, sensores): são o próximo passo.
- Gatilhos do ADC além de "rodar livre"; modos de sono diferenciados (power-down não para os
  timers).
- Adaptador para o trait `Microcontrolador` do `nucleo` (a fazer na integração) e a ligação
  com o laboratório (placa Uno/Nano: mapa de pinos já está em `pino_arduino`).
- Não verificado: comparação com o avr8js (a execução do avr8js em Node foi bloqueada neste
  ambiente) nem com hardware real. A conferência foi só contra o datasheet e contra fórmulas
  escritas de outro jeito. Não foi testado com um HEX gerado pelo `avr-gcc`/`arduino-cli`
  (não há toolchain nesta máquina). Frequências diferentes de 16 MHz não foram conferidas.
- Atualizar o grafo do graphify da `main` depois da integração (não foi regerado aqui).
