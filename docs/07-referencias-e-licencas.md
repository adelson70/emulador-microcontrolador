# 07 — Referências e licenças

Levantamento de 03/12/2026 dos projetos que o pedido manda "reunir" ([00](00-fonte-da-verdade.md),
R10). A coluna **Uso** diz o que podemos fazer com cada um sob a nossa licença (MIT OR Apache-2.0).

| Projeto | Licença | Linguagem | O que oferece | Uso |
|---|---|---|---|---|
| [esp32sim](https://github.com/mikroverk/esp32sim) (mikroverk) | MIT | Rust | ESP32/S3/C3/C6/P4/S31; ROM+bootloader+app reais; Wi-Fi com NAT; BLE; placas com display/touch/LED/áudio/câmera; JIT (AArch64/wasm); build wasm | **Dependência** do núcleo ESP32 (D2), só a parte nativa — o build WebAssembly e o JIT wasm não são usados (D18). Aviso de copyright no `THIRD_PARTY_LICENSES`. |
| [esp-emulator](https://github.com/espressif/esp-emulator) (Espressif) | Apache-2.0 (repo de guias/ferramentas); núcleo em binários | C | 8 chips, Wi-Fi/BLE/Thread/Ethernet, peças `.wasm`, flash por socket, Matter, browser | **Referência de comportamento e recursos.** Exemplos de peças e ferramentas Apache-2.0 podem ser reaproveitados com atribuição. Peças `.wasm` não são adotadas (D18). |
| [Wokwi](https://wokwi.com) (simulador) | Fechado | — | Referência de mercado: protoboard, centenas de peças, Wi-Fi, VS Code, CI | **Só ideias de UX.** Nada de código, arte ou nome. Importar `diagram.json` = compatibilidade de formato de dados. |
| [wokwi-elements](https://github.com/wokwi/wokwi-elements) | MIT | TypeScript (Lit) | Web components SVG de placas e peças | **Referência de desenho**; a interface atual desenha as peças com SVG próprio. Se usados, vão embutidos no executável (nada de CDN, D18). |
| [avr8js](https://github.com/wokwi/avr8js) | MIT | TypeScript | CPU AVR + periféricos do ATmega328P | **Port para Rust** em `mcus/avr` (v2.x), com atribuição. |
| [rp2040js](https://github.com/wokwi/rp2040js) | MIT | TypeScript | RP2040 (Pico) | **Port para Rust** em `mcus/rp2040` (v2.x), com atribuição. |
| [Velxio](https://github.com/davidmonterocrespo24/velxio) | AGPLv3 + comercial | TypeScript + Python | Simulador web self-hosted, 40 placas em 5 famílias, 150+ peças, protoboard, Wi-Fi com NAT; ESP32 roda no servidor via QEMU (Docker); STM32 e Raspberry Pi só no plano pago | **Só ideias.** Código AGPL não entra. |
| [QEMU da Espressif](https://github.com/espressif/qemu) | GPLv2 | C | ESP32/S3/C3 sem Wi-Fi (Ethernet emulada) | **Só como oráculo** para comparar comportamento de instruções. Código não entra. |
| [Cirkit Designer](https://www.cirkitdesigner.com/blog/2026-05-05-esp32-s3-simulator) | Fechado | Rust → wasm | ESP32/S3 no navegador com circuito | **Só ideias.** |
| [SimulIDE](https://simulide.com) | GPLv3 | C++/Qt | Simulador offline Windows/Linux/macOS; AVR/PIC/Arduino; ESP32 só experimental (GPIO/I2C) | **Só ideias** (bancada offline, componentes analógicos simples). |
| [Tinkercad Circuits](https://www.tinkercad.com/circuits) | Fechado (Autodesk) | — | Arduino Uno no navegador, didático; sem ESP32 | **Só ideias de UX didática.** |
| [Proteus VSM](https://www.labcenter.com) | Comercial | — | Simulação SPICE + MCU, só Windows; ESP32 depende de modelo de terceiros | **Só referência** de recursos analógicos. |
| [esprite](https://github.com/rvben/esprite) | MIT | C++ | CLI de simulação ESP32 voltada a agentes de IA | Ideias para a CLI (`--esperar`, saída estruturada). |
| [esp-rom-elfs](https://github.com/espressif/esp-rom-elfs) | Apache-2.0 | — | ROMs de máscara dos chips | **Baixadas no primeiro uso** (D10). |

## O que cada um traz para o nosso projeto

| Recurso | De onde vem |
|---|---|
| Núcleo ESP32 fiel, rede, BLE | esp32sim (dependência) |
| Flash via esptool por socket, Thread/Matter | esp-emulator (ideias) |
| Protoboard, peças ilustradas, UX de bancada | wokwi-elements (dependência) + Wokwi/Velxio (ideias) |
| Arduino Uno/Nano/Mega | avr8js (port) |
| Raspberry Pi Pico | rp2040js (port) |
| CLI para CI e agentes | esprite / wokwi-cli (ideias) |

## Regra para contribuidores

Antes de trazer código de fora: confira a licença, registre a origem nesta tabela e no cabeçalho
do arquivo (`// Portado de <projeto> (<licença>), commit <hash>`), e inclua o aviso no
`THIRD_PARTY_LICENSES`. GPL, AGPL e "sem licença" **não entram**.
