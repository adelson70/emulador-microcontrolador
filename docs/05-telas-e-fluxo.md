# 05 — Telas e fluxo

## Fluxo principal

```
Abrir app ─► Tela inicial ─► Escolher MCU/placa ─► Bancada (projeto novo)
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

### 3. Painéis inferiores

| Aba | Conteúdo |
|---|---|
| Serial | saída da UART0, envio de texto, baud, limpar, salvar log |
| Plotter | gráfico de números impressos na serial (formato do Arduino IDE) |
| Rede | SSID virtual, IP do ESP32, redirecionamentos de porta, tráfego ao vivo, "gravar pcap" |
| Avisos | problemas elétricos (LED sem resistor, curto, pino só-entrada…) com link para a peça |
| Lógica | analisador lógico dos GPIO marcados (exporta VCD) |

### 4. Configurações

Pasta das toolchains, idioma, tema, velocidade (tempo real / máximo), atalhos.

## Linha de comando (sem tela)

```
emulador-mcu run --mcu esp32 --placa devkit-v1 --firmware build/merged.bin \
    --projeto projeto.json --serial - --segundos 10 --esperar "Conectado"
emulador-mcu listar-mcus
emulador-mcu compilar sketch.ino --placa devkit-v1
```

Código de saída ≠ 0 se o texto esperado não aparecer — serve para CI.
