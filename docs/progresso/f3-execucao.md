# Progresso: f3-execucao (firmware rodando no laboratório + MCP de execução)

Ramo `fase/f3-execucao`, 03/12/2026.

## O que foi feito

- **Crate `execucao/`** (novo, membro do workspace):
  - `mcu.rs`: trait `McuLigado` (modo de cada pino, `vdd`, eventos de modo) sobre o
    `nucleo::Microcontrolador`. Adaptadores `avr.rs` (ATmega328P a 16 MHz; pino = número do Uno,
    D0–D13 = 0–13, A0–A5 = 14–19), `rp2040.rs` (Pico) e `esp32.rs` (ESP32 com ROM verificada).
  - `bancada.rs`: o chip ligado à netlist de `laboratorio::circuito::nos`. LED, resistor, botão
    (com rebote), potenciômetro, LDR e NTC são elementos do solver `eletrica`; DHT22, SSD1306, LCD
    I2C, HC-SR04, relé etc. são modelos de `pecas`, com fila de eventos por tempo, pull-up de 10 kΩ
    nas linhas I2C/DHT, peça só responde com VCC–GND ≥ 2,4 V e fatia fina de 2 µs perto de peça
    reativa. Sondas para `pino_definir`; `peca_ajustar` ao vivo; captura de tela do SSD1306/LCD.
  - `sessao.rs`: uma thread por dispositivo (o chip nasce dentro dela), canal de comandos,
    estado publicado, serial com posições absolutas e cursor por consumidor, ritmo por
    `velocidade`, `por_segundos` para testes determinísticos.
  - `firmware.rs`: lê arquivo, pasta de build ou base64 e escolhe o artefato por família.
- **`laboratorio`**: placas **Arduino Uno** e **Raspberry Pi Pico** (`TipoPlaca`, `PLACAS`, chave
  `placas` no catálogo, apelidos de pino), peças novas `ntc`, `lcd1602-i2c`, `lcd2004-i2c`,
  `neopixel`, `mpu6050`, `sdcard`, relé com 6 pinos; `verificar_bancada` vale para as três placas;
  13 comandos novos (`firmware_carregar` … `execucao_estado`).
- **`servidor`** (`exec.rs`): sessões por dispositivo, comandos de execução fora do bloqueio do
  laboratório, `compilar` por `spawn_blocking`, mensagem WebSocket `execucao`, chave `execucao` no
  estado, netlist refeita a cada mudança do laboratório, sessão encerrada se o dispositivo some.
- **`mcp`**: 13 ferramentas novas (37 no total) e instruções atualizadas.
- **CLI**: `emulador-mcu rodar --chip atmega328p|rp2040` (`app/cli/src/cmd_rodar_outros.rs`).
- **Docs**: `docs/14` (ferramentas, estado, WebSocket, limites), `docs/05` (fluxo de execução).

## Como testar

```text
cargo test -p execucao          # AVR e Pico piscando, ESP32 hello, DHT22 e SSD1306 por roteiro
cargo test -p mcp --test execucao   # ponta a ponta pelo MCP
cargo test --workspace
emulador-mcu rodar pisca.hex --chip atmega328p --segundos 0.01 --trace-gpio
```

## Verificado

- ESP32: LED no GPIO2, `firmware_carregar` do hello clássico, `executar` e
  `serial_esperar("Hello world!")` pelo MCP (`mcp/testes/execucao.rs`).
- AVR: firmware montado à mão que pisca PB5; o LED da bancada alterna (tempo emulado, 40
  amostras); tirar o fio do GND apaga o LED; remover o dispositivo encerra a sessão.
- AVR com botão: o firmware lê PD2 com pull-up e copia para PB5; `peca_ajustar pressionado`
  acende e apaga o LED.
- Pico: programa Thumb (o do teste de ouro do RP2040) pisca GP25 e o LED alterna.
- DHT22: o chip de mentira puxa o fio por 2 ms; o quadro decodificado pelos pulsos (25,5 °C,
  60 %) bate com a soma de verificação. Sem VCC o sensor não responde.
- SSD1306: endereço, controle, comando e dados por I2C bit a bit nos pinos; pixels aparecem no
  ASCII e no PNG.
- WebSocket: a mensagem `execucao` chega (teste do `servidor`).

## O que falta / não foi verificado

- **ESP32: direção do pino é inferida** por eventos (limite no `docs/14`). DHT22 e I2C por
  software no ESP32 ficam presos como saída; o conserto é `Esp32::gpio_estado` em `mcu-esp32`
  (fora do escopo desta fase). Por isso o DHT22 foi testado com chip de mentira, não com firmware.
- **I2C/SPI do hardware** do ESP32 e **TWI/SPI do AVR** não existem nos chips emulados: SSD1306
  com firmware real só por bit-bang, e só testado com roteiro.
- **`compilar` não rodou de verdade** (exige baixar arduino-cli e núcleos): só o caminho de
  seleção do artefato por família foi escrito; nenhum teste baixa nada.
- **ESP32 S3** não foi ligado ao laboratório (só `esp32-devkit-v1`).
- **Interface**: nada em `app/ui`; as mensagens `execucao` existem mas nenhuma tela as desenha.
- **Pico**: `pino_definir` com `milivolts` devolve erro (o chip não aceita tensão analógica).
- Teste do ESP32 pula (e avisa) sem a ROM; com `EMULADOR_EXIGIR_ROM` falha.
- Build em modo debug apenas; desempenho da bancada não foi medido em release.
- A auditoria `security-audit` não foi rodada (não é entrega final); `firmware_carregar` lê
  arquivos locais por caminho (mesmo modelo de `laboratorio_abrir`), limite de 64 MB.
