# 02 — Escopo

Escopo por versão. O detalhamento de entregas e critérios de pronto está no
[roteiro](08-roteiro.md).

## v0.x — ESP32 clássico (primeiro alvo)

**Placa:** ESP32 DevKit V1 (30 pinos, ESP32-WROOM-32) — a placa mais comum no Brasil. A placa
`esp32dev` genérica (38 pinos) vem junto, porque muda só o desenho e a pinagem.

**Chip (via base esp32sim, ver [03](03-decisoes-tecnicas.md)):**

- Boot completo: ROM de máscara → bootloader → app (ESP-IDF, Arduino, MicroPython, Rust `esp-hal`).
- CPU dual-core Xtensa LX6, flash SPI, DRAM/IRAM/RTC RAM, eFuse.
- GPIO/IO_MUX, UART0/1/2, I2C0/1, SPI2/3, LEDC (PWM), MCPWM, PCNT, RMT (transmissão), timers.
- Wi-Fi estação com ponto de acesso virtual, DHCP, DNS, NTP e NAT para a internet.

**Aplicativo:**

- Tela inicial com escolha de microcontrolador/placa.
- Protoboard (830 pontos e meia protoboard), placa, fios.
- Componentes da primeira leva: LED (cores), resistor, botão, potenciômetro, buzzer, LED RGB,
  NeoPixel (WS2812), servo, DHT22, sensor ultrassônico HC-SR04, display OLED SSD1306 (I2C),
  LCD 16x2 com módulo I2C, relé.
- Editor de código com exemplos; *Compilar e rodar* para Arduino (`arduino-cli`).
- Carregar firmware pronto (`.bin` mesclado, ou bootloader + tabela de partições + app, ou `.elf`).
- Monitor serial (leitura e envio), plotter serial.
- Rede: status do Wi-Fi, redirecionamento de porta (ex.: `localhost:8080` → ESP32:80), captura pcap.
- Salvar/abrir projeto (`projeto.json` + código).
- Linha de comando sem tela para CI (`emulador-mcu run --sem-tela ...`).

## v1.x — família ESP32 completa

ESP32-S3, ESP32-C3, ESP32-C6 (e P4/S31 conforme a base suportar), com suas placas DevKit,
Bluetooth LE virtual e importação de `diagram.json` do Wokwi.

## v2.x — outros microcontroladores

| Família | Placas | Fonte de referência |
|---|---|---|
| AVR (ATmega328P, ATmega2560) | Arduino Uno, Nano, Mega | port para Rust do avr8js (MIT) |
| RP2040 | Raspberry Pi Pico / Pico W | port para Rust do rp2040js (MIT) |
| STM32 (Cortex-M) | Blue Pill, Nucleo | a decidir ([06](06-lacunas-e-pendencias.md)) |

## Fora do escopo (por enquanto)

- Simulação analógica completa (SPICE), RF e consumo de energia.
- Bluetooth Classic (só BLE está no plano).
- Câmera com JPEG/PSRAM no ESP32-CAM (a base só captura RGB/YUV cru).
- Placas com sistema operacional (Raspberry Pi 3/4 com Linux).
- Colaboração em tempo real / conta na nuvem.
