# 05 — Telas e fluxo

Estado em 03/12/2026: o que está implementado tem a marca *(implementado)*; o resto é o plano.
O resumo de cada tela, com as telas de verdade, está no fim ("Estado das telas").

## Fluxo principal

```
Abrir app ─► Tela inicial ─► Escolher MCU/placa ─► Bancada (projeto novo)
                                                      │  + 2º dispositivo ─► Mapa ⇄ Bancada
                │                                     │
                ├─► Abrir projeto (.json) ───────────►┤
                └─► Exemplo (Blink, Web Server…) ────►┤
                                                      ▼
                         montar circuito ◄──► editar código
                                                      │
                                       Compilar e rodar / Carregar .bin
                                                      ▼
                         LEDs, displays, monitor serial, rede ao vivo
                                                      │
                               pausar · passo a passo · reiniciar · salvar
```

## Telas

### 1. Tela inicial (planejada)

Ainda não existe: `emulador-mcu abrir` abre direto no Mapa (ou no laboratório do arquivo), e a
placa é escolhida na paleta do Mapa.

- Cartões de microcontrolador agrupados por família (ESP32 ▸ DevKit V1, ESP32 38 pinos,
  S3 DevKitC, C3…; depois AVR ▸ Uno, Nano…). Os ainda não suportados aparecem esmaecidos com
  "em breve".
- Projetos recentes, exemplos, "Abrir projeto", "Importar do Wokwi" (v1.x).

### 2. Bancada (tela principal)

```
┌───────────────────────────────────────────────────────────────────────────┐
│ ▶ Rodar  ⏸  ⏭  ⟳ │ ESP32 DevKit V1 ▾ │ 0:12,4 · 1,0× tempo real │ Wi-Fi ● │
├──────────────┬────────────────────────────────────────┬───────────────────┤
│ Peças        │                                        │ Código (editor)   │
│ 🔎 buscar    │        protoboard + placa + fios        │ sketch.ino        │
│ ▸ Básicos    │                                        │                   │
│ ▸ Sensores   │                                        │                   │
│ ▸ Displays   │                                        │                   │
│ ▸ Atuadores  │                                        ├───────────────────┤
│ ▸ Rede       │                                        │ Propriedades da   │
│              │                                        │ peça selecionada  │
├──────────────┴────────────────────────────────────────┴───────────────────┤
│ Serial │ Plotter │ Rede │ Avisos │ Lógica (GPIO)                           │
└───────────────────────────────────────────────────────────────────────────┘
```

- **Peças:** arrastar para a protoboard; encaixa nos furos. Busca por nome ("dht", "oled").
- **Protoboard:** zoom e pan; clicar num pino e arrastar cria fio; passar o mouse num pino mostra
  nome (GPIO4 / ADC2_0 / TOUCH0) e o nível atual (0/1/tensão).
- **Durante a execução:** botão clicável, potenciômetro girável, sensor com controle deslizante
  (temperatura, distância), LEDs com brilho proporcional ao PWM.
- **Propriedades:** cor do LED, valor do resistor, endereço I2C, etc.

### 2b. Mapa (vários dispositivos — D14)

Aparece quando o projeto tem mais de um dispositivo ou uma nuvem de rede. Alterna com a Bancada
pelo botão **Mapa ⇄ Bancada** (como Lógica ⇄ Física no Packet Tracer).

*(implementado, com diferenças do desenho abaixo)* Hoje o app sempre abre no Mapa; a barra de cima
tem **Mapa**, o seletor **Bancada: …**, **Importar**, **Exportar** e **Simulação**. A paleta da
esquerda lista os dispositivos. O painel de rede fica no topo da coluna lateral: **Eventos de
rede** em tempo real, ou **Simulação** com **Passo**, **10 passos**, **limpar**, filtro por
protocolo (ARP, DHCP, DNS, ICMP, UDP, TCP, HTTP, MQTT, ESP-NOW), detalhe em JSON ao clicar e os
links das portas publicadas. O passo anima o pacote no link do Mapa. Ainda não existem: o seletor
de modo de rede na barra, a janela do dispositivo com abas, a nuvem "Rede do PC" com a placa real
e eventos de barramento (I2C) e de GPIO na lista.

```
┌───────────────────────────────────────────────────────────────────────────┐
│ ▶ Tempo real │ ⧗ Simulação │  Mapa ⇄ Bancada │ Rede: NAT ▾ │ 0:42,0 · 1,0×  │
├───────────────────────────────────────────────────────────┬───────────────┤
│                                                           │ Eventos       │
│   ┌──────────┐   ┄┄Wi-Fi┄┄   ┌──────────┐                 │ (Simulação)   │
│   │ ESP32 #1 │──────────────▶│ Roteador │────☁ Internet   │ 0:41,2 DHCP   │
│   │ 10.0.2.15│   ◆MQTT       │ virtual  │                 │ 0:41,9 MQTT ◆ │
│   └──────────┘               └────┬─────┘────☁ Rede do PC │ 0:42,0 I2C    │
│   ┌──────────┐   ┄┄Wi-Fi┄┄        │          (ponte)      │ ⏮ ⏯ ⏭  filtro │
│   │ ESP32 #2 │────────────────────┘                       │ ☑MQTT ☑HTTP   │
│   └──────────┘    ┌──────────────┐                        │ ☐DHCP ☑I2C    │
│                   │ PC virtual 🌐│ (navegador, cliente MQTT)│               │
│                   └──────────────┘                        │               │
├───────────────────────────────────────────────────────────┴───────────────┤
│ Dispositivos: [Placas] [Rede] [Servidores] [Nuvens] [PCs/celular]          │
└───────────────────────────────────────────────────────────────────────────┘
```

- **Dois cliques** num dispositivo abre a **janela do dispositivo** com abas: Placa (a bancada
  dele), Configuração (Wi-Fi, flash, modo de rede), Código, Serial, Arquivos.
- **Nuvem "Rede do PC"**: arrastar e ligar um dispositivo a ela coloca-o na rede real (modos
  Publicada/Ponte, [12](12-rede.md)). Ela mostra a placa de rede usada e o IP que o dispositivo
  recebeu.
- **Modo Simulação**: o relógio para; cada evento (pacote, transação de barramento, borda de GPIO)
  entra na lista; ⏭ avança um evento e o pacote ◆ anda pelo link, colorido por protocolo; clicar
  num evento mostra o conteúdo (camadas do pacote, bytes do I2C). Com a ponte ligada, a LAN real
  continua andando — os pacotes dela ficam em espera e há aviso (L21).

### 2c. Agente de IA na tela (implementado — D17, [14](14-mcp-e-agente.md))

- Cursor laranja com a etiqueta **Agente**: vai até o alvo, "clica" (onda), a peça aparece com um
  pulso; no fio, o traço é desenhado seguindo o cursor; no link, idem no Mapa.
- Balão de fala (ferramenta `dizer`); abre para a esquerda perto da borda.
- Barra: **Seguir o agente** (troca de vista sozinho) e **velocidade** (lento/normal/rápido/
  instantâneo); selo de status "Agente: …".
- Painel **Atividade** com selo **IA** / **Você**; **Avisos** clicáveis levam à peça.
- Edição pelo usuário: paleta (clique adiciona), arrastar, clique pino→pino cria fio, Shift+clique
  em dois dispositivos cria link, duplo clique abre a bancada, Delete remove, Ctrl+Z desfaz.
- Link direto: `#mapa` ou `#bancada/esp32-1`.

### 3. Painéis inferiores

| Aba | Conteúdo | Estado |
|---|---|---|
| Serial | saída da UART0 (e UART1–3 pelo seletor de porta), envio de texto (LF, CR+LF ou nada), rolar, limpar | implementado (sem baud nem salvar log) |
| Plotter | gráfico de números impressos na serial (formato do Arduino IDE) | implementado |
| Lógica | traço dos pinos ligados ao circuito, janela de 2 a 30 s, exporta VCD | implementado (amostra até 10 por segundo) |
| Compilação | saída do arduino-cli, flash/RAM, dicas em pt-BR | implementado |
| Rede | modo de rede, SSID virtual, IP, **o que está exposto na LAN**, redirecionamentos, tráfego ao vivo, "gravar pcap" | planejado; hoje os eventos, as portas publicadas e a captura (**● Capturar** / **Baixar .pcap**, integração 3) ficam no painel lateral de rede (2b) |
| Avisos | problemas elétricos com link para a peça | fica na aba lateral **Atividade**, não embaixo |

### 4. Configurações

Pasta das toolchains, idioma, tema, velocidade (tempo real / máximo), atalhos.

## Execução no laboratório (fase 3)

Quem manda é o servidor (`servidor/src/exec.rs`); a interface e o MCP usam os mesmos comandos.

```
firmware_carregar ─► (pausado) ─► executar ─► rodando ─► pausar / reiniciar
        │                              │
        │                              ├─► serial (UART0): serial_ler / serial_esperar
        │                              ├─► pinos ligados ao circuito ─► LED, botão, DHT22, SSD1306…
        └─ compilar (arduino-cli)      └─► mensagem "execucao" no WebSocket (≤ 10 por segundo)
```

- Uma thread por microcontrolador; o relógio emulado anda em passos de 10 ms (1 ms se o
  dispositivo está numa rede), em fatias de 500 µs (2 µs perto de peça com protocolo); velocidade
  1 = tempo real, 0 = o mais rápido.
- Mudar peça ou fio com o firmware rodando refaz a netlist sem reiniciar o chip.
- Sem firmware carregado, `peca_ajustar` só edita a propriedade da peça no laboratório.
- A tela desenha a execução (seção abaixo) a partir das mensagens `execucao` (formato em
  [14](14-mcp-e-agente.md#executar-fase-3)).

## Bancada em execução (f2-ui-execucao, 03/12/2026)

```
┌───────────────────────────────────────────────────────────────────────────────────┐
│ emulador-mcu  Lab  [Mapa] [Bancada: ESP32 #1 ▾] [Importar] [Exportar]  … Agente ● │
├───────────────────────────────────────────────────────────────────────────────────┤
│ Firmware… Compilar │ ▶ Executar ❚❚ Pausar ⟳ Reiniciar │ ● Gravar Reproduzir… │ 1× ▾ │ rodando │
├──────────┬─────────────────────────────────────────────┬──────────────────────────┤
│ Peças    │ placa (ESP32 / Uno / Mega / Pico) + proto.  │ [Código][Peça][Ativ.][Aula]│
│          │ LED com brilho, OLED, LCD, servo, NeoPixel… │ editor com realce        │
│          ├─────────────────────────────────────────────┤ Compilar (Ctrl+Enter)    │
│          │ [Serial] [Plotter] [Lógica] [Compilação]    │                          │
└──────────┴─────────────────────────────────────────────┴──────────────────────────┘
```

- **Barra de execução** (só na Bancada de um microcontrolador): `Firmware…` abre um diálogo com
  arquivo (`.hex`, `.bin`, `.elf`, `.uf2`, vai em base64) ou caminho no disco (arquivo ou pasta do
  build); `Compilar` compila o código do editor e carrega; `Executar`, `Pausar`, `Reiniciar`;
  velocidade 1×, 0,5×, 0,1× ou máxima (muda na hora se estiver rodando). Selo com estado
  (`pausado`, `rodando`, `parado` com o motivo no título) e tempo emulado; nome do firmware e chip.
- **Placas**: ESP32 DevKit V1 (preta), Arduino Uno (azul-petróleo, pinos de energia/analógicos à
  esquerda e digitais à direita), Arduino Mega 2560 (azul-petróleo, alta: A0–A15 e os pares
  D22–D52 à esquerda, D0–D21 e D23–D53 à direita, LED em D13), Raspberry Pi Pico (verde, 20 + 18
  pinos) e as DevKits ESP32-S3, C3 e C6 (desenhadas pelo catálogo; o LED RGB da placa acende
  com a cor do último quadro WS2812 do RMT, `led_rgb_placa` no estado da execução). Os pinos vêm do
  catálogo (`placas`). O LED da placa (GPIO2, D13, GP25) acende pelo nível do pino.
- **Peças vivas**: LED com brilho proporcional (`brilho`), LED RGB, botão (segurar com o mouse
  aperta quando há firmware), SSD1306 com o framebuffer (bits linha a linha), LCD 16x2/20x4 com o
  texto, servo com o braço no ângulo, buzzer com a frequência, relé com o LED de acionado, NeoPixel
  com as cores, DHT22 e HC-SR04 com o valor. Passar o mouse num pino mostra nível, tensão e modo.
- **Peças novas desenhadas**: NTC, LCD 16x2 e 20x4 (I2C), NeoPixel, MPU6050, microSD e relé com
  6 pinos (VCC, GND, IN | NC, COM, NO).
- **Peças da fase 4** (L298N, motor DC, motor de passo 28BYJ-48, A4988, touch, encoder KY-040,
  teclado 4x4, display de 7 segmentos de 1 e 4 dígitos, BME280, DS18B20, GPS NEO-6M, UART):
  desenho genérico (caixa com os pinos do catálogo); ao vivo, os segmentos acendem pelo
  `bits_base64`, motores e encoder giram um ponteiro pelo `angulo`, L298N/teclado mostram texto,
  touch destaca quando tocado e os sensores mostram as propriedades.
- **Aula** (aba lateral): abrir o roteiro, Corrigir, lista de checagens com ✓/✗ e o motivo, nota
  0–100. **Gravar**/**Reproduzir…** na barra de execução (ver [14](14-mcp-e-agente.md)).
- **Serial**: saída da UART0, envio de texto (fim de linha LF, CR+LF ou nenhum), rolar, limpar. A
  interface lê com `serial_ler` + `desde` (posição absoluta): não rouba a leitura do agente.
  O seletor **UART0…UARTn** (quantas a placa tem: Uno 1, Mega 4, Pico/C3/C6 2, ESP32/S3 3) troca a
  porta mostrada e a do envio. UART1–3 são lidas a cada 0,5 s só enquanto escolhidas; a primeira
  leitura liga o registro (no ESP32 clássico isso desliga o salto do tempo ocioso, por isso não liga
  sozinha) e o que saiu antes não aparece.
- **Plotter**: números de cada linha da serial (`1 2 3`, `a:1,b:2`), até 300 pontos por série.
- **Lógica**: traço dos pinos ligados ao circuito, janela de 2 a 30 s de tempo emulado, exporta
  VCD. Amostra o estado publicado (até 10 por segundo): pulsos mais curtos não aparecem.
- **Compilação**: saída do arduino-cli, uso de flash/RAM e dicas em pt-BR.
- **Código**: editor próprio (sem biblioteca de fora): realce de C/C++/Arduino, números de linha,
  recuo automático, Tab/Shift+Tab, Ctrl+Enter compila, Ctrl+S guarda no laboratório
  (`codigo_definir`: o código vai no arquivo `.json`, campo `codigo` do dispositivo; compilar e
  trocar de bancada também guardam; o `localStorage` fica só de reserva). Exemplo por placa no botão `Exemplo`. O servidor grava o código
  em `<temp>/emulador-mcu/esbocos/esboco_<dispositivo>/` e compila de lá.
- **Propriedades** (antes "Peça"): no Mapa, ao clicar num dispositivo de rede, mostra a falha
  simulada (perda %, latência, variação, ligação caída; `rede_falha`) e, no roteador, o SSID e a senha do AP
  virtual (`rede_wifi`). Na bancada, ao clicar numa peça, a aba mostra as propriedades (controle deslizante para
  temperatura, umidade, posição, distância, lux, acelerações…) e o estado ao vivo. Com firmware
  rodando vira `peca_ajustar`; sem firmware, edita a peça.
- **Importar/Exportar** (barra de cima): importar por arquivo (texto) ou caminho (também `.fzz`);
  o código importado vai para o editor do dispositivo novo. Exportar Wokwi (`diagram.json`) ou
  KiCad (`.net`) baixa o arquivo; **Projeto inteiro (.zip, com o código)** baixa o laboratório
  empacotado (`<nome do laboratório>.zip`). No app desktop, Abrir/Salvar como aceitam `.json` e
  `.zip`.
- **Agente**: as ações de execução do agente (`firmware_carregar`, `compilar`, `executar`,
  `pausar`, `reiniciar`, `serial_escrever`) viram evento; o cursor do agente sai do desenho, vai até
  o botão da barra (ou o campo da serial) e "clica". `peca_ajustar` aponta para a peça e
  `pino_definir` para o pino da placa.

### Protocolo usado pela tela (pequenas adições no servidor)

| Mudança | Para quê |
|---|---|
| `serial_ler` aceita `desde` (posição absoluta) e devolve `fim` | a tela lê a serial sem mexer no cursor do MCP |
| `compilar` aceita `codigo` (texto do `.ino`); `pasta` fica opcional | compilar o que está no editor |
| ações de execução que mudam algo geram `evento` (com `foco.alvo` `controle`, `peca` ou `pino`) | animar o cursor do agente e registrar na Atividade |
| rotas `/editor.js` e `/execucao.js` | os scripts novos da tela (embutidos no executável) |

## Linha de comando (sem tela)

Comandos que existem hoje (`emulador-mcu --help`):

```
emulador-mcu abrir [lab.json] [--porta 4810] [--sem-navegador]   # abre /?chave=<segredo da sessão>
emulador-mcu mcp [--porta 4810] [--sem-navegador] [--arquivo lab.json]
emulador-mcu rodar <firmware> [--chip esp32|esp32s3|esp32c3|esp32c6|atmega328p|rp2040]
    [--placa devkit-v1|esp32-wrover|s3-devkitc-1|s3-devkitc-1-n16r8] [--segundos 5]
    [--bootloader b.bin --particoes p.bin] [--flash flash.bin] [--trace-gpio[=arquivo]]
    [--rom rom.elf] [--sem-baixar]
emulador-mcu compilar <pasta> [--fqbn arduino:avr:uno] [--nucleo-versao 2.0.17]
    [--biblioteca Nome]... [--saida pasta] [--sem-baixar] [--littlefs[=bytes]]
```

Exemplos:

```
emulador-mcu rodar app.bin --bootloader bootloader.bin --particoes particoes.bin
emulador-mcu rodar pisca.hex --chip atmega328p --segundos 2 --trace-gpio
emulador-mcu rodar app.uf2 --chip rp2040
emulador-mcu compilar exemplos/uno-pisca-servo --fqbn arduino:avr:uno
```

`rodar` mostra a UART0 e, com `--trace-gpio`, o nível de cada pino datado no relógio emulado (o
AVR usa a numeração do Uno: GPIO13 = D13). Sai depois de `--segundos` de tempo emulado.

Planejado e **ainda não existe**: `--projeto`, `--serial`, `--esperar "texto"` com código de saída
≠ 0 para CI, e `listar-mcus`.

## Estado das telas (03/12/2026)

Telas tiradas do app rodando, com o Obscura (roteiro em
`docs/progresso/docs-site/telas-site.mjs`); as mesmas estão no site (`site/img/`).

| Tela | Estado | Imagem |
|---|---|---|
| Mapa com dispositivos, links Wi-Fi/cabo e IPs | implementado | `site/img/simulacao-dhcp-1600.webp` |
| Modo Simulação (botão na barra, painel lateral com Passo, 10 passos, filtro, detalhe JSON, portas publicadas; pacote animado no Mapa) | implementado | `site/img/simulacao-dhcp-1600.webp` |
| Bancada do Arduino Uno com firmware compilado no editor, LED e servo vivos, Serial | implementado | `site/img/bancada-uno-1600.webp` |
| Aba Lógica | implementado | `site/img/logica-uno-1600.webp` |
| Bancada do ESP32 com boot pela ROM na Serial | implementado | `site/img/esp32-serial-1600.webp` |
| Cursor do agente clicando na barra de execução | implementado | `site/img/bancada-uno-1600.webp` |
| Aba Aula (enunciado, Corrigir com nota e motivo de cada checagem), Gravar/Reproduzir | implementado (integração 3) | captura do roteiro do Obscura |
| Tema escuro (segue o sistema; botão ◐ na barra fixa claro/escuro) | implementado (integração 3) | captura do roteiro do Obscura |
| Exportar SVG/PNG da bancada e lista de materiais (.csv) no diálogo Exportar | implementado (integração 3); PNG não conferido no Obscura (não desenha SVG em canvas) | — |
| Projeto `.zip` (Exportar no navegador; Abrir/Salvar no desktop) e seletor de UART na aba Serial | implementado (integração 3) | captura do roteiro do Obscura |
| Tela inicial, janela do dispositivo com abas, nuvem "Rede do PC" com placa real, aba Rede, Configurações | planejado | — |

O painel de rede fica no topo da coluna lateral, acima das abas Código/Peça/Atividade, também na
Bancada (ver o limite em [08](08-roteiro.md)).
