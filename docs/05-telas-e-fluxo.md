# 05 — Telas e fluxo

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

### 1. Tela inicial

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

| Aba | Conteúdo |
|---|---|
| Serial | saída da UART0, envio de texto, baud, limpar, salvar log |
| Plotter | gráfico de números impressos na serial (formato do Arduino IDE) |
| Rede | modo de rede (Isolada/NAT/Publicada/Ponte/Hotspot), SSID virtual, IP, **o que está exposto na LAN**, redirecionamentos, tráfego ao vivo, "gravar pcap" |
| Avisos | problemas elétricos (LED sem resistor, curto, pino só-entrada…) com link para a peça |
| Lógica | analisador lógico dos GPIO marcados (exporta VCD) |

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

- Uma thread por microcontrolador; o relógio emulado anda em passos de 10 ms (velocidade 1 = tempo
  real, 0 = o mais rápido).
- Mudar peça ou fio com o firmware rodando refaz a netlist sem reiniciar o chip.
- Sem firmware carregado, `peca_ajustar` só edita a propriedade da peça no laboratório.
- A tela desenha a execução (seção abaixo) a partir das mensagens `execucao` (formato em
  [14](14-mcp-e-agente.md#executar-fase-3)).

## Bancada em execução (f2-ui-execucao, 03/12/2026)

```
┌───────────────────────────────────────────────────────────────────────────────────┐
│ emulador-mcu  Lab  [Mapa] [Bancada: ESP32 #1 ▾] [Importar] [Exportar]  … Agente ● │
├───────────────────────────────────────────────────────────────────────────────────┤
│ Firmware… Compilar │ ▶ Executar  ❚❚ Pausar  ⟳ Reiniciar │ Velocidade 1× ▾ │ rodando · 0:04,20 │
├──────────┬─────────────────────────────────────────────┬──────────────────────────┤
│ Peças    │ placa (ESP32 / Uno / Pico) + protoboard     │ [Código] [Peça] [Ativid.]│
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
  esquerda e digitais à direita) e Raspberry Pi Pico (verde, 20 + 18 pinos). Os pinos vêm do
  catálogo (`placas`). O LED da placa (GPIO2, D13, GP25) acende pelo nível do pino.
- **Peças vivas**: LED com brilho proporcional (`brilho`), LED RGB, botão (segurar com o mouse
  aperta quando há firmware), SSD1306 com o framebuffer (bits linha a linha), LCD 16x2/20x4 com o
  texto, servo com o braço no ângulo, buzzer com a frequência, relé com o LED de acionado, NeoPixel
  com as cores, DHT22 e HC-SR04 com o valor. Passar o mouse num pino mostra nível, tensão e modo.
- **Peças novas desenhadas**: NTC, LCD 16x2 e 20x4 (I2C), NeoPixel, MPU6050, microSD e relé com
  6 pinos (VCC, GND, IN | NC, COM, NO).
- **Serial**: saída da UART0, envio de texto (fim de linha LF, CR+LF ou nenhum), rolar, limpar. A
  interface lê com `serial_ler` + `desde` (posição absoluta): não rouba a leitura do agente.
- **Plotter**: números de cada linha da serial (`1 2 3`, `a:1,b:2`), até 300 pontos por série.
- **Lógica**: traço dos pinos ligados ao circuito, janela de 2 a 30 s de tempo emulado, exporta
  VCD. Amostra o estado publicado (até 10 por segundo): pulsos mais curtos não aparecem.
- **Compilação**: saída do arduino-cli, uso de flash/RAM e dicas em pt-BR.
- **Código**: editor próprio (sem biblioteca de fora): realce de C/C++/Arduino, números de linha,
  recuo automático, Tab/Shift+Tab, Ctrl+Enter compila, Ctrl+S guarda no navegador
  (`localStorage`, por dispositivo). Exemplo por placa no botão `Exemplo`. O servidor grava o código
  em `<temp>/emulador-mcu/esbocos/esboco_<dispositivo>/` e compila de lá.
- **Peça**: ao clicar numa peça, a aba mostra as propriedades (controle deslizante para
  temperatura, umidade, posição, distância, lux, acelerações…) e o estado ao vivo. Com firmware
  rodando vira `peca_ajustar`; sem firmware, edita a peça.
- **Importar/Exportar** (barra de cima): importar por arquivo (texto) ou caminho (também `.fzz`);
  o código importado vai para o editor do dispositivo novo. Exportar Wokwi (`diagram.json`) ou
  KiCad (`.net`) baixa o arquivo.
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

```
emulador-mcu run --mcu esp32 --placa devkit-v1 --firmware build/merged.bin \
    --projeto projeto.json --serial - --segundos 10 --esperar "Conectado"
emulador-mcu listar-mcus
emulador-mcu compilar sketch.ino --placa devkit-v1
emulador-mcu rodar pisca.hex --chip atmega328p --segundos 2 --trace-gpio
emulador-mcu rodar app.uf2 --chip rp2040
```

`rodar --chip atmega328p|rp2040` mostra a UART0 e, com `--trace-gpio`, o modo e o nível de cada
pino (o AVR usa a numeração do Uno: GPIO13 = D13).

Código de saída ≠ 0 se o texto esperado não aparecer — serve para CI.
