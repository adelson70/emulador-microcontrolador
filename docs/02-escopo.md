# 02 — Escopo

Escopo por versão. O detalhamento de entregas e critérios de pronto está no
[roteiro](08-roteiro.md).

## Plataformas (todas as versões)

**Windows e Linux de primeira classe** (x86_64), com arm64 em segundo nível e macOS sem
garantia. Pacotes, diferenças e CI em [11](11-plataformas-windows-linux.md).

## Prioridade guiada pelas dores

O que entra em cada fase foi ordenado pelas dores levantadas em
[10](10-dores-e-oportunidades.md): offline e grátis (A1, A2), instalação simples no Windows (A3,
A4), vários MCUs (B1), analógico básico (C1), persistência de flash (D1) e versão do core
Arduino (E1) vêm antes de recursos "bonitos".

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
- Salvar/abrir projeto (`projeto.json` + código); flash persistente em arquivo do projeto;
  pasta `data/` vira imagem LittleFS/SPIFFS.
- Bounce no botão, tempo emulado único (RTC/NTP), uma aba por UART.
- Assistente de montagem (avisos elétricos) e exportação de lista de materiais.
- Linha de comando sem tela para CI (`emulador-mcu run --sem-tela ...`).
- Instaladores Windows (`.exe`, `.msi`, `.zip` portátil) e Linux (AppImage, `.deb`, `.rpm`).

## v1.x — família ESP32 completa

ESP32-S3, ESP32-C3, ESP32-C6 (e P4/S31 conforme a base suportar), com suas placas DevKit,
Bluetooth LE virtual e importação de `diagram.json` do Wokwi.

## v2.x — outros microcontroladores

| Família | Placas | Fonte de referência |
|---|---|---|
| ESP8266 (Xtensa LX106) | NodeMCU, Wemos D1 mini, ESP-01 | a partir do núcleo Xtensa do esp32sim (dor B3 de [10](10-dores-e-oportunidades.md)) |
| AVR (ATmega328P, ATmega2560) | Arduino Uno, Nano, Mega | port para Rust do avr8js (MIT) |
| RP2040 | Raspberry Pi Pico / Pico W | port para Rust do rp2040js (MIT) |
| STM32 (Cortex-M) | Blue Pill, Nucleo | a decidir ([06](06-lacunas-e-pendencias.md)) |

## Fora do escopo (por enquanto)

- Simulação analógica completa (SPICE), RF e consumo de energia.
- Bluetooth Classic (só BLE está no plano).
- Câmera com JPEG/PSRAM no ESP32-CAM (a base só captura RGB/YUV cru).
- Placas com sistema operacional (Raspberry Pi 3/4 com Linux).
- Colaboração em tempo real / conta na nuvem.
