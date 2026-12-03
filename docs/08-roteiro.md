# 08 — Roteiro

Fases em ordem. Cada uma tem entregas e um **critério de pronto** verificável. Ao concluir uma
fase, marcar com data e commit. Códigos entre colchetes ([A1], [O3]…) são as dores e
oportunidades de [10](10-dores-e-oportunidades.md) que a entrega resolve.

## Fase 0 — Documentação e arquitetura ✅ *03/12/2026*

Docs 00–14, licença, AGENTS.md, repositório público em `adelson70/emulador-microcontrolador`.

## Adiantado — Laboratório ao vivo + MCP ✅ *03/12/2026*

Pedido R19 (ver [14](14-mcp-e-agente.md)). Puxa para frente partes das fases 2 e 3, **sem
emulação do chip ainda**:

- Workspace Cargo: `laboratorio` (modelo, comandos, rede/DHCP, avisos), `servidor` (app local,
  WebSocket, desfazer, salvar), `mcp` (24 ferramentas), `app/cli` (`emulador-mcu abrir | mcp`),
  `app/ui` (Mapa, Bancada, cursor do agente).
- Mapa com 9 tipos de dispositivo, links Wi-Fi/cabo, DHCP por roteador, switch, clones com MAC/IP.
- Bancada com ESP32 DevKit V1, protoboard 830 furos, 12 peças (encaixe nos furos ou soltas), fios.
- Avisos elétricos (14 regras), desfazer, salvar/abrir com gravação automática.
- Usuário edita com o mouse; agente edita pelo MCP com cursor animado e espera da animação.
- 11 testes automáticos; roteiro MCP de 24 chamadas; telas conferidas com o Obscura.
- Importador do **Wokwi** (`diagram.json` ou pasta) pelo crate `importar` e a ferramenta
  `laboratorio_importar` (D19) [O12]; Fritzing só lista as peças. *03/12/2026*

## Fase 1 — ESP32 sem tela (prova de vida)

- Workspace Cargo com `nucleo`, `mcus/esp32` (adaptador do esp32sim) e `app/cli`.
- `emulador-mcu run --mcu esp32 --placa devkit-v1 --firmware x.bin` com serial no terminal.
- Download das ROMs com SHA-256 (D10).
- Flash persistente em arquivo; tamanho de flash/PSRAM por placa [D1] [C4].
- Relógio emulado único (D13) [C6].
- CI em **Windows e Linux** x86_64 + Linux arm64 desde o primeiro commit de código (D12) [A4].
- Medir L1, L2, L3, L15 ([06](06-lacunas-e-pendencias.md)) e registrar.
- Testes de ouro: hello_world, Blink (trace de GPIO2), WiFiClient (HTTP 200).
- **Benchmarks no CI** (1 ocioso, 1 IoT, 1 a 100%) e medição de L22/L24 ([13](13-laboratorio-e-desempenho.md)).

**Pronto quando:** os três testes de ouro passam no CI em Windows e Linux, a tabela de
periféricos do DevKit V1 está em `docs/mcus/esp32.md` e o desempenho medido em x86_64 está
registrado.

**Estado (03/12/2026) — integração 1 (merges `ffe400f` núcleo e `a95e205` CI/desempenho).**

Pronto:

- `nucleo` (`ffe400f`): `Instante`/`Relogio` (D13), `PinoId`, `Nivel`, `EventoPino`, `Firmware`,
  `Erro` e o trait `Microcontrolador`, usável como `Box<dyn Microcontrolador>`.
- `mcus/esp32`: `Esp32` implementa o trait; placas `devkit-v1` (4 MB, sem PSRAM), `esp32-wrover`,
  `s3-devkitc-1` e `s3-devkitc-1-n16r8`, com flash e PSRAM aplicados ao chip; **flash persistente
  em arquivo** (setor de 4 KiB, só o que mudou); **ELF** (RAM direto; com segmentos de flash vira
  imagem de app em 0x10000 com bootloader e partições embutidos); **trace de GPIO** datado no
  relógio emulado; ADC em milivolts.
- `emulador-mcu rodar` com `--placa`, `--flash` e `--trace-gpio[=arquivo]`.
- Testes de ouro: hello_world (devkit-v1), hello_world com flash persistente, blink com eventos
  de GPIO datados e blink em ELF. O esp32sim não traz firmware de GPIO pré-compilado com licença
  livre; o blink é montado à mão em `amostras.rs` e o teste tolera variação menor que 2x no meio
  período (modelo de custo do esp32sim).
- CI (`a95e205`, `.github/workflows/ci.yml`): fmt, clippy `-D warnings` e testes em
  windows-latest, ubuntu-22.04 e ubuntu-24.04-arm; ROMs baixadas com SHA-256 e em cache; job
  `desempenho` publica `resultado-desempenho.json`.
- Crate `desempenho` (medir/adotar/listar e `cargo bench`) com 8 cenários; números em
  [`docs/desempenho`](desempenho/README.md) e tabela "Metas x medido" em
  [13](13-laboratorio-e-desempenho.md). Windows x86_64 (Ryzen 5 4600G, release): ocioso 3,35 %
  de um núcleo (meta < 1 %, **não atingida**), IoT 22,2x com 4,5 %, 100 % de CPU 1,84x (meta
  0,5x), 16,4 MB por ESP32, boot 12 ms, 1000 comandos em 1,8 ms.
- L3 fechada; L1 parcialmente resolvida; L2, L22 e L24 medidas em release (Windows).

Falta:

- **O `ci.yml` nunca rodou no GitHub** (só validado como YAML); `sha256sum`/`tar` no bash do
  Windows e o runner arm64 não foram verificados.
- Linux x86_64 e arm64 **sem medição** (perfis `ci-*` da linha de base vazios; depois da primeira
  execução, baixar os 3 artefatos e rodar `desempenho adotar`). Até lá a trava de 10 % só publica.
- UART1/2 sem saída (esp32sim só captura a UART0; L27), pinos nomeados da placa (LED GPIO2, botão
  BOOT; L28), ELF com partições próprias (L29).
- S3: boot direto no app, ELF e as outras placas só têm teste unitário de tamanho de flash/PSRAM.
- Teste de ouro WiFiClient (HTTP 200) e benchmarks de 20 e 100 ESP32 IoT (o esp32sim ainda não
  tem Wi-Fi/MQTT); perfilamento (perf, ETW).
- ~~Ligar o `nucleo` ao laboratório e ao MCP~~ — feito na integração 2 (`81ef4ea`, crate
  `execucao`; ver Fase 3).

## Fase 2 — Bancada (interface) e instaladores

- App Tauri 2: tela inicial, bancada, protoboard, placa DevKit V1, fios.
- Netlist + solver digital/resistivo + transistor como chave (D6) [C1].
- **Assistente de montagem** (avisos elétricos) [O3]; bounce no botão [C5].
- Peças: LED, resistor, botão, potenciômetro, buzzer, LED RGB, transistor NPN/MOSFET.
- Editor Monaco, uma aba por UART, plotter, aba Lógica [F2] [F3].
- Compilar Arduino com `arduino-cli` baixado sob demanda, **versão do core por projeto**, dicas
  de migração 2.x→3.x e de include com caixa errada [A2] [E1] [E2] [E3].
- Abrir/importar projetos Arduino IDE, PlatformIO, ESP-IDF e Rust (D19) [E4].
- Pasta `data/` → imagem LittleFS/SPIFFS [D2].
- Salvar/abrir `projeto.json` e `.zip`; exportar PNG/SVG + **lista de materiais** [G2] [G3] [O7].
- Interface em pt-BR [A6].
- **Instaladores:** Windows `.exe`/`.msi`/`.zip` portátil; Linux AppImage/`.deb`/`.rpm` [A3]
  ([11](11-plataformas-windows-linux.md)).

**Estado (03/12/2026) — parcial, só motores sem tela (merges `7dfc621` elétrica e `86f9fe6` compilar).**

Pronto:

- `eletrica` (`7dfc621`, D6): análise nodal com Gauss (pivô parcial) e iteração de estados para
  LED, NPN e MOSFET-N; resistor, fio, fonte, pino do MCU (alta impedância, entrada, pull-up,
  pull-down, push-pull, dreno aberto), botão com rebote determinístico, potenciômetro, LDR, NTC,
  `adc(no, bits, vref)`; 7 avisos; `resolver_com` avisa só os pinos cujo nível mudou. 10k
  recálculos em 54,5 ms (5,45 µs cada). Matriz densa O(n³): serve para dezenas de nós.
- `compilar` (`86f9fe6`): arduino-cli 1.6.0 e mklittlefs 4.1.0 baixados sob demanda com versão e
  SHA-256 fixados; núcleo **por projeto** (arduino:avr 1.8.8, esp32:esp32 3.3.13, rp2040:rp2040
  6.4.0; `--nucleo-versao`); devolve `.hex/.bin/.elf/.map/.uf2` e uso de flash/RAM; dicas em
  pt-BR (migração ESP32 2.x→3.x, caixa em `#include`, biblioteca faltando, flash/RAM estourada);
  imagem LittleFS de `data/`; `emulador-mcu compilar <pasta> [--fqbn ...]`.

Falta:

- Tauri, bancada na tela, editor Monaco, plotter, aba Lógica, instaladores, exportar PNG/SVG e
  lista de materiais, interface em pt-BR.
- ~~`eletrica` não está ligado ao `laboratorio`~~ — ligado em 03/12/2026 (`81ef4ea`):
  `execucao/src/bancada.rs` traduz a netlist do laboratório em nós e elementos e resolve a cada
  evento de pino. Fora do escopo do modelo: PNP/MOSFET-P, capacitor, indutor, transitório, diodo
  genérico/Zener.
- `compilar`: o núcleo `esp32:esp32` (> 300 MB) **não foi baixado**, então compilar para ESP32 de
  verdade não foi verificado (teste só com `EMULADOR_TESTE_ESP32=1`); RP2040 só resolve núcleo e
  URL; Linux/macOS não foram exercitados; as saídas `esp32-3x-*` e `linux-*` de teste foram
  escritas à mão. O comando `compilar` existe no laboratório/MCP desde `81ef4ea`, mas **nunca
  rodou de verdade** (exige baixar arduino-cli e núcleos); falta na interface.
- Abrir/importar ESP-IDF e Rust; `projeto.json`/`.zip`.

**Pronto quando:** o roteiro "5 minutos" da [visão](01-visao-e-objetivos.md) funciona num PC
Windows limpo **e** num Ubuntu 22.04 limpo, instalando pelo pacote, sem Docker/Python/MSYS2.

## Fase 3 — Rede e vários dispositivos

- **Mapa** e **modo Simulação** no estilo Packet Tracer (D14): lista de eventos, passo a passo,
  pacotes animados; dispositivos de apoio (PC virtual com navegador, broker MQTT, roteador).
- Modos de rede Isolada, NAT, **Publicada** (LAN acessa via IP do PC/mDNS) e **Ponte** com a placa
  de rede do PC — cabo primeiro, depois Wi-Fi com MAC-NAT (D15, [12](12-rede.md)) [O6].
- Painel de rede: APs configuráveis, SoftAP, redirecionamento de porta, pcap [B4].
- **Injeção de falhas**: derrubar Wi-Fi, perda/latência, sensor desconectado [O4].
- Exemplos: WebServer (abre no navegador), MQTT, HTTPS, NTP.
- **Laboratório** (D16): vários MCUs no mesmo projeto, cada um com IP próprio, mesmo ar e fios
  entre eles; ESP-NOW; clonar N vezes, gravar em lote, roteiros de cenário, monitor de recursos;
  regimes sincronizado/tempo real; benchmarks de 20 e 100 ESP32 no CI [B1] [B6].
- Interoperar com placas físicas na LAN (MQTT/HTTP/UDP/mDNS via ponte) e com a internet.
- Serial externa: pty no Linux, TCP/RFC2217 no Windows; gravar com `esptool` no emulador [O2].
- MCP ganha ferramentas de execução: firmware, serial, pinos, eventos (já existe o MCP de montagem) [O9].

**Estado (03/12/2026) — integração 2: parcial, sem tela (merges `81ef4ea` execução e `3a3a3f0`
rede; commits `5ac116a` e `339ba14`).**

Pronto:

- `execucao` (`81ef4ea`): firmware rodando no laboratório. Trait `McuLigado` (modo de cada pino,
  `vdd`) sobre `Microcontrolador`, com adaptadores para ESP32, ATmega328P (16 MHz) e RP2040 (Pico).
  `Bancada` liga o chip à netlist: LED, resistor, botão com rebote, potenciômetro, LDR e NTC no
  solver `eletrica`; DHT22, SSD1306, LCD I2C, HC-SR04, relé etc. pelos modelos de `pecas`, numa
  fila de eventos por tempo (pull-up nas linhas I2C/DHT, peça só responde com VCC–GND ≥ 2,4 V,
  fatia de 2 µs perto de peça reativa). Uma thread por dispositivo (`sessao.rs`), serial com
  cursor, ritmo por `velocidade`. Placas Arduino Uno e Raspberry Pi Pico no laboratório; peças
  novas no catálogo (ntc, lcd1602-i2c, lcd2004-i2c, neopixel, mpu6050, sdcard; relé com 6 pinos).
  **13 ferramentas MCP de execução** (37 no total, [14](14-mcp-e-agente.md)) [O9]; mensagem
  WebSocket `execucao`; `emulador-mcu rodar --chip atmega328p|rp2040`.
- `rede` (`3a3a3f0`): rede virtual movida por `Rede::avancar(instante_us)` — switch/AP com
  aprendizado de MAC, roteador com DHCP real, DNS (nomes locais + resolvedor do PC), NAT TCP/UDP
  sobre smoltcp 0.12 (0BSD), modos Isolada, NAT e Publicada com publicação de porta TCP/UDP,
  ESP-NOW entre MACs (quadro de ação 802.11), broker MQTT 3.1.1 e servidor HTTP virtuais, PC
  virtual (`Estacao`), registro de eventos em JSON para o modo Simulação. Ponte com a placa do PC
  atrás da feature `ponte` (Npcap/AF_PACKET), com confirmação explícita. Gancho no ESP32:
  `Esp32::rede_ligar`, `rede_quadros_enviados`, `rede_receber_quadro`.

Falta:

- **Interface**: nada em `app/ui` desenha a execução (as mensagens `execucao` chegam ao
  WebSocket sem tela); Mapa/modo Simulação ainda não consomem os eventos da `rede`.
- **`rede` não está ligado** ao `laboratorio` (o IP do Mapa entra por `reservar_ip`), à
  `execucao` nem ao MCP. Nenhum firmware real associou ao AP e trocou quadros com a `Rede`;
  ESP-NOW com firmware real depende do esp32sim emitir o quadro de ação.
- **Não verificado**: ponte com placa real (só compila; precisa de admin/Npcap) e MAC-NAT do
  Wi-Fi; publicar em `0.0.0.0` (teste `#[ignore]`); `rede` no Linux (só `cargo check`); NAT para a
  internet pública; 20/100 dispositivos; ping para fora e RST tardio de NAT.
- Faltam mDNS, perda/latência/jitter por porta, pcap, IPv6, detecção de rede pública, 802.1X,
  binário auxiliar com `setcap`; serial externa (pty/RFC2217); clonar/gravar em lote, roteiros de
  cenário, regimes sincronizado/tempo real; exemplos WebServer/MQTT/HTTPS/NTP.
- ESP32: a direção do pino é inferida pelos eventos (falta `Esp32::gpio_estado` em `mcu-esp32`);
  pino escrito e depois lido (DHT22, I2C por software) fica preso como saída, então DHT22 só foi
  testado com chip de mentira. I2C/SPI de hardware do ESP32 e TWI/SPI do AVR não saem nos pinos
  (SSD1306 só por bit-bang, testado com roteiro). ESP32-S3 não ligado ao laboratório.
- Pico: `pino_definir` com `milivolts` dá erro; só a UART0 é registrada. O trace da CLI mostra o
  AVR com numeração do Uno.
- Só build debug: desempenho da bancada e da rede não medido em release.

**Pronto quando:** os exemplos rodam, o servidor web do ESP32 abre em `localhost` e dois ESP32
trocam mensagens por ESP-NOW — em Windows e Linux; um celular na mesma rede abre o servidor web
do ESP32 emulado em modo Ponte; o modo Simulação mostra o MQTT passo a passo.

## Fase 4 — Peças, BLE e comunidade

- DHT22, HC-SR04, SSD1306, LCD 16x2 I2C, NeoPixel, servo, relé, LDR, NTC, MPU6050, cartão SD,
  L298N, motor DC, motor de passo, touch [C2] [C3] [D3].
- Peças declarativas (JSON/SVG) e nativas; editor visual de pinos (D7) [G1].
- BLE (L5) [B2]; rádio virtual genérico (LoRa, nRF24) [B5].
- Scan com as redes Wi-Fi reais do PC; ponte BLE com o adaptador do PC [O14] [O15].
- Importadores Wokwi (✅ adiantado 03/12/2026), Velxio, Fritzing e SimulIDE; exportar `diagram.json` e netlist KiCad (D19) [O12].

**Estado (03/12/2026) — parcial (merges `5960455` peças e `f9009a4` importadores).**

Pronto:

- `pecas` (`5960455`): DHT22, HC-SR04, SSD1306 (I2C, conferido pixel a pixel), LCD 16x2/20x4 I2C, servo, NeoPixel, MPU6050, buzzer, relé, botão, potenciômetro, LDR, NTC e cartão SD, mais decodificadores I2C/SPI e o `Banco` de teste; 72 testes de ouro com os tempos do datasheet.
- `importar` (`f9009a4`): Fritzing (`.fzz`/`.fz` de verdade), SimulIDE (`.sim1`/`.simu`, só o formato), Arduino IDE (pasta de sketch) e PlatformIO (`platformio.ini`); exportar `diagram.json` do Wokwi (ida e volta) e netlist KiCad `.net`; ferramentas MCP `laboratorio_importar` (5 formatos) e `laboratorio_exportar`.

Falta:

- ~~`pecas` não está ligado ao núcleo~~ — ligado em 03/12/2026 (`81ef4ea`) pela `Bancada` do crate `execucao`; ainda **sem interface**. Tempos do datasheet, sem conferência com hardware; com firmware real só ESP32/AVR/Pico piscando LED e botão (DHT22 e SSD1306 por roteiro). As divergências de catálogo foram resolvidas: relé com 6 pinos, peças que faltavam entraram, `endereco` em texto e buzzer `tipo` são traduzidos na bancada.
- Peças: UART e 1-Wire genéricos, rolagem por hardware do SSD1306, busy flag do HD44780, SD em SDIO; peças declarativas (JSON/SVG) e editor de pinos; L298N, motor DC, motor de passo, touch; BLE e rádio.
- Importadores: Velxio (sem formato público documentado), ESP-IDF, KiCad e EasyEDA como origem; guardar o código dos sketches no projeto; trocar os arquivos de teste de Fritzing e SimulIDE por arquivos reais com licença livre; botão Importar/Exportar na interface.

## Fase 5 — Família ESP32 e desempenho

- ESP32-S3, C3, C6 com suas DevKits (a base já emula; é adaptador + desenho da placa).
- **JIT x86_64** contribuído ao esp32sim (D16) [O1].
- Laboratório no servidor (sem tela) com a interface conectando por rede [O18].
- Gravar e reproduzir sessão [O5]; modo aula com correção automática [O8].
- Hotspot real (experimental) [O13].

**Marco v1.0:** fases 1–5 completas, auditoria de segurança feita, instaladores assinados (L9),
Windows e Linux com os mesmos testes passando.

## Fase 6 — ESP8266

`mcus/esp8266` (NodeMCU, Wemos D1 mini, ESP-01 com firmware AT) [B3] — depois da pesquisa L16.

## Fase 7 — AVR (Arduino Uno/Nano/Mega)

Port do avr8js para Rust em `mcus/avr`; compilar com `arduino-cli` + `arduino:avr`.

**Estado (03/12/2026) — crate `mcu-avr` (merge `2d4ca31`, commit `0eec225`).** ATmega328P: CPU
completa, GPIO, Timer0/1/2 (normal, CTC, PWM), USART, ADC, EEPROM, interrupções e carregador de
HEX; 84 testes (ADD/ADC/SUB/SBC/CP/CPC/AND/OR/EOR em todos os 65.536 pares de operandos contra
fórmulas independentes, pisca PB5 com período exato em ciclos, USART a 9600 e 115200, Timer1 em
CTC, PWM de servo). Dois bugs achados e corrigidos (BCLR agia como BSET; TOV em modo normal).

Falta: SPI, TWI/I2C, comparador analógico, watchdog e captura de entrada; ADC só em rodar livre;
modos de sono não param os timers; só 16 MHz conferido; sem HEX real do avr-gcc (não comparado com
o avr8js nem com hardware); ATmega2560 (Mega). O adaptador para o trait `Microcontrolador` foi
feito em 03/12/2026 (`81ef4ea`, `execucao/src/avr.rs`); TWI/SPI não saem nos pinos.

## Fase 8 — RP2040 (Pico / Pico W)

Port do rp2040js em `mcus/rp2040`.

**Estado (03/12/2026) — crate `mcu-rp2040` (merge `b5fe5a8`, commit `eb0da44`).** Cortex-M0+
(Thumb completo), NVIC/SysTick, SIO (divisor e interpoladores), GPIO, UART, TIMER, relógios/PLL,
watchdog; `.bin` e `.uf2`; boot sem bootrom (pula o boot2); 32 testes de ouro (pisca GPIO25 por
`.bin` e `.uf2`, UART "Ola", SysTick com WFI, alarme do TIMER).

Falta: segundo núcleo e FIFO do SIO; PIO, DMA, PWM, ADC, I2C, SPI, RTC e USB (blocos ignorados);
bootrom real nunca baixada nem executada; nenhum firmware real (SDK C ou Rust) testado, só Thumb
montado à mão; Pico W (CYW43/Wi-Fi). O adaptador para o trait `Microcontrolador` foi feito em
03/12/2026 (`81ef4ea`, `execucao/src/rp2040.rs`); tensão analógica de fora não é aceita.

~~Fase 9 — Navegador (WebAssembly)~~ — removida em 03/12/2026 (D18: sem WebAssembly, tudo local).

## Depois

STM32 (L7), depuração por GDB [F1], autocompletar com clangd [E5], hardware-in-the-loop [O10],
estimativa de consumo [O11], gravação de vídeo da bancada.
