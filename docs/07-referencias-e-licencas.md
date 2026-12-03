# 07 — Referências e licenças

Levantamento de 03/12/2026 dos projetos que o pedido manda "reunir" ([00](00-fonte-da-verdade.md),
R10). A coluna **Uso** diz o que podemos fazer com cada um sob a nossa licença (MIT OR Apache-2.0).

| Projeto | Licença | Linguagem | O que oferece | Uso |
|---|---|---|---|---|
| [esp32sim](https://github.com/mikroverk/esp32sim) (mikroverk) | MIT | Rust | ESP32/S3/C3/C6/P4/S31; ROM+bootloader+app reais; Wi-Fi com NAT; BLE; placas com display/touch/LED/áudio/câmera; JIT (AArch64/wasm); build wasm | **Dependência** do núcleo ESP32 (D2), fixada no commit `8d018ca9831631fbd5aa3f0065084d013f851769` (03/12/2026, v0.4.0) em `mcus/esp32/Cargo.toml`. Só os crates `emu-core`, `esp-periph`, `esp-soc`, `xtensa-lx7`, `esp32`, `esp32s3` e, desde a fase 5 (03/12/2026), `riscv-rv32`, `esp32c3`, `esp32c6`; sem `cli`, `wasm`, `wasm-jit` (D18). Desde a fase 6 (03/12/2026) o `mcus/esp8266` usa `emu-core` e o perfil `Lx106` do `xtensa-lx7` no mesmo commit (a máquina do ESP8266 é nossa). O teste de ouro usa o firmware hello_world do ESP32 clássico e a saída esperada que vêm no repositório dele (ver abaixo). Aviso MIT no `THIRD_PARTY_LICENSES`. |
| [esp-emulator](https://github.com/espressif/esp-emulator) (Espressif) | Apache-2.0 (repo de guias/ferramentas); núcleo em binários | C | 8 chips, Wi-Fi/BLE/Thread/Ethernet, peças `.wasm`, flash por socket, Matter, browser | **Referência de comportamento e recursos.** Exemplos de peças e ferramentas Apache-2.0 podem ser reaproveitados com atribuição. Peças `.wasm` não são adotadas (D18). |
| [Wokwi](https://wokwi.com) (simulador) | Fechado | — | Referência de mercado: protoboard, centenas de peças, Wi-Fi, VS Code, CI | **Só ideias de UX.** Nada de código, arte ou nome. Importar `diagram.json` = compatibilidade de formato de dados. |
| [wokwi-elements](https://github.com/wokwi/wokwi-elements) | MIT | TypeScript (Lit) | Web components SVG de placas e peças | **Referência de desenho**; a interface atual desenha as peças com SVG próprio. Se usados, vão embutidos no executável (nada de CDN, D18). |
| [avr8js](https://github.com/wokwi/avr8js) | MIT | TypeScript | CPU AVR + periféricos do ATmega328P | **Port para Rust** em `mcus/avr` (03/12/2026), a partir do commit `bee6f0a94e0e27786f6bc21aee3c775849fb50fd`. CPU, timers, GPIO, USART, ADC e EEPROM; SPI, TWI e watchdog ficaram de fora por ora. Aviso MIT (Uri Shaked) no `THIRD_PARTY_LICENSES` e no cabeçalho de cada arquivo do crate. Sem dependência em tempo de execução. |
| [rp2040js](https://github.com/wokwi/rp2040js) | MIT | TypeScript | RP2040 (Pico) | **Port para Rust** em `mcus/rp2040`, com atribuição (Copyright (c) 2021 Uri Shaked). Feito em 03/12/2026 a partir do commit `a4068f7b65aafd313a9bf41c1256252f7a0df0c6`; cada arquivo portado cita o `.ts` de origem no cabeçalho. Na fase 8 (parte 2) entraram PWM, ADC, PIO, DMA, SPI, I2C e RTC portados do mesmo commit (`src/peripherals/*.ts`); segundo núcleo, FIFO entre núcleos, ELF, bootrom e o tempo do PIO são código nosso. Aviso MIT no `THIRD_PARTY_LICENSES`. Detalhes em `mcus/rp2040/README.md`. |
| [pico-bootrom](https://github.com/raspberrypi/pico-bootrom) (Raspberry Pi) | BSD-3-Clause | C/ASM | Bootrom de 16 KiB do RP2040 | **Não embutida.** Sem ela, o emulador pula o boot2. Com ela: `mcus/rp2040/src/bootrom.rs` baixa o `b2.elf` da release oficial ([pico-bootrom-rp2040](https://github.com/raspberrypi/pico-bootrom-rp2040), b2) sob demanda para a pasta de dados e confere o SHA-256 do arquivo e da imagem de 16 KiB. |
| [rp2040-hal](https://github.com/rp-rs/rp-hal) 0.12, cortex-m-rt, pio e afins | MIT OR Apache-2.0 | Rust | Firmwares de teste do RP2040 | **Só nos binários de teste** (`mcus/rp2040/dados/firmware/*.elf`), compilados de `mcus/rp2040/firmware/` (projeto separado, fora do workspace). O boot2 dentro deles vem do pico-sdk pelo rp2040-boot2 (BSD-3-Clause, aviso no `THIRD_PARTY_LICENSES`). |
| [UF2](https://github.com/microsoft/uf2) (Microsoft) | MIT | — | Formato de arquivo de firmware do Pico | **Só o formato.** O leitor (`mcus/rp2040/src/uf2.rs`) foi escrito do zero a partir da especificação; nenhum código copiado. |
| [Velxio](https://github.com/davidmonterocrespo24/velxio) | AGPLv3 + comercial | TypeScript + Python | Simulador web self-hosted, 40 placas em 5 famílias, 150+ peças, protoboard, Wi-Fi com NAT; ESP32 roda no servidor via QEMU (Docker); STM32 e Raspberry Pi só no plano pago | **Só ideias.** Código AGPL não entra. |
| [QEMU da Espressif](https://github.com/espressif/qemu) | GPLv2 | C | ESP32/S3/C3 sem Wi-Fi (Ethernet emulada) | **Só como oráculo** para comparar comportamento de instruções. Código não entra. |
| [Cirkit Designer](https://www.cirkitdesigner.com/blog/2026-05-05-esp32-s3-simulator) | Fechado | Rust → wasm | ESP32/S3 no navegador com circuito | **Só ideias.** |
| [SimulIDE](https://simulide.com) | GPLv3 | C++/Qt | Simulador offline Windows/Linux/macOS; AVR/PIC/Arduino; ESP32 só experimental (GPIO/I2C) | **Só ideias** (bancada offline, componentes analógicos simples). |
| [arduino-cli](https://github.com/arduino/arduino-cli) e [mklittlefs](https://github.com/earlephilhower/mklittlefs) | arduino-cli: GPL-3.0 (ou comercial); mklittlefs: conferir antes da release | Go / C++ | Compilar sketches e montar imagem LittleFS | **Não distribuídos nem embutidos**: baixados na primeira compilação, na pasta de dados do usuário, com versão e SHA-256 fixados em `compilar/` (arduino-cli 1.6.0, mklittlefs 4.1.0). Os núcleos (arduino:avr 1.8.8, esp32:esp32 3.3.13, rp2040:rp2040 6.4.0) vêm do índice oficial de cada um, por projeto. Rodam como processo separado. |
| [Tinkercad Circuits](https://www.tinkercad.com/circuits) | Fechado (Autodesk) | — | Arduino Uno no navegador, didático; sem ESP32 | **Só ideias de UX didática.** |
| [Proteus VSM](https://www.labcenter.com) | Comercial | — | Simulação SPICE + MCU, só Windows; ESP32 depende de modelo de terceiros | **Só referência** de recursos analógicos. |
| [esprite](https://github.com/rvben/esprite) | MIT | C++ | CLI de simulação ESP32 voltada a agentes de IA | Ideias para a CLI (`--esperar`, saída estruturada). |
| [smoltcp](https://github.com/smoltcp-rs/smoltcp) | 0BSD | Rust | Pilha TCP/IP em espaço de usuário | **Dependência** do crate `rede` (03/12/2026, versão 0.12): NAT, DHCP e sockets do roteador virtual. Nenhum código copiado; a 0BSD não exige aviso, mas ele está em `rede/NOTICE.txt` e no `THIRD_PARTY_LICENSES`. Com a feature `ponte` (desligada por padrão) entram também libloading (ISC, carrega o `wpcap.dll` do Npcap instalado pelo usuário) e libc (MIT OR Apache-2.0); o Npcap não é distribuído. |
| [getrandom](https://github.com/rust-random/getrandom), [libc](https://github.com/rust-lang/libc), [signal-hook-registry](https://github.com/vorner/signal-hook) | MIT OR Apache-2.0 | Rust | Gerador aleatório do sistema; `geteuid`; Ctrl+C no tokio | **Dependências** (03/12/2026, EMU-SA-02): `getrandom` 0.3 no `servidor` (segredo da sessão), `libc` 0.2 só em Linux/macOS (dono da pasta privada), feature `signal` do tokio no CLI (traz `signal-hook-registry` 1.4 e `errno` 0.3 em Linux/macOS). Já eram dependências indiretas, menos as duas últimas. Nenhum código copiado; nota no `THIRD_PARTY_LICENSES`. |
| [esp-rom-elfs](https://github.com/espressif/esp-rom-elfs) | Apache-2.0 | — | ROMs de máscara dos chips | **Baixadas no primeiro uso** (D10): release `20260528`, SHA-256 do pacote e de cada ROM conferidos (`mcus/esp32/src/rom.rs`). Não ficam no repositório. Não traz a ROM do ESP8266. |
| ROM de máscara do ESP8266 | Sem licença pública (Espressif) | — | Boot real do ESP8266 | **Não baixada nem embutida** (fase 6, 03/12/2026): não achamos fonte oficial com licença que permita redistribuir ou baixar. Boot direto com ganchos em Rust; quem tiver a própria ROM passa `--rom`. |
| [Arduino ESP8266](https://github.com/esp8266/Arduino) (núcleo) | LGPL-2.1; `tools/sdk` com licença da Espressif | C/C++ | Mapa de símbolos da ROM (`tools/sdk/ld/eagle.rom.addr.v6.ld`), pinos das placas (`variants/*/pins_arduino.h`) | **Só fatos** (fase 6): endereços de ~80 funções da ROM em `mcus/esp8266/src/rom.rs`, rótulos D0..D8 e o LED de cada placa em `placa.rs`. Nenhum arquivo nem trecho de código copiado. Mapa de registradores (UART, GPIO, FRC, SPI, IO_MUX, RTC) conferido com `esp8266_peri.h` e com os `*_register.h` do ESP8266_RTOS_SDK, também só como fatos. |

### Firmware de terceiros nos testes

| Arquivos | Origem | Licença |
|---|---|---|
| `mcus/esp32/testes/hello-classico/{bootloader,particoes,app}.bin` | esp32sim `web/wasm/fw/public/classic-hello-*` (commit acima): hello_world do ESP-IDF 5.5.4 para esp32dev | Fonte do exemplo CC0-1.0; o binário liga ESP-IDF e Mbed TLS (Apache-2.0), FreeRTOS (MIT), TLSF (BSD-3-Clause), Xtensa HAL (MIT), newlib e o runtime do GCC (GPLv3 **com a exceção de runtime 3.1**, que libera o binário). Inventário completo em `testes/hello-classico/NOTICE.txt`. |
| `mcus/esp32/testes/hello-classico/esperado-uart0.txt` | esp32sim `tests/golden/hello-classic.console.txt` | MIT (esp32sim) |
| `mcus/esp32/testes/hello-{s3,c3,c6}/{bootloader,particoes,app}.bin` | esp32sim `web/wasm/fw/public/{hello,c3-hello,c6-hello}-*` (commit acima): hello_world do ESP-IDF para S3, C3 e C6 (03/12/2026, fase 5) | Fonte do exemplo CC0-1.0. O esp32sim não traz NOTICE para estes; supomos as mesmas bibliotecas do hello clássico (sem o Xtensa HAL no C3/C6), sem conferir no mapa de ligação. Textos no `NOTICE.txt` de cada pasta. |
| `mcus/esp32/testes/hello-s3/esperado-uart0.txt` | esp32sim `tests/golden/hello-s3.console.txt` (igual byte a byte) | MIT (esp32sim) |
| `mcus/esp32/testes/hello-{c3,c6}/esperado-uart0.txt` | Gerados por nós (`EMULADOR_REGERAR_OURO=1`). Diferem do ouro do esp32sim só na linha `rst:` (lá imitam um módulo real), em 1 ms de carimbo e, no C6, no tamanho da flash (8 MB) | Nosso |
| `execucao/testes/wifi-apsta-classico/{bootloader,particoes,app}.bin` | esp32sim `web/wasm/fw/public/classic-wifi_apsta.bin`, `classic-softap-{bootloader,ptable}.bin` (commit acima): exemplo `wifi-apsta` (AP+STA) do ESP-IDF 5.5.4 para o ESP32 clássico (03/12/2026, f3-simulacao; usado também em `exemplos/rede-wifi-apsta/`) | Fonte do exemplo MIT (esp32sim). O binário liga ESP-IDF e as bibliotecas Wi-Fi/PHY da Espressif e Mbed TLS (Apache-2.0), wpa_supplicant (BSD), FreeRTOS (MIT), lwIP e TLSF (BSD-3-Clause), newlib e o runtime do GCC (GPLv3 com a exceção de runtime 3.1). Inventário em `NOTICE.txt` da pasta. |
| `mcus/esp8266/exemplos/pisca.bin` | Gerado por nós (`cargo run -p mcu-esp8266 --example gerar`), programa call0 montado à mão: só código nosso, sem SDK nem ROM | Nosso (MIT OR Apache-2.0) |
| `mcus/esp32/dados/classico/{bootloader,particoes}.bin` | Cópia dos de `testes/hello-classico`, embutida no executável para ELF com segmentos de flash (03/12/2026) | Mesmas licenças do item acima; textos em `mcus/esp32/dados/classico/NOTICE.txt`. |

## O que cada um traz para o nosso projeto

| Recurso | De onde vem |
|---|---|
| Núcleo ESP32 fiel, rede, BLE | esp32sim (dependência) |
| Flash via esptool por socket, Thread/Matter | esp-emulator (ideias) |
| Protoboard, peças ilustradas, UX de bancada | SVG próprio; wokwi-elements (referência de desenho) + Wokwi/Velxio (ideias) |
| Arduino Uno/Nano/Mega | avr8js (port) |
| Raspberry Pi Pico | rp2040js (port) |
| CLI para CI e agentes | esprite / wokwi-cli (ideias) |

## Regra para contribuidores

Antes de trazer código de fora: confira a licença, registre a origem nesta tabela e no cabeçalho
do arquivo (`// Portado de <projeto> (<licença>), commit <hash>`), e inclua o aviso no
`THIRD_PARTY_LICENSES`. GPL, AGPL e "sem licença" **não entram**.
