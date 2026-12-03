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
  de um núcleo (meta < 1 %; ~~não atingida~~ — **atingida** com o salto longo: 0,43–0,65 % nos três
  runners do CI em 03/12/2026), IoT 22,2x com 4,5 %, 100 % de CPU 1,84x (meta
  0,5x), 16,4 MB por ESP32, boot 12 ms, 1000 comandos em 1,8 ms.
- L3 fechada; L1 parcialmente resolvida; L2, L22 e L24 medidas em release (Windows).

Falta:

- ~~O `ci.yml` nunca rodou no GitHub~~ — roda a cada push desde a integração 3, verde em Windows,
  Linux x86_64 e arm64.
- Perfis `ci-*` da linha de base ainda vazios: baixar os 3 artefatos do job `desempenho` e rodar
  `desempenho adotar`. Até lá a trava de 10 % só publica.
- ~~UART1/2 sem saída (L27)~~ — captura sob demanda na integração 3; pinos nomeados da placa (LED GPIO2, botão
  BOOT; L28), ELF com partições próprias (L29).
- ~~S3: boot direto no app~~ — teste de ouro na integração 3 (`7f115a0`); ELF do S3 e as outras
  placas só têm teste unitário de tamanho de flash/PSRAM.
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
- Salvar/abrir `projeto.json` e `.zip`; ~~exportar PNG/SVG + **lista de materiais**~~ (feito na
  integração 3, diálogo Exportar) [G2] [G3] [O7]. Integração 3: o arquivo do laboratório leva o
  código do editor de cada microcontrolador (`codigo_definir`); ~~`.zip`~~ feito (projeto
  empacotado com `laboratorio.json` + `codigo/<id>/<id>.ino`, `importar/src/projeto.rs`).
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

- ~~Bancada na tela, editor, plotter, aba Lógica~~ — feitos na integração 3 (ver abaixo). Faltam
  Tauri, instaladores, exportar PNG/SVG e lista de materiais.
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

**Estado (03/12/2026) — integração 3: interface de execução (merge `9630934`, commit `b4609fb`,
ramo `fase/f2-ui-execucao`).**

Pronto:

- **Barra de execução** na Bancada: `Firmware…` (arquivo em base64 ou caminho/pasta de build),
  `Compilar` (código do editor), `Executar`, `Pausar`, `Reiniciar`, velocidade (1×, 0,5×, 0,1×,
  máxima), selo com estado, tempo emulado, firmware e chip.
- **Painéis de baixo**: Serial (lida com `serial_ler` + `desde`, que não rouba o cursor do agente;
  envio com LF/CR+LF/nada), Plotter no formato do Arduino IDE, Lógica (traço dos pinos, janela de
  2 a 30 s, exporta VCD) e Compilação (saída, flash/RAM, dicas) [F2] [F3].
- **Peças vivas** pelo estado real: LED com brilho, LED RGB, botão (segurar aperta), SSD1306,
  LCD 16x2/20x4, servo, buzzer, relé, NeoPixel, DHT22, HC-SR04; LED da própria placa (GPIO2, D13,
  GP25); pino em nível alto fica verde com nível/tensão/modo na dica.
- Bancada própria do **Arduino Uno** e do **Raspberry Pi Pico** (pinos do catálogo); peças novas
  desenhadas (NTC, LCD 16x2/20x4, NeoPixel, MPU6050, microSD, relé de 6 pinos).
- **Editor de código próprio** (`app/ui/editor.js`, sem biblioteca nem CDN, D18) no lugar do
  Monaco: realce C/C++/Arduino, números de linha, recuo, Ctrl+Enter compila, Ctrl+S guarda por
  dispositivo, exemplo por placa.
- Aba **Peça** (propriedades com controle deslizante; vira `peca_ajustar` com firmware rodando);
  **Importar/Exportar** na barra (Wokwi, Fritzing, SimulIDE, Arduino, PlatformIO; exporta Wokwi e
  KiCad) [O12].
- Cursor do agente nas ações de execução (vai até o botão da barra, campo da serial, peça ou
  pino); comandos do usuário por HTTP; sem WebSocket, a página busca `/api/estado` a cada 0,5 s.
- Protocolo: `serial_ler.desde`/`fim`, `compilar.codigo`, eventos das ações de execução
  (`foco.alvo` = `controle`/`peca`/`pino`) — ver [14](14-mcp-e-agente.md).
- Roteiro de teste no Obscura (`app/ui/testes/rodar-obscura.sh`): 23/23 na integração 3; 31/31
  no rumo à v1.0 (32/32 com o código no laboratório; aula, gravação, 7 segmentos, SVG, lista de materiais, tema; o PNG fica de fora
  porque o Obscura não desenha SVG em canvas).

Falta (desta parte):

- SSD1306, LCD e NeoPixel com firmware real (o AVR não tem TWI e o I2C do ESP32 não sai nos
  pinos; desenho conferido injetando estado). WebSocket direto num navegador real, download por
  `<a download>`, seletor de arquivo, rolagem automática da serial e arrastar com o mouse não
  foram vistos (limites do Obscura). Compilar ESP32/Pico pelo editor (núcleos não baixados).
- A aba Lógica amostra o estado publicado (até 10 por segundo): pulsos curtos podem sumir; falta
  borda com tempo vinda da sessão. Tema escuro da interface (só editor e serial são escuros).
- ~~O exemplo do editor para S3/C3/C6 ainda é o do DevKit V1 (GPIO2)~~ — exemplos próprios com
  LED externo no GPIO4 (integração 3).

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

**Estado (03/12/2026) — integração 3: rede ligada à execução e modo Simulação (merge `c6b65a9`,
commit `d427ed3`, ramo `fase/f3-simulacao`).**

Pronto:

- `execucao/src/rede_lab.rs` (`RedeLaboratorio`): uma `rede::Rede` por roteador Wi-Fi do Mapa,
  com ESP32, broker MQTT, servidor HTTP, PC virtual e celular da sub-rede; refeita só quando os
  membros mudam. `McuLigado` ganhou `tem_wifi`/`rede_ligar`/`rede_quadros_enviados`/
  `rede_receber_quadro`; o ESP32 usa o modo relé do esp32sim, com o MAC do Mapa no eFuse; a
  sessão troca quadros a cada 1 ms emulado.
- **Testado com firmware real** (`wifi-apsta` do esp32sim): o ESP32 associa, faz DHCP, recebe o
  IP do Mapa e pinga o roteador; o PC virtual abre TCP para ele.
- **Modo Simulação** (D14, `rede/src/simulacao.rs`): o switch retém os quadros do filtro, o
  passo entrega o mais antigo; o servidor pausa as sessões ao ligar e retoma ao desligar.
- Roteador parou de responder ARP pelos vizinhos (proxy ARP), com teste de regressão.
- Servidor: ações `rede_estado`, `rede_wifi`, `rede_publicar` (Publicada: porta do PC para o
  dispositivo), `eventos`, `simulacao`; mensagem WS `rede` a cada 100 ms. **MCP: 42 ferramentas**
  (5 novas) [O9].
- Interface (`app/ui/simulacao.js`): botão Simulação, painel de eventos, Passo e 10 passos,
  filtro por protocolo, detalhe em JSON, links das portas publicadas, pacote animado no Mapa.
- Exemplos `exemplos/rede-wifi-apsta`, `exemplos/webserver`, `exemplos/mqtt`.

Falta:

- ~~**Interface** não desenha a execução; Mapa/Simulação não consomem os eventos da `rede`~~ —
  feito na integração 3 (`9630934`, `c6b65a9`).
- ~~`rede` não está ligado à `execucao` nem ao MCP~~ — ligado em `c6b65a9`. As 5 ações de rede
  ainda **não são variantes de `Comando`**: não entram no desfazer nem no arquivo (SSID, senha e
  publicações só na memória).
- Os sketches `exemplos/webserver` e `exemplos/mqtt` não foram compilados nem rodados (HTTP e
  MQTT só com serviços virtuais). ESP-NOW com firmware real depende do esp32sim emitir o quadro
  de ação. NAT para a internet a partir do ESP32 real e alcance `lan` (`0.0.0.0`) não testados.
- Uma rede por roteador, sem roteamento entre roteadores; `ponte` vira NAT; troca de SSID só vale
  depois de carregar/reiniciar; na Simulação, `executar` solta o relógio daquele dispositivo.
  Marcas de tempo dos eventos misturam o relógio do ESP32 e o da rede. O filtro de ARP do
  roteador supõe /24. O painel de eventos fica no topo da lateral, acima das abas
  Código/Peça/Atividade.
- **Não verificado**: ponte com placa real (só compila; precisa de admin/Npcap) e MAC-NAT do
  Wi-Fi; publicar em `0.0.0.0` (teste `#[ignore]`); `rede` no Linux (só `cargo check`); NAT para a
  internet pública; 20/100 dispositivos; ping para fora e RST tardio de NAT.
- Faltam mDNS, ~~perda/latência/jitter por porta~~ e ~~pcap~~ (feitos na integração 3), IPv6, detecção de rede pública, 802.1X,
  binário auxiliar com `setcap`; serial externa (pty/RFC2217); clonar/gravar em lote, roteiros de
  cenário, regimes sincronizado/tempo real; exemplos WebServer/MQTT/HTTPS/NTP.
- ESP32: a direção do pino é inferida pelos eventos (falta `Esp32::gpio_estado` em `mcu-esp32`);
  pino escrito e depois lido (DHT22, I2C por software) fica preso como saída, então DHT22 só foi
  testado com chip de mentira. I2C/SPI de hardware do ESP32 e TWI/SPI do AVR não saem nos pinos
  (SSD1306 só por bit-bang, testado com roteiro). ~~ESP32-S3 não ligado ao laboratório~~ — entrou
  no catálogo na integração 3 (`7f115a0`).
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

- ~~`pecas` não está ligado ao núcleo~~ — ligado em 03/12/2026 (`81ef4ea`) pela `Bancada` do crate `execucao`; ~~sem interface~~ desenhadas ao vivo desde a integração 3 (`9630934`). Tempos do datasheet, sem conferência com hardware; com firmware real só ESP32/AVR/Pico piscando LED e botão (DHT22 e SSD1306 por roteiro). As divergências de catálogo foram resolvidas: relé com 6 pinos, peças que faltavam entraram, `endereco` em texto e buzzer `tipo` são traduzidos na bancada.
- Peças: UART e 1-Wire genéricos, rolagem por hardware do SSD1306, busy flag do HD44780, SD em SDIO; peças declarativas (JSON/SVG) e editor de pinos; L298N, motor DC, motor de passo, touch; BLE e rádio.
- Importadores: Velxio (sem formato público documentado), ESP-IDF, KiCad e EasyEDA como origem; guardar o código dos sketches no projeto; trocar os arquivos de teste de Fritzing e SimulIDE por arquivos reais com licença livre. ~~Fritzing e SimulIDE só criam DevKit V1~~ — escolhem Uno/Mega/Pico/S3/C3/C6 pelo nome (integração 3; Arduino do núcleo do Fritzing vem sem pinos). ~~Botão Importar/Exportar na interface~~ — feito na integração 3 (`9630934`).

## Fase 5 — Família ESP32 e desempenho

- ESP32-S3, C3, C6 com suas DevKits (a base já emula; é adaptador + desenho da placa).
- **JIT x86_64** contribuído ao esp32sim (D16) [O1].
- Laboratório no servidor (sem tela) com a interface conectando por rede [O18].
- Gravar e reproduzir sessão [O5]; modo aula com correção automática [O8].
- Hotspot real (experimental) [O13].

**Estado (03/12/2026) — integração 3: família ESP32, parcial (merge `7f115a0`, commit `823801b`,
ramo `fase/f5-familia-esp32`).**

Pronto:

- **ESP32-S3** completo no `mcu-esp32` e no laboratório: pânico do boot direto corrigido
  (área de salvamento abaixo da pilha + `RTC_CNTL_STORE4`, remendo em `Esp32::boot_direto` até
  o PR no esp32sim, D2); placa do esp32sim `none`.
- **ESP32-C3 e C6** (RISC-V, crates `esp32c3`/`esp32c6`/`riscv-rv32` do esp32sim, mesmo commit):
  ROMs com SHA-256 fixo, placas `c3-devkitm-1` (4 MB) e `c6-devkitc-1` (8 MB), relógio/núcleos/
  UARTs por chip; `emulador-mcu rodar --chip esp32c3|esp32c6` com bootloader + partições.
- Catálogo: `esp32-s3-devkitc-1`, `esp32-c3-devkitm-1`, `esp32-c6-devkitc-1` com a pinagem real
  dos conectores J1/J3; `DetalhesPlaca` (LED/RGB, BOOT, console, I2C padrão, só entrada, ADC2,
  strapping, reservados) no JSON do catálogo; apelidos de pino (`4`, `IO4`, `TX`, `LED`, `BOOT`…).
- Avisos elétricos por chip (strapping, só entrada, ADC2, I2C do SSD1306, pino reservado).
- Bancada desenha as DevKits novas a partir do catálogo (módulo, nome, LED RGB, BOOT); DevKit
  V1, Uno e Pico mantêm o desenho próprio (junção feita na integração).
- Testes de ouro: `hello_world_s3` (igual byte a byte ao do esp32sim), `hello_world_s3_boot_direto`,
  `hello_world_c3`, `hello_world_c6`.

Falta:

- ~~**C3 e C6 no laboratório**~~ — feito na integração 3 (rumo à v1.0): `criar_chip` aceita
  `esp32c3`/`esp32c6`, ADC por chip em `adc_do_pino`, FQBN por chip no `compilar` (antes S3/C3/C6
  compilavam com o FQBN do clássico); testes `esp32c3/c6_hello_world_roda_no_laboratorio`.
- RISC-V sem ELF e sem boot direto no app (esp32sim marca C3/C6 como *draft*); em debug rodam a
  ~0,1× do tempo real.
- ~~LED RGB (WS2812) das DevKits é desenhado mas não acende~~ — acende pelos quadros do RMT
  (integração 3): o modelo de placa `PlacaRmt` (`mcus/esp32/src/rmt.rs`) guarda o quadro que o
  esp32sim decodifica e a bancada pinta o LED da placa e as NeoPixels com o DIN no mesmo pino.
  WS2812 feito com `digitalWrite` (bit-bang) no S3/C3/C6 ainda não, nem RMT no ESP32 clássico.
  Strapping do S3 sem o GPIO3 (JTAG).
- PR no esp32sim (boot_core + STORE4) e depois tirar o remendo. Licença dos hellos S3/C3/C6
  suposta igual à do clássico (o esp32sim não publica NOTICE deles).
- ~~gravar/reproduzir sessão, modo aula~~ — no servidor, no MCP e na interface (integração 3).
- JIT x86_64, laboratório no servidor, hotspot.

**Marco v1.0:** fases 1–5 completas, auditoria de segurança feita, instaladores assinados (L9),
Windows e Linux com os mesmos testes passando.

**v1.0.0 publicada em 03/12/2026** (pedido R23 do [00](00-fonte-da-verdade.md)): auditorias run-1 e
run-2 feitas e corrigidas; CI verde em Windows, Linux x86_64 e arm64 (739 testes); instaladores
`.msi`, `-setup.exe`, AppImage, `.deb` e `.rpm` gerados pelo `release.yml`. Desvios aceitos pelo dono:
instaladores **sem assinatura** (L9 segue aberta); exemplos de rede com firmware real (núcleo ESP32
do arduino-cli, WiFiClient, webserver, mqtt) e a ponte em hardware ficam para depois; JIT x86_64 só
planejado; ESP8266 e Pico W fora (fases 6–8). **O que falta e como retomar numa sessão nova:
[progresso/pos-v1.md](progresso/pos-v1.md).**

## Auditoria de segurança ✅ *03/12/2026* (merge `d776ee3`, commits `e1e1d0e` e `9dd3dcf`)

`security-audit` (Cloudflare, perfil quick) sobre `6b037e3`; resultado em
[seguranca/auditoria-03-12-2026.md](seguranca/auditoria-03-12-2026.md), rodada fora do repo em
`~/security-audit-skill/emulador-microcontrolador/run-1`.

Pronto:

- **EMU-SA-01 (alta), corrigido:** o firmware abria `10.0.N.2:<porta do app>`, o NAT levava ao
  `127.0.0.1` do PC e a API aceitava (gravava arquivo em qualquer caminho). Agora o `destino_real`
  do NAT (`rede/src/gateway.rs`) recusa `127.x` e as portas bloqueadas; `App::novo` bloqueia a
  própria porta. Teste de ataque em `servidor/testes/seguranca_rede.rs`.
- **EMU-SA-03 (baixa), corrigido:** teto de 256 remetentes por porta UDP publicada.
- Npcap carregado só de `%SystemRoot%\System32` (feature `ponte`).
- **EMU-SA-02 (média), corrigido em 03/12/2026 (ramo `fase/seguranca`):** segredo por sessão
  (`?chave=` → cookie `HttpOnly; SameSite=Strict`; `/api/*` e `/ws` com cookie ou Bearer; MCP
  Remoto lê o segredo de arquivo só do usuário). Resolve também o resíduo do EMU-SA-01.
- **EMU-SA-04, corrigido em 03/12/2026:** esboço do editor na pasta privada do usuário (0700,
  sem link simbólico, dono conferido), não mais em `/tmp`.

Falta:

- Rodar os testes só de Linux do `servidor` (pasta 0700, link simbólico) num Linux de verdade.
- Adiados: bloqueio da Publicada em rede pública (prometido no [12](12-rede.md), não está no
  código); limites de corpo/WebSocket do axum; injeção de prompt indireta pela serial no MCP.
- Perfil quick: núcleos de CPU, peças, solver e laboratório não auditados; verificação não
  independente (um agente só).

## Auditoria de segurança (run-2) ✅ *03/12/2026*

`security-audit` quick sobre `daa9dfe` (antes do release da v1.0); resultado em
[seguranca/auditoria-run-2-03-12-2026.md](seguranca/auditoria-run-2-03-12-2026.md). Seis achados
baixos (EMU-SA-05 a 10: publicação que sobrevivia à troca de laboratório, zip sem orçamento, tempo de
gravação/roteiro sem teto, busca exponencial do roteiro, fila de atraso e servidores virtuais sem teto)
corrigidos com teste. Precisam validar com duas contas: EMU-SA-11 (compilação no `/tmp`, já corrigida) e
EMU-SA-12 (MCP Remoto sem prova do servidor; corrigido com desafio HMAC em `/api/prova`).

## Docs, exemplos e site ✅ *03/12/2026* (merge `c394d2b`, commit `7124bc0`)

README, [05](05-telas-e-fluxo.md) e [14](14-mcp-e-agente.md) alinhados ao código; R22 no
[00](00-fonte-da-verdade.md); exemplo novo `exemplos/uno-pisca-servo` (Uno, LED no D13 + servo no
D9; compilado e rodado pela CLI e pelo MCP); site com 4 telas novas tiradas com o Obscura do app
rodando (`bancada-uno`, `simulacao-dhcp`, `logica-uno`, `esp32-serial`), sem imagem quebrada em
1366 px e 390 px. Roteiros em `docs/progresso/docs-site/`.

Falta: downloads do site e do README ainda na `v0.1.0` (nova versão depende de tag); site não
visto num navegador real nem publicado; tema escuro do site não conferido.

## Integração final ✅ *03/12/2026*

Ramos `fase/auditoria` (`d776ee3`) e `fase/docs-site` (`c394d2b`) na `main`. Verificação:
`cargo fmt --check`, `clippy --workspace --all-targets -D warnings` e `cargo test --workspace`
limpos (Windows). Roteiro MCP de exemplo (`docs/progresso/integracao-final/roteiro-mcp.mjs`):
`emulador-mcu mcp --porta 4950` sobe o app, 42 ferramentas listadas, ESP32 DevKit V1 + resistor +
LED no GPIO2 montados pelo MCP, `firmware_carregar` (hello-classico), `executar`,
`serial_esperar("Hello world!")`, `pausar`; o Obscura (porta 9950) acompanhou a página e viu os 3
fios e "Hello world!" no painel Serial, sem erro no console — 13/13 ok.

Pendente, por fase (detalhes nas seções acima; revisto em 03/12/2026 no fim da integração 3):

- **Fase 1:** teste de ouro WiFiClient (precisa do núcleo esp32 do arduino-cli, > 1 GB). ~~CI no
  GitHub~~ (verde nos 6 jobs), ~~Linux sem medição~~, ~~UART1/2~~, ~~ocioso < 1 %~~ (0,43–0,65 %).
- **Fase 2:** instaladores assinados (L9: certificado de assinatura do dono) e build do Tauri no
  release (pesado, só com ok); compilar para ESP32/Pico não verificado (núcleos não baixados);
  importar ESP-IDF e Rust. ~~`.zip`~~, ~~tema escuro~~, ~~PNG/SVG e lista de materiais~~.
- **Fase 3:** ~~ações de rede fora do `Comando`~~ (`rede_wifi` virou comando do laboratório;
  `rede_publicar` fica fora do arquivo de propósito); exemplos `webserver` e
  `mqtt` nunca compilados (mesmo núcleo esp32); ESP-NOW e NAT para a internet com firmware real;
  ponte real (Npcap/raw socket, precisa de verificação em hardware); mDNS, ~~pcap~~, ~~falhas~~
  (perda/latência/jitter/ligação caída; falta RSSI), serial
  externa; uma rede por roteador; 20/100 dispositivos medidos.
- **Fase 4:** Velxio (sem formato público), ESP-IDF, KiCad e EasyEDA como origem; Arduino do núcleo
  do Fritzing sem nomes de pino. ~~Importador recusa Uno/Pico/S3~~, ~~código do sketch no
  projeto~~, ~~L298N, motores, touch, UART/1-Wire, peças declarativas~~.
- **Fase 5:** PR no esp32sim (D2). ~~C3 e C6 no laboratório~~, ~~ADC por placa~~, ~~LED RGB~~.
- **Fases 6–8:** ESP8266 com SDK real; Pico W; JIT x86_64 (só o plano; o interpretador já passa as
  metas medidas, ver [13](13-laboratorio-e-desempenho.md)).
- **Segurança:** testes só de Linux do EMU-SA-04 e os adiados das auditorias (acima); ~~EMU-SA-12
  (desafio no MCP Remoto)~~. ~~Nova auditoria `quick` antes do release da v1.0~~ (run-2, 03/12/2026).

## Integração 2 ✅ *03/12/2026* (ramos parados por falta de disco)

A 2ª rodada de agentes parou quando o disco C: encheu (`target/` compartilhado com 22 GB). Depois
da limpeza, tudo foi integrado na `main` por um agente só, um ramo por vez, com `cargo` em 2 jobs,
sem incremental e com `debug = line-tables-only` (o `target/` ficou com ~1 GB):

| Ramo | Merge | O que entrou |
|---|---|---|
| `fase/f1-ci-real` | `e7ca368` (ff) | Rust fixo no CI (1.96.0) |
| `fase/f7-avr-mais` | `5fa7586` | SPI, TWI, watchdog, comparador, ATmega2560 ([f7-avr-mais](progresso/f7-avr-mais.md)) |
| `fase/f6-esp8266` | `c3e3dc7` | crate `mcu-esp8266`, `rodar --chip esp8266` ([f6-esp8266](progresso/f6-esp8266.md)) |
| `fase/f4-radio` | `b650bba` | crate `radio` (o "ar"), SX1276 e nRF24L01+, BLE por HCI ([f4-radio](progresso/f4-radio.md)) |
| `fase/f5-sessao-aula` | `ec7a3c8` | crate `sessao`: gravar/reproduzir e modo aula ([f5-sessao-aula](progresso/f5-sessao-aula.md)) |
| `fase/f4-pecas-mais` | merge seguinte | motores, passo, 7 segmentos, BME280, DS18B20, GPS, UART/1-Wire, peças declarativas ([f4-pecas-mais](progresso/f4-pecas-mais.md)) |
| `fase/f5-desempenho` | merge seguinte | salto do tempo ocioso do ESP32, plano do JIT x86_64 ([f5-desempenho](progresso/f5-desempenho.md)) |
| `fase/f8-rp2040-mais` | merge seguinte | PIO, DMA, PWM, ADC, I2C, SPI, RTC, 2 núcleos, ELF, bootrom B2, firmwares reais ([f8-rp2040-mais](progresso/f8-rp2040-mais.md)) |

Correções de clippy depois dos merges: `edba680`. Verificação: `cargo fmt --check`,
`clippy --workspace --all-targets -D warnings` e `cargo test --workspace` limpos no Windows
(618 testes antes do RP2040; RP2040 + `execucao` 76, firmware real 8/8 com a bootrom baixada).
No fim, com os rascunhos do AVR ativados e `EMU_EXIGIR_ARDUINO=1`: **691 testes, 0 falhas** (2
ignorados de propósito).

Fica de fora: **app desktop Tauri e instaladores** (`fase/f2-desktop`, build pesado, só com ok do
dono) e **JIT x86_64** (só o plano).

## Integração 3 — rumo à v1.0 *03/12/2026*

Pedido do dono: "preciso que implemente tudo até chegar na v1". Um agente só, sem paralelo.

- App desktop Tauri (`fase/f2-desktop`) integrado ao workspace (`app/desktop`, clippy limpo).
- Família ESP32 completa no laboratório (C3/C6), Mega no laboratório, ADC e FQBN por chip.
- 13 peças da fase 4 no catálogo do laboratório e na interface (L298N, motor DC, 28BYJ-48,
  A4988, touch, KY-040, teclado 4x4, 7 segmentos 1 e 4 dígitos, BME280, DS18B20, GPS, UART);
  teste que o catálogo do laboratório e o crate `pecas` têm os mesmos pinos.
- Modo aula e gravar/reproduzir sessão no servidor, MCP (6 ferramentas) e interface (aba Aula,
  Gravar/Reproduzir).
- LED RGB das DevKits S3/C3/C6 aceso pelos quadros WS2812 do RMT (e NeoPixel no mesmo pino).
- Tema escuro; exportar SVG/PNG da bancada e lista de materiais (.csv).
- Código do editor vai no arquivo do laboratório (`codigo_definir`, ferramenta MCP nova).
- Importar Wokwi, Arduino IDE e PlatformIO cria a placa do projeto (Uno/Nano, Mega, Pico, S3, C3,
  C6), não só o ESP32 DevKit V1.
- UART1–3 na aba Serial e em `serial_ler`/`serial_escrever` com `porta` (no ESP32, captura sob
  demanda pelo modelo de placa; L27 fechada) (`a97127c`).
- Projeto `.zip` (laboratório + código em `.ino` + LEIAME), em salvar/abrir, exportar e no
  desktop (`3b814c5`).
- Fritzing e SimulIDE escolhem a placa pelo nome (Uno/Nano/Mega/Pico/S3/C3/C6); corrigida a
  perda das ligações à placa no SimulIDE (`1a24afb`).
- Ocioso do ESP32 < 1 % confirmado no CI nas três plataformas (`14aee1c`).
- Roteiro do Obscura com 37 verificações, todas ok (o PNG fica de fora: o Obscura não desenha SVG
  em canvas).

## Fase 6 — ESP8266

`mcus/esp8266` (NodeMCU, Wemos D1 mini, ESP-01 com firmware AT) [B3] — depois da pesquisa L16.

**Estado (03/12/2026) — crate `mcu-esp8266` (integração 2, merge `c3e3dc7`).** Lx106 sobre o
esp32sim, UART0/1, GPIO0–16, FRC1/FRC2, SPI0 + flash, imagem `0xE9` e ELF, 55 funções da ROM em
Rust (sem ROM oficial: boot direto), placas NodeMCU, D1 mini e ESP-01, `emulador-mcu rodar --chip
esp8266`. Falta: firmware real do SDK NONOS/Arduino (agendador `ets_*`, timers, ISR) e Wi-Fi.
Detalhes em [f6-esp8266](progresso/f6-esp8266.md).

## Fase 7 — AVR (Arduino Uno/Nano/Mega)

Port do avr8js para Rust em `mcus/avr`; compilar com `arduino-cli` + `arduino:avr`.

**Estado (03/12/2026) — crate `mcu-avr` (merge `2d4ca31`, commit `0eec225`).** ATmega328P: CPU
completa, GPIO, Timer0/1/2 (normal, CTC, PWM), USART, ADC, EEPROM, interrupções e carregador de
HEX; 84 testes (ADD/ADC/SUB/SBC/CP/CPC/AND/OR/EOR em todos os 65.536 pares de operandos contra
fórmulas independentes, pisca PB5 com período exato em ciclos, USART a 9600 e 115200, Timer1 em
CTC, PWM de servo). Dois bugs achados e corrigidos (BCLR agia como BSET; TOV em modo normal).

Integração 2 (`5fa7586`): SPI e TWI mestres nos pinos, watchdog, comparador analógico, outras
frequências e **ATmega2560 (Mega)** com PC de 22 bits, portas A–L, USART0–3 e timers 3–5
([f7-avr-mais](progresso/f7-avr-mais.md)).

Os testes novos (25 de periféricos + 17 com HEX real do arduino-cli, inclusive Mega e 8/20 MHz)
rodam desde a integração 2. Integração 3: **Arduino Mega 2560 no laboratório** (`arduino-mega`,
70 pinos, apelidos SPI/I2C/RX1–3, A0–A15 = 54–69, desenho e exemplo no editor, FQBN
`arduino:avr:mega:cpu=atmega2560`). Falta: HEX real não comparado com o avr8js nem com hardware.

## Fase 8 — RP2040 (Pico / Pico W)

Port do rp2040js em `mcus/rp2040`.

**Estado (03/12/2026) — crate `mcu-rp2040` (merge `b5fe5a8`, commit `eb0da44`).** Cortex-M0+
(Thumb completo), NVIC/SysTick, SIO (divisor e interpoladores), GPIO, UART, TIMER, relógios/PLL,
watchdog; `.bin` e `.uf2`; boot sem bootrom (pula o boot2); 32 testes de ouro (pisca GPIO25 por
`.bin` e `.uf2`, UART "Ola", SysTick com WFI, alarme do TIMER).

Integração 2: segundo núcleo e FIFO, PIO, DMA, PWM, ADC, I2C, SPI, RTC, ELF, bootrom B2 baixada sob
demanda (SHA-256) e 5 firmwares reais em Rust (rp2040-hal) rodando, inclusive WS2812 por PIO e
dois núcleos pela ROM ([f8-rp2040-mais](progresso/f8-rp2040-mais.md)).

Falta: USB; firmware do SDK C; Pico W (CYW43/Wi-Fi). O adaptador para o trait `Microcontrolador` foi feito em
03/12/2026 (`81ef4ea`, `execucao/src/rp2040.rs`); tensão analógica de fora não é aceita.

~~Fase 9 — Navegador (WebAssembly)~~ — removida em 03/12/2026 (D18: sem WebAssembly, tudo local).

## Depois

STM32 (L7), depuração por GDB [F1], autocompletar com clangd [E5], hardware-in-the-loop [O10],
estimativa de consumo [O11], gravação de vídeo da bancada.
