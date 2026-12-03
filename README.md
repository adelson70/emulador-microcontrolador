# emulador-microcontrolador

Emulador de microcontroladores **open source**, escrito em **Rust**, num **único executável**:
abra o programa, escolha o microcontrolador (ESP32, Arduino Uno ou Raspberry Pi Pico), monte o
circuito numa **protoboard virtual**, coloque o seu código e rode — com **rede virtual** (Wi-Fi
com DHCP), monitor serial e componentes (LED, botão, sensores, displays…).

> **Estado (03/12/2026):** prévia em desenvolvimento. O laboratório, o MCP e a execução de
> firmware funcionam; instaladores, ponte com a placa de rede do PC e vários recursos da v1.0
> ainda não. O que funciona e o que falta estão abaixo e no [roteiro](docs/08-roteiro.md).

## Baixar

Site: **https://adelson70.github.io/emulador-microcontrolador/** ·
[Windows (.zip)](https://github.com/adelson70/emulador-microcontrolador/releases/latest/download/emulador-mcu-windows-x86_64.zip) ·
[Linux (.tar.gz)](https://github.com/adelson70/emulador-microcontrolador/releases/latest/download/emulador-mcu-linux-x86_64.tar.gz) ·
[todas as versões](https://github.com/adelson70/emulador-microcontrolador/releases)

**Atenção:** a versão publicada para baixar é a `v0.1.0`, anterior à execução de firmware no
laboratório, à interface de execução e à rede ligada ao firmware. Para ter tudo o que este README
descreve, compile do código (abaixo) até a próxima versão sair.

Os executáveis são gerados pelo GitHub Actions (`.github/workflows/release.yml`) ao enviar uma tag
`v*`. O site fica em `site/` e é publicado pelo `.github/workflows/site.yml`.

## Compilar do código

Precisa do Rust estável (`rustup`). Nada de Docker, Python ou MSYS2.

```bash
git clone https://github.com/adelson70/emulador-microcontrolador
cd emulador-microcontrolador
cargo build --release -p emulador-mcu
# o executável fica em target/release/emulador-mcu (no Windows, emulador-mcu.exe)
```

## Como usar

Um executável, quatro comandos (`emulador-mcu --help` lista as opções):

| Comando | Para quê |
|---|---|
| `emulador-mcu abrir [lab.json]` | abre o laboratório no navegador, em `127.0.0.1:4810` (`--porta`, `--sem-navegador`) |
| `emulador-mcu rodar <firmware>` | roda um firmware sem tela e mostra a UART0 no terminal |
| `emulador-mcu compilar <pasta>` | compila um sketch Arduino (baixa o arduino-cli e o núcleo na primeira vez) |
| `emulador-mcu mcp` | servidor MCP (stdio) para agentes de IA |

**Abrir** um exemplo e mexer com o mouse:

```bash
emulador-mcu abrir exemplos/laboratorio-iot.json
```

Exemplos prontos em [`exemplos/`](exemplos), cada um com um `README.md`: `uno-pisca-servo`
(Arduino Uno com LED e servo), `rede-wifi-apsta` (ESP32 com firmware real na rede e modo
Simulação), `laboratorio-iot.json` (4 ESP32 com DHT22 e MQTT, só montagem), `webserver` e `mqtt`
(sketches ainda não compilados).

**Rodar** sem tela (o ESP32 baixa as ROMs da Espressif, ~5 MB, na primeira vez e confere o
SHA-256):

```bash
emulador-mcu rodar app.bin --bootloader bootloader.bin --particoes particoes.bin   # ESP32
emulador-mcu rodar pisca.hex --chip atmega328p --segundos 2 --trace-gpio           # Arduino Uno
emulador-mcu rodar app.uf2 --chip rp2040                                           # Pico
emulador-mcu rodar app.bin --chip esp32c3 --bootloader b.bin --particoes p.bin     # C3/C6
```

**Compilar** um sketch (núcleo por projeto; `--nucleo-versao 2.0.17` fixa outra versão):

```bash
emulador-mcu compilar meu-sketch --fqbn arduino:avr:uno
emulador-mcu compilar meu-sketch --fqbn esp32:esp32:esp32 --littlefs   # também a imagem de data/
```

**Ligar na sua IA** (Claude Code, Codex, Cursor…):

```bash
claude mcp add emulador -- /caminho/emulador-mcu mcp
```

Depois peça, por exemplo: *"monte um Arduino Uno com um LED no D13, compile um pisca-pisca e
rode"* — e acompanhe o cursor do agente montando e clicando em Executar. As 42 ferramentas estão
em [docs/14](docs/14-mcp-e-agente.md).

*Open-source microcontroller emulator in Rust: one executable, pick the MCU, wire parts on a
virtual breadboard, run your firmware with a virtual network, and let an AI agent build the lab
live over MCP. Docs are in Brazilian Portuguese for now.*

## O que já funciona

- **Laboratório ao vivo.** Mapa com ESP32, Arduino Uno, Raspberry Pi Pico, roteador, switch,
  broker MQTT, servidor HTTP, PC, celular e nuvens; cada roteador tem sub-rede e DHCP; clonar um
  dispositivo N vezes dá MAC e IP próprios. Bancada com protoboard de 830 furos e 18 peças.
- **Firmware na bancada.** ESP32 (DevKit V1 e S3), Arduino Uno (ATmega328P) e Raspberry Pi Pico
  (RP2040) rodam o firmware de verdade, cada um numa thread. O solver elétrico resolve LED,
  resistor, botão com rebote, potenciômetro, LDR e NTC; as peças com protocolo (DHT22, SSD1306,
  LCD I2C, HC-SR04, servo, relé, NeoPixel…) seguem os tempos do datasheet.
- **Interface de execução.** Barra com Firmware…, Compilar, Executar, Pausar, Reiniciar e
  velocidade; painéis Serial, Plotter, Lógica (exporta VCD) e Compilação; editor de código
  próprio; peças vivas (LED com brilho, servo no ângulo, LCD com o texto).
- **Compilar.** Sketch Arduino pelo editor ou pela CLI, com o `arduino-cli` baixado sob demanda e
  dicas de erro em pt-BR. Verificado para o Uno; para ESP32 e Pico não (núcleos não baixados).
- **Rede virtual ligada ao firmware.** Um ESP32 com firmware real associa ao roteador do Mapa,
  pega IP por DHCP e pinga o gateway. Uma porta do PC pode ser publicada para um dispositivo do
  laboratório (modo Publicada).
- **Modo Simulação** no estilo Packet Tracer: os pacotes do filtro param no switch e andam um
  passo por vez, animados no Mapa, com o detalhe de cada um.
- **Avisos elétricos** antes de queimar: LED sem resistor, curto, pino de strapping, pino só de
  entrada, ADC2 com Wi-Fi, ECHO de 5 V no GPIO e outros.
- **Agente de IA ao vivo (MCP).** 42 ferramentas: montar, ligar fios, carregar firmware, compilar,
  executar, ler a serial, mexer nas peças, rede e Simulação. O cursor do agente aparece na tela e
  clica nos mesmos botões que você. Tudo pode ser desfeito (Ctrl+Z).
- **Importar e exportar.** Importa Wokwi, Fritzing, SimulIDE, Arduino IDE e PlatformIO (o circuito
  entra num ESP32 DevKit V1); exporta `diagram.json` do Wokwi e netlist do KiCad.
- **Tudo local, sem WebAssembly.** A interface é servida pelo próprio executável em `127.0.0.1`,
  sem CDN nem conta. Feito para Windows e Linux; o CI (Windows, Linux x86_64 e arm64) está
  escrito, mas ainda não rodou no GitHub. Até aqui, tudo foi verificado no Windows. O firmware
  emulado não alcança a API do app pelo NAT da rede virtual (corrigido na auditoria de 03/12/2026).

## O que ainda não funciona

- Instaladores (`.msi`, AppImage, `.deb`); por enquanto só o `.zip`/`.tar.gz` da `v0.1.0`.
- Ponte com a placa de rede do PC (só compila; precisa de Npcap/admin) e acesso pela internet a
  partir do ESP32 com firmware real (não testado).
- ESP32-C3 e C6 no laboratório (só na CLI `rodar`); ESP8266, Arduino Mega, Pico W.
- I2C/SPI de hardware do ESP32 e TWI/SPI do AVR não saem nos pinos: SSD1306 e LCD só por
  software; DHT22 com firmware real no ESP32 não funciona ainda.
- ESP-NOW entre ESP32 com firmware real; BLE; mDNS; pcap.
- Os exemplos `webserver` e `mqtt` nunca foram compilados (núcleo ESP32 do arduino-cli não
  baixado).
- Importar Velxio, ESP-IDF e KiCad; importar projeto de Uno/Pico/S3 (o importador recusa).
- Desempenho: um ESP32 ocioso gasta ~3 % de um núcleo (meta < 1 %); 20 e 100 ESP32 não medidos.
- Segurança: a API local exige um segredo por sessão (EMU-SA-02, corrigido em 03/12/2026). Abra a
  interface pelo `emulador-mcu abrir` (ele já põe a chave na URL); com `--sem-navegador`, use o
  endereço que ele mostra no terminal. Detalhes em [docs/14](docs/14-mcp-e-agente.md#segurança) e
  na [auditoria](docs/seguranca/auditoria-03-12-2026.md).
- Fora desta rodada (próximos): ESP8266, app desktop Tauri e instaladores, JIT/desempenho do
  núcleo, gravar sessão e modo aula, rádio LoRa/nRF24/BLE.

Lista completa e critérios de pronto no [roteiro](docs/08-roteiro.md).

## Por que mais um emulador?

Porque as dores de quem usa os atuais continuam sem resposta: offline só no plano pago, um
microcontrolador por vez, nenhum emulador ESP32 aberto com binário para Windows, analógico fraco,
flash que some ao reiniciar. O levantamento completo, com links para as issues mais votadas, está
em [docs/10](docs/10-dores-e-oportunidades.md).

## Documentação

| Doc | Assunto |
|---|---|
| [00 — Fonte da verdade](docs/00-fonte-da-verdade.md) | o que foi pedido, com data; manda sobre as demais |
| [01 — Visão e objetivos](docs/01-visao-e-objetivos.md) | para quem é, o que resolve, o que não é |
| [02 — Escopo](docs/02-escopo.md) | o que entra em cada versão e o que fica de fora |
| [03 — Decisões técnicas](docs/03-decisoes-tecnicas.md) | Rust, Tauri, base esp32sim, licença, rede, compilação |
| [04 — Identidade visual](docs/04-identidade-visual.md) | aparência da protoboard, cores, componentes |
| [05 — Telas e fluxo](docs/05-telas-e-fluxo.md) | telas do app e o caminho do usuário |
| [06 — Lacunas e pendências](docs/06-lacunas-e-pendencias.md) | o que ainda não sabemos e precisa ser medido/decidido |
| [07 — Referências e licenças](docs/07-referencias-e-licencas.md) | projetos estudados, o que dá para reaproveitar e o que não |
| [08 — Roteiro](docs/08-roteiro.md) | fases, entregas e critérios de pronto |
| [09 — Arquitetura](docs/09-arquitetura.md) | pastas, crates, traits e o caminho de um sinal do código ao LED |
| [10 — Dores e oportunidades](docs/10-dores-e-oportunidades.md) | o que incomoda quem usa Wokwi/Velxio/SimulIDE/etc. e as melhorias que ninguém faz |
| [11 — Windows e Linux](docs/11-plataformas-windows-linux.md) | plataformas suportadas, pacotes, diferenças entre os sistemas e CI |
| [12 — Rede](docs/12-rede.md) | modos de rede, da rede isolada à ponte com a placa de rede do PC e hotspot real |
| [13 — Laboratório e desempenho](docs/13-laboratorio-e-desempenho.md) | vários dispositivos com IP próprio, mundo real, regimes de tempo, metas e técnicas de desempenho |
| [14 — MCP e agente ao vivo](docs/14-mcp-e-agente.md) | como ligar na IA, as 42 ferramentas, cursor do agente, execução do firmware, rede e Simulação, segurança |
| [Segurança](docs/seguranca/auditoria-03-12-2026.md) | auditoria `security-audit` de 03/12/2026: achados, correções e pendências |

Para contribuir, leia [CONTRIBUTING.md](CONTRIBUTING.md). Agentes de IA (Codex, Claude Code)
seguem o [AGENTS.md](AGENTS.md).

## Licença

Dupla, à escolha de quem usa: [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE) — o padrão do
ecossistema Rust. Código de terceiros mantém a licença original (ver
[docs/07](docs/07-referencias-e-licencas.md)).

Projeto não oficial, sem vínculo com a Espressif, Arduino, Raspberry Pi ou Wokwi.
