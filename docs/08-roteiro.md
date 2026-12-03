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
  WebSocket, desfazer, salvar), `mcp` (23 ferramentas), `app/cli` (`emulador-mcu abrir | mcp`),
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

**Estado (03/12/2026) — em andamento.**

Feito:

- `mcus/esp32` (crate `mcu-esp32`): fachada `Esp32` sobre o esp32sim fixado no commit
  `8d018ca9`, chips ESP32 e ESP32-S3 ([README](../mcus/esp32/README.md)).
- `emulador-mcu rodar <firmware> [--chip esp32|esp32s3] [--segundos N]` mostra a UART0 no
  terminal. Aceita a imagem inteira da flash ou os três arquivos do build
  (`--bootloader`, `--particoes`).
- ROMs baixadas no primeiro uso com SHA-256 (D10), para a pasta de dados ([11](11-plataformas-windows-linux.md)).
- Teste de ouro hello_world do ESP32 clássico: saída da UART0 igual byte a byte à do esp32sim.
- L3 fechada (compila no Windows); L2 medida em parte (debug).

Falta:

- Placa `devkit-v1` (`--placa`), flash persistente em arquivo, tamanho de flash/PSRAM por placa.
- Firmware em ELF; boot direto no app do S3 (experimental, o hello_world do S3 entra em pânico).
- Testes de ouro Blink (trace de GPIO2) e WiFiClient: falta firmware com licença livre.
- CI Windows/Linux/arm64, benchmarks, medição em release (L2, L22).
- Ligar ao laboratório e ao MCP (`firmware_carregar`, `serial_ler`, `gpio_*`).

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

## Fase 8 — RP2040 (Pico / Pico W)

Port do rp2040js em `mcus/rp2040`.

~~Fase 9 — Navegador (WebAssembly)~~ — removida em 03/12/2026 (D18: sem WebAssembly, tudo local).

## Depois

STM32 (L7), depuração por GDB [F1], autocompletar com clangd [E5], hardware-in-the-loop [O10],
estimativa de consumo [O11], gravação de vídeo da bancada.
