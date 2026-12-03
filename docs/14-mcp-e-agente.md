# 14 — MCP: o agente de IA montando o laboratório ao vivo

Pedido de 03/12/2026 ([00](00-fonte-da-verdade.md), R19): *"implemente para ter MCP para
integrações com as IAs, aí pode fazer tudo o MCP … criar, editar, colocar, seria o agente
automatizado ali mexendo e criando o laboratório, precisa ser em tempo real, aparece o mouse do
agente ali e ele vai criando as coisas"*.

**Estado: implementado** (laboratório, rede, peças, fios, avisos, salvar/abrir, desfazer, cursor ao
vivo, importar, exportar e, desde a fase 3, **execução do firmware** no laboratório: ESP32,
ESP32-S3, Arduino Uno e Raspberry Pi Pico, com as peças reagindo aos pinos; a interface desenha a
execução e o agente aparece clicando nos botões dela; rede ligada à execução e modo Simulação).

## Como funciona

```
 IA (Claude Code, Codex, Cursor…) ──stdio/JSON-RPC──► emulador-mcu mcp
                                                          │ comando (mesmo formato da interface)
                                                          ▼
                       app (servidor local 127.0.0.1:4810) ── estado + histórico + arquivo
                                                          │ evento ao vivo (WebSocket)
                                                          ▼
                       interface: leva o cursor "Agente" até o alvo, clica, a peça aparece /
                       o fio é desenhado seguindo o cursor ──► ack ──► a ferramenta responde
```

- **Um só caminho de comandos.** O que o usuário faz com o mouse e o que o agente faz pelo MCP são
  os mesmos comandos (`laboratorio/src/comandos.rs`). Não existe recurso "só da IA" nem "só da tela".
- **Tempo real de verdade.** Quando o agente age e há uma tela aberta, o servidor **espera a
  animação terminar** (ack da interface, no máximo 20 s) antes de responder à ferramenta. O agente
  anda no ritmo que o usuário consegue acompanhar. Sem tela aberta, não espera.
- **Velocidade do agente** na barra: lento, normal, rápido ou instantâneo.
- **Seguir o agente** (ligado por padrão): a tela muda sozinha para o Mapa ou para a bancada onde o
  agente está trabalhando.
- **Narração:** a ferramenta `dizer` mostra um balão junto ao cursor.
- **Atividade:** painel com o que cada um fez (selo **IA** ou **Você**). Tudo pode ser desfeito
  (Ctrl+Z ou ferramenta `desfazer`), inclusive o que o agente fez.

## Ligar na sua IA

O executável é o mesmo do app. O modo `mcp` usa o app que já estiver aberto (`emulador-mcu
abrir`). Se nenhum estiver aberto, ele abre um e mostra a interface no navegador local.

**Claude Code** (Windows, no PowerShell):

```powershell
claude mcp add emulador -- C:\caminho\emulador-mcu.exe mcp
```

**Claude Code no WSL** usando o executável do Windows:

```bash
claude mcp add emulador -- /mnt/c/caminho/emulador-mcu.exe mcp
```

**Linux:** `claude mcp add emulador -- ~/.local/bin/emulador-mcu mcp`

**Codex** (`~/.codex/config.toml`):

```toml
[mcp_servers.emulador]
command = "C:\\caminho\\emulador-mcu.exe"
args = ["mcp"]
```

**Outros clientes** (Cursor, Claude Desktop, VS Code): servidor stdio com comando
`emulador-mcu` e argumento `mcp`.

Opções: `--porta 4810` (porta do app), `--sem-navegador`, `--arquivo lab.json`.

Se o app já está aberto (`emulador-mcu abrir`), o `mcp` vira **MCP Remoto**: manda cada comando
por HTTP ao app, com o segredo da sessão lido do arquivo do usuário (ver [Segurança](#segurança)).
O processo do `mcp` tem de rodar com o mesmo usuário do app.

## Ferramentas (42)

| Grupo | Ferramenta | O que faz |
|---|---|---|
| Ver | `laboratorio_estado` | tudo: dispositivos (IP, MAC, modo de rede), peças, fios, links, avisos |
| | `catalogo` | tipos de dispositivos e peças, pinos, furos, formato dos pontos, coordenadas, cores |
| | `circuito_verificar` | avisos elétricos de um dispositivo ou de todos |
| Laboratório | `laboratorio_novo`, `laboratorio_renomear`, `laboratorio_salvar`, `laboratorio_abrir`, `desfazer` | arquivo `.json` ou projeto `.zip` (pela extensão); depois de salvo, toda mudança é gravada sozinha no mesmo formato |
| Importar | `laboratorio_importar` | projeto do Wokwi, Fritzing, SimulIDE, Arduino IDE ou PlatformIO vira um microcontrolador **novo** da placa do projeto (ver abaixo) |
| Exportar | `laboratorio_exportar` | a bancada de um ESP32 como `diagram.json` do Wokwi ou netlist `.net` do KiCad, ou o laboratório inteiro como projeto `.zip`; não altera o laboratório |
| Mapa | `dispositivo_adicionar`, `dispositivo_editar`, `dispositivo_remover`, `dispositivo_clonar` | ESP32 (DevKit V1, S3, C3, C6), Arduino Uno e Mega, Raspberry Pi Pico, roteador, switch, broker MQTT, servidor HTTP, PC, celular, nuvens; clonar N com MAC/IP próprios |
| Rede | `rede_conectar`, `rede_desconectar`, `rede_configurar` | Wi-Fi/cabo; DHCP por roteador (10.0.2.x, 10.0.3.x…); switch transparente; IP fixo; modo isolada/nat/publicada/ponte |
| Rede viva | `rede_estado`, `rede_wifi`, `rede_publicar`, `rede_captura`, `eventos`, `simulacao` | rede ligada à execução: membros e IPs, SSID/senha do roteador, porta do PC para um dispositivo, captura `.pcap` (Wireshark), eventos de pacote, modo Simulação (ver "Rede e Simulação") |
| Aula e sessão | `aula_abrir`, `aula_corrigir`, `aula_fechar`, `sessao_gravar`, `sessao_parar`, `sessao_reproduzir` | roteiro de aula com nota 0–100; gravar e reproduzir sessão no relógio emulado (ver "Aula e sessão") |
| Bancada | `peca_adicionar`, `peca_editar`, `peca_remover` | 31 peças (motores, passo, A4988, encoder, teclado 4x4, 7 segmentos, BME280, DS18B20, GPS, UART…); **encaixe** nos furos da protoboard (`{"A":"e12","K":"e13"}`) ou solta |
| | `fio_ligar`, `fio_remover` | `placa:<pino>` (aceita `D2`, `GPIO2`, `VP`, `TX0`…), `protoboard:<furo>` (`a12`, `t-5`, `b+30`), `<peça>:<pino>` |
| Tela | `vista_mostrar`, `dizer` | levar o usuário a uma vista; narrar |
| Firmware | `firmware_carregar`, `compilar`, `codigo_definir` | gravar um firmware no microcontrolador; compilar um sketch (e gravar) — ver "Executar"; guardar o código do editor no arquivo do laboratório (campo `codigo` do dispositivo, até 1 MB; vazio apaga) |
| Execução | `executar`, `pausar`, `reiniciar` | relógio emulado do microcontrolador |
| Serial | `serial_ler`, `serial_escrever`, `serial_esperar` | UART0 do firmware; `serial_ler`/`serial_escrever` também UART1–3 com `porta` |
| Pinos e peças | `pino_ler`, `pino_definir`, `peca_ajustar`, `tela_capturar`, `execucao_estado` | olhar e mexer no circuito rodando |

Erros voltam com `isError: true` e uma mensagem que diz o que é válido (ex.: *"a placa não tem o
pino 'GPIO99' (veja catalogo → placa_esp32_devkit_v1)"*), para o agente se corrigir sozinho.

## Executar (fase 3)

Cada microcontrolador do laboratório (`esp32-devkit-v1`, `esp32-s3-devkitc-1`, `arduino-uno`,
`raspberry-pi-pico`) roda
numa **thread própria**, com o relógio emulado (D13). Os pinos da placa ligam à bancada pela
netlist do laboratório: o solver (`eletrica`) resolve LED, resistor, botão (com rebote),
potenciômetro, LDR e NTC; as peças com protocolo (DHT22, SSD1306, LCD I2C, HC-SR04, relé, servo,
buzzer, NeoPixel, MPU6050, microSD) são os modelos do crate `pecas`, ligados aos mesmos nós.

Fluxo do agente:

1. `dispositivo_adicionar` (`arduino-uno`), `peca_adicionar`, `fio_ligar` (`placa:D13` → resistor →
   LED → `placa:GND`).
2. `firmware_carregar` (ou `compilar` com `dispositivo`): o chip fica **pausado**.
3. `executar` (`velocidade` 1 = tempo real, 0 = o mais rápido; `por_segundos` + `esperar` anda um
   trecho e só responde no fim).
4. `serial_esperar("Hello world!")`, `pino_ler`, `execucao_estado` (LED aceso, display, DHT22).
5. `peca_ajustar` muda o mundo: temperatura do DHT22, `pressionado` do botão, posição do
   potenciômetro. `pino_definir` força um nível ou uma tensão (ADC) num pino de entrada.

| Ferramenta | Argumentos | Resposta |
|---|---|---|
| `firmware_carregar` | `dispositivo`, `caminho` (arquivo ou pasta de build), `base64`, `bootloader`+`particoes` (ESP32), `nome` | estado da execução (`pausado`) |
| `compilar` | `pasta` **ou** `codigo` (texto do `.ino`), `fqbn`, `dispositivo`, `nucleo_versao`, `bibliotecas`, `sem_baixar` | `sucesso`, `saida`, `artefatos`, `uso`; com `dispositivo` também grava o firmware. `codigo` é gravado em `<temp>/emulador-mcu/esbocos/esboco_<disp>/` (nome saneado, até 1 MB); sem `pasta` nem `codigo` é erro |
| `executar` | `dispositivo`, `velocidade`, `por_segundos`, `esperar` | estado da execução |
| `pausar`, `reiniciar` | `dispositivo` | estado; `reiniciar` deixa pausado |
| `serial_ler` | `dispositivo`, `tudo`, `desde`, `porta` | `{texto}` desde a última leitura (até 1 MB guardado); com `desde` (posição em bytes) lê dali **sem mexer no cursor** da última leitura e devolve também `fim` (a interface usa isto para não roubar a leitura do agente). `porta` 1–3: UART1–3 (Serial1/2/3), registradas a partir da primeira leitura de cada uma (até 256 KiB), resposta com `fim` e `porta`; porta que o chip não tem dá erro |
| `serial_escrever` | `dispositivo`, `texto`, `porta` | `{bytes}` |
| `serial_esperar` | `dispositivo`, `texto`, `timeout` (s, padrão 10) | `{encontrado, texto}`; erro com a serial recente se vencer o prazo, se pausar ou se o chip parar |
| `pino_ler` | `dispositivo`, `pino` | `{nivel, tensao_v, modo}` como o circuito resolveu |
| `pino_definir` | `dispositivo`, `pino`, `nivel` (1/0/`"solto"`) ou `milivolts` | `{mensagem}` |
| `peca_ajustar` | `peca`, `propriedade`, `valor` | `{mensagem}`; sem firmware rodando vira `peca_editar` |
| `tela_capturar` | `dispositivo`, `peca`, `formato` (`texto`, `png`, `bits`) | SSD1306: arte ASCII, PNG ou framebuffer em base64; LCD: texto |
| `execucao_estado` | `dispositivo` | estado de um ou de todos |

Sem `dispositivo`, vale o único microcontrolador do laboratório (ou o único com firmware). Com
vários, o erro lista os ids.

### Firmware aceito

| Placa | Arquivo | Pasta de build |
|---|---|---|
| ESP32 | `.bin` (imagem inteira ou app), `.elf`; com `bootloader`+`particoes`, o `caminho` é o app | `*.merged.bin`, ou `bootloader.bin` + `partitions.bin` + app, ou `.elf` |
| Arduino Uno | `.hex` (Intel HEX) ou `.bin` | `.hex` (o `with_bootloader` é ignorado) |
| Raspberry Pi Pico | `.uf2` ou `.bin` | `.uf2` ou `.bin` |

O ESP32 precisa da ROM de máscara (D10): o app procura na pasta de dados e baixa se faltar.
ESP32-S3 aceita os mesmos formatos (boot direto no app incluso). As placas `esp32-c3-devkitm-1` e
`esp32-c6-devkitc-1` já entram no Mapa e na bancada, com pinagem e avisos, mas **ainda não rodam
firmware no laboratório** (`execucao/src/firmware.rs` só cria `esp32`/`esp32s3`; a CLI `rodar
--chip esp32c3|esp32c6` roda).

### Estado da execução (`execucao_estado` e mensagem `execucao`)

```json
{
  "dispositivo": "arduino-1", "estado": "rodando", "tempo_s": 1.25, "velocidade": 1.0,
  "familia": "avr", "chip": "atmega328p",
  "firmware": { "nome": "pisca.hex", "bytes": 32, "formato": "App" },
  "serial_bytes": 0,
  "pinos":  { "D13": { "nivel": 1, "tensao_v": 4.93, "modo": "saida" } },
  "pecas":  { "led-1": { "aceso": true, "brilho": 0.8, "corrente_ma": 14.0 },
              "dht22-1": { "energizada": true, "propriedades": { "temperatura": 24.0, "umidade": 55.0 } },
              "ssd1306-1": { "energizada": true, "largura": 128, "altura": 64, "bits_base64": "…" } },
  "avisos_eletricos": []
}
```

`estado` é `pausado`, `rodando` ou `parado` (com `parada` dizendo o motivo). `modo` do pino:
`saida`, `entrada`, `entrada_pull_up`, `entrada_pull_down`.

### WebSocket

Além de `estado` e `evento`, o servidor manda, a cada mudança (no máximo 10 por segundo e por
dispositivo):

```json
{ "tipo": "execucao", "dispositivo": "arduino-1", "execucao": { …estado acima… } }
```

O estado inicial (`{"tipo":"estado"}`) e o resultado de `laboratorio_estado` trazem a chave
`execucao` com o estado de cada dispositivo que tem firmware. Mexer no laboratório (peça, fio…)
com o firmware rodando refaz a netlist sem reiniciar o chip; remover o dispositivo encerra a
execução dele. A interface desenha esse estado (`app/ui/execucao.js`, ver [05](05-telas-e-fluxo.md)).

As ações de execução que mudam algo (`firmware_carregar`, `compilar`, `executar`, `pausar`,
`reiniciar`, `serial_escrever`, `pino_definir`, `peca_ajustar`) também geram a mensagem `evento`,
como as de montagem: o agente espera o `ack` da animação. O `foco` vai para a bancada do
dispositivo e traz `alvo`:

| `foco.alvo.tipo` | `id` | A interface |
|---|---|---|
| `controle` | nome da ação (`executar`, `pausar`…; `serial_escrever` aponta o campo da serial) | o cursor do agente vai até o botão da barra e clica |
| `peca` | id da peça (`peca_ajustar`) | aponta a peça |
| `pino` | nome do pino (`pino_definir`) | aponta o pino da placa |

Leituras (`serial_ler`, `pino_ler`, `execucao_estado`…) não geram evento.

### Limites conhecidos

- **ESP32: direção do pino é inferida.** O crate do chip não expõe o registro de direção; um pino
  que o firmware escreve vira "saída" até o reset. Um pino que o firmware escreve e depois **lê**
  (linha do DHT22, I2C por software) fica preso como saída. Falta `Esp32::gpio_estado` em
  `mcu-esp32`.
- **I2C/SPI do hardware do ESP32** não saem dos pinos (o chip não os expõe); DHT22 e SSD1306 por
  software só no AVR e no RP2040. O AVR emulado ainda não tem TWI/SPI.
- A serial registrada é só a UART0. O Uno não tem ADC com leitura de volta; o RP2040 não aceita
  tensão analógica de fora (`pino_definir` com `milivolts` devolve erro).
- A fatia de emulação é de 500 µs (2 µs perto de peça com protocolo): um evento de pino chega à
  bancada com até esse atraso.

## Rede e Simulação (fase 3, f3-simulacao)

Cada roteador Wi-Fi do Mapa vira uma rede do crate `rede`. Entram nela os dispositivos com IP
na sub-rede do roteador. O ESP32 com firmware liga o rádio a essa rede: pega IP por DHCP (o IP
do Mapa fica reservado para o MAC do Mapa) e troca quadros com os outros membros. Broker MQTT,
servidor HTTP, PC virtual e celular entram como serviços e estações virtuais.

| Ferramenta | Argumentos | Resposta |
|---|---|---|
| `rede_estado` | — | `redes` (roteador, modo, tempo, membros com `ip_concedido`), `publicacoes` (com `url`), `simulacao` |
| `rede_wifi` | `roteador`, `ssid`, `senha` (vazia ou `null` = aberta; ausente = mantém; WPA2 com 8 a 63 caracteres) | vale para o ESP32 que carregar ou reiniciar depois. É **comando do laboratório** desde 03/12/2026: fica no arquivo (`rede.wifi` do roteador, senha em texto: é só da rede emulada), entra no desfazer e move o cursor do agente até o roteador. `rede_publicar` continua fora do arquivo de propósito (abrir um projeto não abre porta no PC) |
| `rede_publicar` | `dispositivo`, `porta` (80), `porta_pc` (0 = livre), `protocolo` (`tcp`/`udp`), `alcance` (`local`/`lan`), `remover` | `{porta_pc, url}`; `lan` só no modo Publicada |
| `rede_falha` | `dispositivo`, `perda_pct` (0–100), `latencia_ms`, `variacao_ms` (0–10000), `desligada` (ligação caída: nada passa nos dois sentidos); ausente = mantém; tudo zero/false tira | perda e atraso no que o dispositivo manda (ESP32, PC virtual, celular, broker, servidor HTTP); comando do laboratório (desfaz e salva); perdido aparece como "(perdido)" em `eventos` |
| `rede_captura` | `ligar` (true = começa do zero; false = para e guarda), `exportar` (devolve `base64`), `caminho` (grava `.pcap`; pasta → `rede.pcap`) | `{ligada, quadros, bytes, descartados}`; quadros Ethernet de todas as redes em ordem de tempo, até 32 MiB; abre no Wireshark. Não vai para o arquivo do laboratório |
| `eventos` | `desde`, `limite` (1–1000, padrão 100), `protocolos`, `dispositivo` | `{eventos, ultimo_id, total, descartados, simulacao}`; passe `ultimo_id` como `desde` na próxima chamada |
| `simulacao` | `ligar` (true/false), `protocolos` (filtro), `passos` (1–100), `ate_ms` (padrão 2000, máx. 60000) | `{ativa, filtro, retidos, entregues, passos}` |

Modo Simulação (D14, estilo Packet Tracer):

1. `simulacao` com `ligar: true` pausa os microcontroladores que estavam rodando (relógio
   parado). Quadros dos protocolos do filtro ficam **retidos** no switch; os outros passam.
2. `simulacao` com `passos: N` anda o tempo em janelas de 1 ms emulado até haver um quadro
   retido (ou vencer `ate_ms`) e entrega o mais antigo. A resposta do outro lado fica retida
   também, e assim por diante.
3. `simulacao` com `ligar: false` entrega o que estava retido e volta a rodar quem foi pausado.

Nomes de protocolo aceitos: `arp`, `dhcp`, `dns`, `icmp` (ou `ping`), `udp`, `tcp`, `http`,
`mqtt`, `espnow`, `outro`.

WebSocket: a cada 100 ms com novidade, `{"tipo":"rede","eventos":[…],"simulacao":{…}}` (até
200 eventos por mensagem). O estado inicial e `laboratorio_estado` trazem a chave `rede`.

Interface: botão **Simulação** na barra (`app/ui/simulacao.js`). O painel lateral lista os
eventos (ao vivo ou da simulação), tem **Passo**, **10 passos**, filtro por protocolo,
detalhe em JSON ao clicar e os links das portas publicadas. O passo anima o pacote no Mapa.

Limites:

- Estas ações ainda não são variantes de `laboratorio::Comando` (o servidor as trata antes).
  Por isso não entram em `desfazer` nem no arquivo do laboratório: SSID, senha e portas
  publicadas ficam só na memória.
- Uma rede por roteador; não há roteamento entre roteadores. Modo `ponte` vira NAT.
- O relógio da rede é o maior tempo emulado entre os dispositivos dela; sem firmware rodando,
  ele anda pelo relógio do PC.
- ESP-NOW de firmware real ainda não sai do esp32sim (falta o quadro de ação); o ESP-NOW da
  rede funciona entre estações virtuais.
- Na Simulação, `executar` continua permitido e solta o relógio do dispositivo.

## Aula e sessão (fase 5, `servidor/src/aula.rs` sobre o crate `sessao`)

| Ferramenta | Argumentos | Devolve |
|---|---|---|
| `aula_abrir` | `caminho` (roteiro.json) **ou** `roteiro` (objeto ou texto) | `titulo`, `enunciado`, `placa`, `duracao_s`, `checagens` (`id`, `descricao`, `peso`) |
| `aula_corrigir` | `firmware` (opcional, como no `firmware_carregar`) | `Relatorio`: `aprovado`, `nota` (0–100), `itens` (`ok` + `detalhe`), `avisos`, `texto` |
| `aula_fechar` | — | — |
| `sessao_gravar` | — | `{gravando: true}` |
| `sessao_parar` | `nome` (padrão: nome do laboratório) | `caminho`, `comandos`, `eventos`, `fim_s` |
| `sessao_reproduzir` | `caminho` (arquivo ou nome salvo) | `igual`, `divergencia`, `eventos`, `serial` |

- `aula_corrigir` sem `firmware` usa o último `firmware_carregar` do dispositivo da aula. Sem
  nenhum, só a montagem é conferida e o relatório avisa. Com firmware, roda `duracao_s` num
  relógio emulado próprio (não mexe na execução da tela): a nota é a mesma em qualquer PC.
- A gravação anota cada comando que muda algo com o tempo emulado da execução. Leituras
  (`serial_ler`, `pino_ler`, `estado`…) e ações de rede ficam de fora (o `Ensaio` não tem rede).
- `sessao_parar` refaz a sessão no relógio emulado antes de salvar: a reprodução dá igual por
  construção. Arquivo em `<pasta privada do usuário>/sessoes/<nome>.sessao.json` (nome só com
  letras, números, `-` e `_`). Roteiro e sessão aceitos até 8 MiB.
- Na interface: aba lateral **Aula** (Abrir aula…, Corrigir, Fechar; enunciado e lista de
  checagens com ✓/✗ e o motivo) e botões **Gravar**/**Reproduzir…** na barra de execução.

## Importar (`laboratorio_importar`, D19)

Argumentos: `formato` (`wokwi`, `fritzing`, `simulide`, `arduino`, `platformio` ou `auto`, padrão),
`caminho` (arquivo ou pasta) **ou** `conteudo` (texto do arquivo principal). Código em `importar/`.
Com `auto`: pasta com `diagram.json` = Wokwi, com `platformio.ini` = PlatformIO, com `.ino` =
Arduino; arquivo pela extensão (`.json`, `.fzz`/`.fz`, `.sim1`/`.simu`, `.ino`/`sketch.yaml`,
`platformio.ini`); `conteudo` pelo começo do texto (`{` Wokwi, `<` Fritzing ou SimulIDE, `[`
PlatformIO; sketch só com `formato: arduino`).

- **Adiciona, não substitui.** Cria um microcontrolador novo (nome = pasta ou arquivo do projeto)
  com a bancada importada. A placa segue o projeto: ESP32 DevKit V1, ESP32-S3/C3/C6, Arduino
  Uno (Nano vira Uno), Mega ou Pi Pico (Pico W vira Pico); no Wokwi, `GND.1` = `GND`, `GND.2` =
  `GND2` (o N-ésimo, se a placa tiver). Fritzing e SimulIDE também escolhem a placa pelo nome
  (ver abaixo); sem placa conhecida, criam um ESP32 DevKit V1 vazio.
  Placa sem equivalente (ESP8266, S2/H2/P4, Leonardo) é recusada; o que já existe fica. Entra no desfazer como uma ação só. Se der erro no meio,
  o laboratório não muda.
- Tudo é criado por `peca_adicionar` e `fio_ligar` (`laboratorio::aplicar`): a validação é a mesma
  da interface e do agente.
- Resposta: `dados.pecas` (id de origem → ids criados), `fios`, `encaixes`, `nao_importadas`
  (peças sem equivalente), `avisos` (ligações ignoradas e diferenças), `codigo` e `bibliotecas`;
  `placa` e `framework` quando o projeto citar.
- Arquivo de até 10 MB. `.fzz` é lido com um descompressor deflate próprio (limites de tamanho e de
  quantidade de entradas).

**Wokwi** (`diagram.json`; na pasta também `sketch.ino`/`.cpp`/`.h` e `libraries.txt`):

| Wokwi | Vira |
|---|---|
| `wokwi-esp32-devkit-v1`, `board-esp32-devkit-v1`, `board-esp32-devkit-c-v4` | o ESP32 DevKit V1 importado (só a primeira placa; DevKitC com aviso) |
| `wokwi-breadboard`, `-half`, `-mini` | a protoboard; `10t.a` → `a10`, `3b.j` → `j3`, `tp/tn/bp/bn.N` → `t+`, `t-`, `b+`, `b-`. Faixa de até 30 colunas é deslocada para caber; fora disso, aviso |
| `wokwi-led` (`color`), `wokwi-resistor` (`value`: `220`, `4.7k`, `1M`) | `led` (A, C→K, cor), `resistor` (ohms) |
| `wokwi-pushbutton`, `-6mm` | `botao` (1.l/1.r → 1, 2.l/2.r → 2; a segunda perna encaixada vira fio) |
| `wokwi-potentiometer`, `wokwi-slide-potentiometer` | `potenciometro` (`value` 0–1023 → posicao) |
| `wokwi-buzzer` | `buzzer` (1 → -, 2 → +) |
| `wokwi-rgb-led` | `led-rgb` (`common` → comum; padrão do Wokwi é ânodo) |
| `wokwi-dht22`, `board-ssd1306`, `wokwi-hc-sr04`, `wokwi-servo` | `dht22`, `ssd1306` (`i2cAddress`), `hc-sr04` (`distance`), `servo` |
| `wokwi-relay-module` | `rele` (NC/COM/NO sem equivalente: aviso) |
| `wokwi-photoresistor-sensor` | `ldr` + `resistor` 10 kΩ ligados (AO no meio, como o módulo); DO: aviso |

- Pinos da placa: `D2`, `2`, `TX0`/`TX`, `RX0`, `VP`, `VN`, `3V3`, `VIN`/`5V`; `GND.1`, `GND.3`… →
  `GND`, `GND.2` → `GND2`. Pino que o DevKit V1 não tem (ex.: `CLK`) → aviso.
- Ligação com rota `["$bb"]` (peça espetada) vira **encaixe**; as outras viram fios. Cor CSS ou
  `#rrggbb` → cor mais próxima da paleta; vazia ou marrom → cor automática.
- `$serialMonitor` e peças sem equivalente: ligações ignoradas e listadas.

**Fritzing** (`.fzz` = zip com o `.fz` e os `.fzp`; ou `.fz` solto): converte a **vista protoboard**.

- `moduleIdRef` → catálogo: LED, resistor (`resistance`), botão, potenciômetro, LDR, buzzer pelos
  ids de conector do núcleo; LED RGB, DHT22, HC-SR04, SSD1306, servo e relé (peças de terceiros)
  pelo **nome do pino** no `.fzp` de dentro do `.fzz`.
- Placa = peça cujo módulo ou título cita "esp32" (`esp32-s3`/`c3`/`c6` → as DevKits deles; o
  resto → DevKit V1), "arduino" (Mega → Mega; Nano → Uno, com aviso; Leonardo/Micro/shield ficam de
  fora) ou "pico"/"rp2040" (Pi Pico). O nome do pino (`IO2`, `D13/SCK`, `GP25`…) vem do `.fzp`.
  Sem o `.fzp`, o pino sem nome vira aviso. As placas da **biblioteca do Fritzing** (o Arduino Uno
  do núcleo) não levam `.fzp` no `.fzz`: a placa vem certa, mas as ligações dela ficam de fora,
  com aviso (a tabela de pinos do fritzing-parts é CC-BY-SA e não entra no projeto).
- Protoboard do Fritzing (`pin12E`) → furo (`e12`); perna ligada direto a furo vira **encaixe**.
  Trilhas `W`/`X` (topo) e `Y`/`Z` (base): a polaridade vem de onde a trilha é ligada (GND → `-`,
  3V3/VIN → `+`); sem pista, é assumida e avisada.
- Fios (`WireModuleID`) ligados entre si (pontos de dobra) formam uma rede só e viram fios entre
  os pontos reais; a cor vem de `wireExtras`. Fio só da vista esquemática ou de placa de circuito
  não conta. Peça sem equivalente vai para `nao_importadas`.
- **Não verificado com `.fzz` real do Fritzing** (sem arquivo com licença livre à mão): os ids de
  conector do núcleo (LED: `connector0` = cátodo, `connector1` = ânodo) e a polaridade das trilhas
  são suposições, marcadas nos avisos. Os testes usam arquivos escritos pelo projeto.

**SimulIDE** (`.sim1`/`.simu`, XML; só o formato, nenhum código do SimulIDE): componentes `Resistor`
(`Resistance` + `Unit`), `Led` (`Color`), `Ground`, `Node`, fontes de tensão e `Connector`
(`startpinid`/`endpinid`). Terra e nós viram as redes; cada rede vira fios entre os pontos reais
(`placa:GND`, `placa:3V3`, pinos de peça). Placa: `Arduino` (Uno; Mega e Nano pelo nome ou pelos
atributos; Nano → Uno com aviso) e `MCU` ATmega328P/2560 viram `arduino-uno`/`arduino-mega`, com o
pino pelo nome do SimulIDE (`Arduino-5-D13` → `D13`, `PB5` → `D13`); o SimulIDE não tem ESP32,
então sem placa conhecida o circuito entra num ESP32 vazio. PIC, outros MCUs e instrumentos
(osciloscópio) vão para `nao_importadas` e `avisos`; o firmware (`Program`) é só citado (carregue o
`.hex` com `firmware_carregar`). Até 03/12/2026 as ligações aos pinos da placa se perdiam (todos os
pinos viravam um nó só); corrigido junto. Pino não reconhecido recebe o próximo pino livre da
peça, com aviso. Também sem arquivo real à mão: os nomes de atributo e de pino são o que se sabe
do formato.

**Arduino IDE** (pasta do sketch, ou o `.ino` / `sketch.yaml` dela): lê o `.ino` e as abas (`.ino`,
`.cpp`, `.h`) e o `sketch.yaml` do Arduino CLI (`default_fqbn`, `profiles` com `fqbn` e
`libraries`; o perfil escolhido é o `default_profile`). Bibliotecas = as do `sketch.yaml` + os
`#include <...>` que não são do núcleo do ESP32. Não descreve circuito: cria um ESP32 vazio e informa
a placa em `dados.placa`. Placa de outra família (AVR, RP2040, ESP8266, ESP32-S2/S3/C3/C6) é
**recusada** com erro claro, sem mudar o laboratório. Atenção: o laboratório já roda Arduino Uno,
Raspberry Pi Pico e ESP32-S3, mas o importador ainda não foi atualizado (`importar/src/placas.rs`
marca essas famílias como não suportadas). Até lá, crie o dispositivo com `dispositivo_adicionar`
e cole o código no editor.

**PlatformIO** (pasta ou `platformio.ini`): ambiente escolhido por `[platformio] default_envs` (ou
o primeiro `[env:...]`, com aviso se houver vários), com `[env]` comum, `extends`, linhas de
continuação e `${secao.chave}`. Lê `platform`, `board`, `framework` e `lib_deps`; o código vem de
`src/` e `include/` (até 3 níveis). Mesma regra de placa e de ESP32 vazio do Arduino.

**Código:** o firmware é lido e resumido em `dados.codigo` (arquivo, linhas, bytes), mas **não é
guardado no laboratório**: o modelo ainda não tem lugar para ele. A interface põe o código
importado no editor do dispositivo novo e o guarda só no navegador (`localStorage`).

**Velxio: pendente.** Não achei documentação pública do formato de projeto (a pasta `docs/` do
repositório deles não descreve o JSON de projeto) e o código tem licença AGPL/comercial, que não
podemos copiar nem usar como referência. Pedir `formato: velxio` devolve esse motivo. Quando
houver formato documentado, entra com arquivos de teste próprios.

**Pendentes:** ESP-IDF, KiCad (importar), EasyEDA; peça genérica para o que não tem equivalente;
código guardado no arquivo do laboratório; aceitar Uno, Pico e S3 no importador. O botão Importar/Exportar na interface existe desde a
integração 3 (o código importado vai para o editor).

## Exportar (`laboratorio_exportar`, D19)

Argumentos: `formato` (`wokwi`, `kicad` ou `projeto`), `dispositivo` (id do ESP32; opcional se houver só um) e
`caminho` (opcional: arquivo ou pasta; grava `<dispositivo>.json` ou `<dispositivo>.net`). O texto
sempre volta em `dados.conteudo`. **Não altera o laboratório**, não entra no desfazer e não gera
evento na interface. Código em `importar/src/exportar.rs`.

- **`wokwi`** (`diagram.json`): placa `wokwi-esp32-devkit-v1`, peças com os atributos de volta
  (cor, ohms, posição…), protoboard `wokwi-breadboard` (encaixe → `$bb`), fios com cor. **Ida e
  volta:** o que sai daqui entra de novo em `laboratorio_importar` com as mesmas peças, encaixes e
  fios (teste `ida_e_volta_do_wokwi`). Peça sem equivalente no Wokwi (LDR sozinho) vai para
  `dados.avisos`.
- **`kicad`** (netlist `.net`, S-expression do KiCad 6+): componentes (`comp`) e redes (`net`)
  calculadas pela **ligação elétrica real** (fios, furos e trilhas da protoboard, pernas
  encaixadas); a rede leva o nome do pino da placa (`GND`, `GPIO2`) ou `Net-(D1-K)`. Abre no
  Pcbnew para desenhar a placa. Os componentes saem sem símbolo da biblioteca do KiCad e só LED,
  resistor e botão têm footprint: o resto o usuário associa lá.
- **`projeto`** (`.zip`): o laboratório inteiro, igual ao `laboratorio_salvar` com caminho `.zip`.
  Volta em `dados.base64` (com `bytes`); com `caminho` grava `<caminho>.zip` (pasta →
  `laboratorio.zip`). Ignora `dispositivo`. Formato do arquivo em "Projeto `.zip`" abaixo.
- PNG/SVG e lista de materiais (O7) saem pela interface (diálogo Exportar), não por esta ferramenta.

### Projeto `.zip`

`laboratorio_salvar`/`laboratorio_abrir` com caminho `.zip` (ou `laboratorio_exportar` com
`formato: projeto`). Código em `importar/src/projeto.rs`; o zip é gravado e lido em memória por
`importar/src/zip.rs` (deflate + CRC-32, sem extrair nada para o disco). Dentro:

- `laboratorio.json` — o mesmo conteúdo do `.json` (fonte da verdade);
- `codigo/<id>/<id>.ino` — o código do editor de cada microcontrolador que tem código (a pasta
  abre direto no Arduino IDE). Ao abrir, um `.ino` editado dentro do zip vale mais que o JSON;
- `LEIAME.txt` — o que é cada arquivo.

Limites: zip até 64 MiB, `laboratorio.json` até 16 MiB, cada `.ino` até 1 MiB (o mesmo de
`codigo_definir`). O firmware carregado não vai no zip (a sessão de execução não é parte do
laboratório): recompile ou carregue de novo.

## Avisos elétricos que o agente (e o usuário) recebem

Curto 3V3/VIN–GND · 3V3 e VIN no mesmo nó · pino de strapping no nível errado (por chip: GPIO12
no ESP32; GPIO45/0/46 no S3; GPIO9/8/2 no C3; GPIO9/8 no C6) · pino já usado pela placa (USB
nativo, console; info) · LED sem
resistor · LED invertido · pinos da mesma peça em curto (mesma coluna) · saída em GPIO34–39 (só
entrada) · ADC2 com Wi-Fi · SSD1306 fora de SDA 21/SCL 22 · ECHO do HC-SR04 (5 V) direto no GPIO
· pino solto · pino que só chega a uma trilha sem alimentação · microcontrolador sem rede · fontes
de tensões diferentes no mesmo microcontrolador. No Uno e no Pico valem os mesmos avisos, menos os
de strapping e ADC2 (só do ESP32).

## Segurança

- O app escuta só em `127.0.0.1`.
- Toda requisição HTTP/WebSocket precisa de `Host` local e, se houver, `Origin` local. Um site
  aberto no navegador não consegue comandar o laboratório (nem por DNS rebinding). Testado:
  WebSocket com `Origin` de outro site → **403**; `Host` estranho → **403**.
- **Segredo por sessão** (EMU-SA-02, corrigido em 03/12/2026). O `127.0.0.1` é comum a todos os
  usuários do PC, então Host/Origin não bastam:
  - Ao servir, o app gera 32 bytes aleatórios do sistema (`getrandom`), em hexadecimal, e grava em
    `sessao-<porta>.chave` na pasta privada do usuário (Windows `%LOCALAPPDATA%\emulador-mcu\`;
    Linux `$XDG_RUNTIME_DIR/emulador-mcu/` ou `~/.local/share/emulador-mcu/`, pasta 0700 e arquivo
    0600; ver [11](11-plataformas-windows-linux.md)). O arquivo é apagado quando o app fecha
    (Ctrl+C no `abrir`, fim do stdin no `mcp`); se o processo for morto, sobra um arquivo com uma
    chave que já não vale.
  - O CLI abre o navegador em `http://127.0.0.1:<porta>/?chave=<segredo>`. A rota `/` troca a chave
    por um cookie `emu_sessao_<porta>` (`HttpOnly; SameSite=Strict; Path=/`) e redireciona para `/`
    sem a chave na URL. Sem chave nem cookie, `/` mostra uma página mandando abrir pelo
    `emulador-mcu abrir`. Com `--sem-navegador`, o endereço com a chave sai só no terminal. No
    Linux/macOS a chave não vai na linha de comando do navegador (visível no `ps` de todos): o CLI
    abre uma página local `abrir-<porta>.html` (0600) que redireciona.
  - `/api/*` e `/ws` exigem o cookie **ou** `Authorization: Bearer <segredo>`, comparados em tempo
    constante; sem isso, **401**. Host/Origin continuam valendo (403).
  - O **MCP Remoto** lê o arquivo a cada chamada e, antes de mandar a chave, confere quem ouve na
    porta (EMU-SA-12, 03/12/2026): `GET /api/prova?desafio=<64 hex aleatórios>` (sem chave, só
    Host/Origin locais) tem de devolver `{"prova": HMAC-SHA256(chave, "emulador-mcu/prova/v1:" +
    desafio)}`. Se não bater, a ferramenta dá erro e nem a chave nem o comando saem. O
    `emulador-mcu abrir` com a porta ocupada faz a mesma conferência antes de abrir o navegador com
    a chave. Depois disso, manda `Authorization: Bearer`. Sem acesso ao
    arquivo (outro usuário, app fechado), a ferramenta devolve erro dizendo para abrir com
    `emulador-mcu abrir --porta <porta>` com o mesmo usuário; chave velha falha na prova (a chave não sai). No MCP
    local (app no mesmo processo) não há HTTP nem chave.
  - Roteiros de teste com Obscura leem o mesmo arquivo: página em `/?chave=`, comandos com Bearer.
  - Testes: `api_exige_o_segredo_da_sessao` e `servir_grava_a_chave_e_apaga_ao_sair`
    (servidor), `remoto_le_a_chave_do_arquivo` (mcp), `sessao::testes::*`; prova do servidor em
    `mcp/testes/remoto.rs` (`remoto_nao_manda_a_chave_a_quem_ocupou_a_porta`).
  - Resíduos aceitos: cookie não separa portas, então um servidor de outro usuário em
    `127.0.0.1:<outra porta>` que o dono abra no mesmo navegador recebe o cookie.
    ~~O MCP Remoto confia em quem ocupa a porta~~ (corrigido com a prova acima).
- `laboratorio_salvar`/`abrir` trabalham com `.json` e `.zip`; outra extensão vira `.json`.
- O firmware emulado não alcança a API pelo NAT da rede virtual: o NAT recusa `127.x` e a porta do
  próprio app (EMU-SA-01, corrigido em 03/12/2026; ver [seguranca](seguranca/auditoria-03-12-2026.md)).
- O esboço do editor vai para a pasta privada do usuário (`esbocos/`), não para o `/tmp` comum
  (EMU-SA-04, corrigido em 03/12/2026).

## Exemplo

`exemplos/laboratorio-iot.json`: roteador + Internet + broker MQTT + 4 ESP32 (clonados, IPs
10.0.2.16–19), cada um com LED verde + resistor 220 Ω no GPIO2 e DHT22 no GPIO4, sem avisos.
Gerado inteiro pelo MCP (roteiro de teste com 24 chamadas).

Outros exemplos, cada um com um `README.md` de passo a passo pelo MCP:

| Pasta | O que mostra | Verificado |
|---|---|---|
| `exemplos/rede-wifi-apsta` | ESP32 com firmware real (`wifi-apsta` do esp32sim) pega IP por DHCP e pinga o roteador; modo Simulação com o DHCP passo a passo | sim (teste `rede_execucao.rs` e telas do site) |
| `exemplos/uno-pisca-servo` | Arduino Uno com LED no D13 e servo no D9; `compilar` + `executar` + `serial_esperar("angulo")` | sim (compilado com `codigo` pelo MCP e pela CLI; tela principal do site) |
| `exemplos/webserver` | sketch WebServer na porta 80, aberto no navegador do PC por `rede_publicar` | não: o núcleo ESP32 do arduino-cli não foi baixado, o sketch nunca compilou |
| `exemplos/mqtt` | sketch MQTT falando com o broker virtual | não: mesmo motivo |

## Próximo no MCP

Na rede: virar `rede_*`, `eventos` e `simulacao` em variantes de `Comando` (com `desfazer` e
gravação no arquivo). C3 e C6 rodando firmware no laboratório (`criar_por_chip`) e o mapa de ADC
por placa (`execucao/src/bancada.rs`).
