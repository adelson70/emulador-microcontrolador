# f4-pecas-mais — mais peças e peças declarativas

Ramo `fase/f4-pecas-mais`. O agente parou quando o disco C: encheu (03/12/2026); o trabalho estava
pronto e sem commit. Commitado, integrado e validado na integração 2 (ver `docs/08`).

## O que foi feito (crate `pecas`)

- Motores: L298N e motor DC (`motores.rs`); motor de passo 28BYJ-48 com ULN2003 e driver A4988
  (`passo.rs`).
- Entradas: touch do ESP32, encoder KY-040 e teclado 4x4 (`entradas.rs`).
- Display de 7 segmentos, 1 e 4 dígitos (`segmentos.rs`).
- Sensores: BME280 por I2C (`bme280.rs`) e DS18B20 por 1-Wire (`ds18b20.rs`).
- Protocolos genéricos: UART 8N1 (`uart.rs`) e 1-Wire escravo com ROM (`umfio.rs`); GPS NMEA e
  terminal UART em cima deles (`gps.rs`).
- **Peças declarativas** (D7, `declarativa.rs` + leitor JSON próprio em `json.rs`): `<nome>.json`
  + `<nome>.svg` numa pasta do usuário, com comportamento `led`, `chave` ou
  `display-segmentos`. O SVG é recusado se tiver script, `on…=`, `foreignObject`, DOCTYPE/ENTITY
  ou referência externa (D18). Exemplos em `exemplos/pecas/`.
- Testes: 46 novos (bme280 6, declarativa 10, ds18b20 5, entradas 4, motores 5, passo 8,
  segmentos 3, uart/gps 5).

## Verificação (integração 2)

`cargo fmt --check`, `clippy --workspace --all-targets -D warnings` e `cargo test --workspace`
limpos no Windows (618 testes na hora do merge).

## O que falta

- Peças novas ainda não desenhadas na interface nem no catálogo da bancada (`execucao`).
- Editor visual de pinos das peças declarativas.
- Tempos só do datasheet, sem conferência com hardware.
