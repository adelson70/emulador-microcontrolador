# pecas — comportamento das peças

Crate sem dependências (só `laboratorio` nos testes). Cada peça reage a **eventos de pino datados
em ns** e devolve o que passa a dirigir. Não conhece o núcleo (`Microcontrolador`): o integrador
liga as peças ao circuito depois.

## Contrato (trait `Peca`)

- `ao_mudar_pino(t, pino, nivel, saidas)`: um pino da peça mudou de nível em `t`. O nível é o do
  **nó resolvido** (inclui pull-up e o que a própria peça dirige).
- `avancar(ate, saidas)` e `proximo_evento()`: temporizadores internos (resposta do DHT22, eco do
  HC-SR04, ricochete do botão, atraso do relé, reset do NeoPixel). Quem integra deve chamar
  `avancar(t)` antes de entregar um evento em `t` se `proximo_evento() <= t`.
- `definir_propriedade(t, nome, valor, saidas)`: o usuário muda temperatura, distância, botão…
  Valores fora da faixa (`InfoPropriedade`) são recusados.
- Saída: `EventoPeca::Pino { t, pino, saida }` (`Solto`/`Baixo`/`Alto`, dreno aberto) e
  `EventoPeca::Chave { t, a, b, fechada }` (contato interno: botão, relé).
- `analogico()`: resistência (LDR, NTC) ou razão (potenciômetro) para o solver do circuito.
- `estado_visual()`: o que a interface desenha (ângulo, frequência, cores, texto, bits da tela).
- Alimentação (VCC/GND) não é modelada aqui; o circuito avisa pino solto ou sem energia.

## Barramentos

- `i2c`: `PortaI2c` (escravo, bit a bit pelas bordas de SCL/SDA, ACK/NACK, leitura, START
  repetido) e `DecodificadorI2c` (analisador passivo; `agrupar` junta em transações).
- `spi`: `PortaSpi` (escravo, modos 0 e 3) e `DecodificadorSpi` (modos 0 a 3).

## Peças

Veja `docs/progresso/f4-pecas.md` (pinos e propriedades) ou rode
`cargo run -p pecas --example catalogo`.

## Testar sem o núcleo

`Banco` é um mini-circuito digital: redes com pull-up opcional, um "MCU" que dirige as redes e
peças ligadas por nome de pino. Os testes (`testes/`) escrevem o lado do MCU com os tempos do
datasheet (DHT22 por bit-banging, I2C a 100 kHz, SPI, WS2812 a 800 kHz…).

```
cargo test -p pecas
```

## Limites conhecidos

Sem analógico dentro das peças digitais (tensão do sinal, corrente), sem ruído nem jitter, sem
rolagem por hardware do SSD1306, sem leitura do HD44780 (busy flag), cartão SD só em modo SPI.
