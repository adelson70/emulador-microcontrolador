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
│ Peças        │                                        │ Código (Monaco)   │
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
- A tela ainda **não** desenha a execução: as mensagens `execucao` (formato em
  [14](14-mcp-e-agente.md#executar-fase-3)) chegam ao navegador, mas o painel que as mostra é de
  outra fase.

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
