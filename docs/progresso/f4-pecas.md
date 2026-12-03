# f4-pecas — comportamento das peças (protocolos)

Ramo `fase/f4-pecas`. Crate novo `pecas/`, membro do workspace. Sem dependência do núcleo.

## O que foi feito

- Trait `Peca` (eventos de pino em ns, saídas `Pino`/`Chave`, temporizadores internos,
  propriedades ajustáveis, estado visual) e `InfoTipo` com pinos e propriedades por peça.
- Barramentos: escravo I2C e SPI (`PortaI2c`, `PortaSpi`) e decodificadores passivos
  (`DecodificadorI2c` + `agrupar`, `DecodificadorSpi` modos 0 a 3).
- Peças: botão (com ricochete), potenciômetro, LDR, NTC, buzzer (passivo e ativo), relé (atraso
  mecânico, NC/COM/NO), DHT22 (1 fio, 40 bits com os tempos do datasheet), HC-SR04 (ECHO pela
  distância, 58 µs/cm), servo SG90 (ângulo pela largura do pulso), SSD1306 128x64 por I2C
  (comandos, três modos de endereçamento, framebuffer; exporta bits, ASCII e PNG sem
  dependência), LCD 16x2 e 20x4 por PCF8574 + HD44780 em 4 bits, NeoPixel WS2812 (um pixel ou
  tira), MPU6050 (registradores básicos, escalas), cartão microSD em SPI (CMD0/8/55/41/58/9/16/17/
  18/12/24 sobre uma imagem na memória).
- `Banco`: mini-circuito digital para testar peças sem o núcleo.
- Correções feitas no meio do caminho (achadas pelos testes): sentido do deslocamento de tela do
  LCD (S/C e autoscroll estavam invertidos) e sensibilidade do giroscópio do MPU6050 (tabela do
  datasheet: 131 / 65,5 / 32,8 / 16,4 LSB por °/s).

## Como testar

```
cargo test -p pecas                  # 72 testes de ouro (testes/)
cargo run -p pecas --example catalogo   # reimprime a lista abaixo
```

Cada peça tem teste simulando o MCU com os tempos do datasheet:

- DHT22: leitura por bit-banging (início de 1 ms, resposta 80/80 µs, bit de 50 µs + 26/70 µs):
  25,0 °C e 60,0 %, soma de verificação, negativo, duas leituras seguidas.
- SSD1306: "Ola" por I2C com a sequência de inicialização da Adafruit; confere pixel a pixel,
  arte ASCII, bits e cabeçalho do PNG; modos de endereçamento, inversão, contraste, 0x3D.
- Servo: 1,5 ms = 90,00°; 1,0 ms = 0°; 2,0 ms = 180°; faixa 544–2400 µs da biblioteca Servo.
- HC-SR04: TRIG de 10 µs, eco = 58 µs por cm, 38 ms sem obstáculo.
- LCD: inicialização do `LiquidCrystal_I2C`, "Ola" / "Oi, mundo!", cursor, limpar, deslocamento,
  autoscroll, CGRAM, 20x4, endereço 0x3F.
- NeoPixel: bits por largura de pulso (0,4 / 0,8 µs), ordem G-R-B, tira, reset de 50 µs.
- MPU6050: WHO_AM_I, acordar, rajada de 14 bytes, escalas, saturação, AD0 → 0x69, reset.
- SD: inicialização SPI, leitura de 1 e de vários blocos, escrita, erro de parâmetro, CRC16.
- Botão, relé, buzzer, LDR, NTC, potenciômetro, decodificadores I2C/SPI e o catálogo (pinos
  conferidos com `laboratorio::catalogo`).

## Para o integrador

- Diferenças em relação ao catálogo do laboratório (`laboratorio/src/catalogo.rs`):
  - `rele`: aqui tem 6 pinos (`VCC, GND, IN, NC, COM, NO`); lá só 3. Os 3 primeiros combinam.
  - `ssd1306`: lá `endereco` é texto (`"0x3C"`); aqui é número (60). `buzzer`: lá `tipo`
    (`"passivo"`); aqui `ativo` (0/1). Converter na ligação.
  - Peças daqui que ainda não existem no catálogo: `ntc`, `lcd1602-i2c`, `lcd2004-i2c`,
    `neopixel`, `mpu6050`, `sdcard`. `led`, `resistor` e `led-rgb` ficam sem modelo (passivas).
- O trait difere do esboço de `docs/09` (sem `DefPino`/`CtxPeca`/`Barramento`): usa índices de
  pino, `Vec<EventoPeca>` de saída e `como_any`. Consolidar o `docs/09` com o que existe.
- Pinos de energia (VCC/GND) são ignorados: o circuito decide se a peça está energizada.

## O que falta / não foi verificado

- Nada foi ligado ao núcleo (esp32sim) nem à interface: só testes isolados no `Banco`.
- Tempos são os do datasheet; não foram conferidos com firmware real nem com hardware.
- O autoscroll e o deslocamento do LCD seguem o datasheet do HD44780 lido de memória; sem
  hardware para comparar.
- Sem teste de desempenho (`cargo bench`) das peças.
- Fora do escopo desta fase e não feito: UART/1-Wire genérico (só o DHT22 próprio), SD em modo
  SDIO, rolagem por hardware do SSD1306, leitura (busy flag) do HD44780, peças declarativas.

## Peças, pinos e propriedades

### Botão (push button) (`botao`)

Pinos: `1`, `2`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `pressionado` | 0 | 0 a 1 |  | 1 = apertado (contato fechado). |
| `bounce_ms` | 5 | 0 a 50 | ms | Duração da oscilação do contato ao apertar/soltar (0 = sem oscilação). |

### Potenciômetro (`potenciometro`)

Pinos: `GND`, `SIG`, `VCC`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `ohms` | 10000 | 1 a 10000000 | Ω | Resistência total. |
| `posicao` | 0.5 | 0 a 1 |  | Posição do cursor: 0 = GND, 1 = VCC. |

### LDR (fotoresistor) (`ldr`)

Pinos: `1`, `2`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `lux` | 300 | 0.1 a 100000 | lux | Iluminação. |
| `rl10` | 50000 | 100 a 10000000 | Ω | Resistência a 10 lux. |
| `gama` | 0.7 | 0.1 a 2 |  | Inclinação da curva log-log. |

### Termistor NTC (`ntc`)

Pinos: `1`, `2`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `temperatura` | 25 | -55 a 150 | °C | Temperatura do termistor. |
| `r25` | 10000 | 100 a 10000000 | Ω | Resistência a 25 °C. |
| `beta` | 3950 | 1000 a 6000 | K | Constante beta. |

### Buzzer (`buzzer`)

Pinos: `+`, `-`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `ativo` | 0 | 0 a 1 |  | 0 = passivo (toca o que o firmware gera), 1 = ativo (apita com o pino alto). |
| `frequencia_ativo` | 2300 | 100 a 10000 | Hz | Tom do buzzer ativo. |

### Módulo relé (`rele`)

Pinos: `VCC`, `GND`, `IN`, `NC`, `COM`, `NO`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `ativo_em_baixo` | 0 | 0 a 1 |  | 1 = aciona com IN em nível baixo. |
| `atraso_ms` | 5 | 0 a 100 | ms | Tempo mecânico até o contato trocar. |

### Sensor DHT22 (`dht22`)

Pinos: `VCC`, `SDA`, `NC`, `GND`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `temperatura` | 24 | -40 a 80 | °C | Temperatura medida (resolução 0,1). |
| `umidade` | 55 | 0 a 100 | % | Umidade relativa (resolução 0,1). |

### Sensor ultrassônico HC-SR04 (`hc-sr04`)

Pinos: `VCC`, `TRIG`, `ECHO`, `GND`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `distancia_cm` | 100 | 0 a 1000 | cm | Distância do obstáculo. Abaixo de 2 cm vale 2; acima de 400 cm não há eco (38 ms). |

### Servo SG90 (`servo`)

Pinos: `GND`, `V+`, `PWM`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `min_us` | 1000 | 400 a 1500 | µs | Largura do pulso que dá 0°. |
| `max_us` | 2000 | 1500 a 2600 | µs | Largura do pulso que dá 180°. |

### Display OLED SSD1306 128x64 (I2C) (`ssd1306`)

Pinos: `GND`, `VCC`, `SCL`, `SDA`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `endereco` | 60 | 0 a 127 |  | Endereço I2C de 7 bits (0x3C = 60, 0x3D = 61). |

### LCD 16x2 com módulo I2C (PCF8574) (`lcd1602-i2c`)

Pinos: `GND`, `VCC`, `SDA`, `SCL`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `endereco` | 39 | 0 a 127 |  | Endereço I2C de 7 bits (0x27 = 39; módulos PCF8574A usam 0x3F = 63). |

### LCD 20x4 com módulo I2C (PCF8574) (`lcd2004-i2c`)

Pinos: `GND`, `VCC`, `SDA`, `SCL`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `endereco` | 39 | 0 a 127 |  | Endereço I2C de 7 bits (0x27 = 39). |

### NeoPixel WS2812 (um pixel ou tira) (`neopixel`)

Pinos: `VDD`, `DOUT`, `VSS`, `DIN`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `pixels` | 1 | 1 a 1024 |  | Quantos pixels em série (a tira é uma peça só). |

### Acelerômetro/giroscópio MPU6050 (I2C) (`mpu6050`)

Pinos: `VCC`, `GND`, `SCL`, `SDA`, `XDA`, `XCL`, `AD0`, `INT`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `ax` | 0 | -16 a 16 | g | Aceleração em X. |
| `ay` | 0 | -16 a 16 | g | Aceleração em Y. |
| `az` | 1 | -16 a 16 | g | Aceleração em Z (1 g = parado, de frente para cima). |
| `gx` | 0 | -2000 a 2000 | °/s | Velocidade angular em X. |
| `gy` | 0 | -2000 a 2000 | °/s | Velocidade angular em Y. |
| `gz` | 0 | -2000 a 2000 | °/s | Velocidade angular em Z. |
| `temperatura` | 25 | -40 a 85 | °C | Temperatura do chip. |

### Cartão microSD (SPI) (`sdcard`)

Pinos: `CS`, `SCK`, `DI`, `DO`, `VCC`, `GND`

| Propriedade | Padrão | Faixa | Unidade | O que faz |
|---|---|---|---|---|
| `blocos` | 2048 | 64 a 4194304 | blocos de 512 B | Tamanho do cartão em branco (2048 = 1 MiB). Para uma imagem real use `SdCard::com_imagem`. |

