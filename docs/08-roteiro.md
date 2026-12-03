# 08 — Roteiro

Fases em ordem. Cada uma tem entregas e um **critério de pronto** verificável. Ao concluir uma
fase, marcar com data e commit.

## Fase 0 — Documentação e arquitetura ✅ *03/12/2026*

Docs 00–09, licença, AGENTS.md, repositório público em `adelson70/emulador-microcontrolador`.

## Fase 1 — ESP32 sem tela (prova de vida)

- Workspace Cargo com `nucleo`, `mcus/esp32` (adaptador do esp32sim) e `app/cli`.
- `emulador-mcu run --mcu esp32 --placa devkit-v1 --firmware x.bin` com serial no terminal.
- Download das ROMs com SHA-256 (D10).
- Medir L1, L2, L3 ([06](06-lacunas-e-pendencias.md)) e registrar.
- Testes de ouro: hello_world, Blink (trace de GPIO2), WiFiClient (HTTP 200).

**Pronto quando:** os três testes de ouro passam no CI em Windows e Linux, e a tabela de
periféricos do DevKit V1 está em `docs/mcus/esp32.md`.

## Fase 2 — Bancada (interface)

- App Tauri 2: tela inicial, bancada, protoboard, placa DevKit V1, fios.
- Netlist + solver digital/resistivo (D6) + avisos.
- Peças: LED, resistor, botão, potenciômetro, buzzer, LED RGB.
- Editor Monaco, monitor serial, plotter.
- Compilar Arduino com `arduino-cli` baixado sob demanda (D9).
- Salvar/abrir `projeto.json`.

**Pronto quando:** o roteiro "5 minutos" da [visão](01-visao-e-objetivos.md) funciona num PC
Windows limpo.

## Fase 3 — Rede

- Painel de rede, redirecionamento de porta, pcap.
- Exemplos: WebServer (abre no navegador), MQTT, HTTPS, NTP.
- Dois ESP32 no mesmo projeto (MQTT entre eles; ESP-NOW).

**Pronto quando:** os exemplos rodam e o servidor web do ESP32 abre em `localhost`.

## Fase 4 — Peças e BLE

- DHT22, HC-SR04, SSD1306, LCD 16x2 I2C, NeoPixel, servo, relé, LDR, NTC, MPU6050, cartão SD.
- Peças externas em `.wasm` (D7).
- BLE (L5).
- Importar `diagram.json` do Wokwi.

## Fase 5 — Família ESP32

ESP32-S3, C3, C6 com suas DevKits (a base já emula; é adaptador + desenho da placa).

**Marco v1.0:** fases 1–5 completas, auditoria de segurança feita, instalador assinado (L9).

## Fase 6 — AVR (Arduino Uno/Nano/Mega)

Port do avr8js para Rust em `mcus/avr`; compilar com `arduino-cli` + `arduino:avr`.

## Fase 7 — RP2040 (Pico / Pico W)

Port do rp2040js em `mcus/rp2040`.

## Fase 8 — Navegador

Núcleo em WebAssembly + mesma interface servida como site estático.

## Depois

STM32 (L7), depuração por GDB, gravação de vídeo da bancada, modo aula.
