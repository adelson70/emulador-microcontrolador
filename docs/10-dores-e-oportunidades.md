# 10 — Dores de quem usa e oportunidades

Levantamento de 03/12/2026: pedidos mais votados nos rastreadores públicos, limitações que os
próprios projetos documentam, fóruns e comparativos. Cada dor tem **evidência** (link) e **como
respondemos**, com a fase do [roteiro](08-roteiro.md). Atualizar quando surgir dor nova — com link.

Legenda de fonte: **WF#n** = issue `wokwi/wokwi-features#n` (número entre parênteses = reações
👍 na data do levantamento); **VX** = Velxio; **ES** = esp32sim; **EE** = esp-emulator.

---

## Parte 1 — Dores

### 1. Acesso, custo e instalação

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| A1 | **Offline é pago.** O Wokwi exige internet; o modo offline do VS Code é só no plano Pro. A extensão gratuita usa licença pessoal de 30 dias que precisa ser pedida de novo. | [Wokwi offline mode](https://docs.wokwi.com/vscode/offline-mode), [licença](https://wokwi.com/license), WF#204 "Offline version" (87, o pedido mais votado da história do repositório) | Tudo local, sempre. Sem conta, sem licença, sem telemetria obrigatória. | 1 |
| A2 | **Compilação na nuvem com cota.** Wokwi limita "fast build minutes" por plano; Cirkit compila nos servidores deles. Fila e lentidão no plano grátis. | [Wokwi pricing](https://wokwi.com/pricing), [Cirkit](https://www.cirkitdesigner.com/blog/2026-05-05-esp32-s3-simulator) | Compilação na máquina com `arduino-cli`/`idf.py`/`cargo` (D9). Sem cota. | 2 |
| A3 | **Instalar é difícil.** Velxio precisa de Docker para ESP32; no Windows, compilar a lib QEMU exige MSYS2 e um patch porque o Windows não cria symlink sem admin. STM32 e Raspberry Pi só no plano pago. | [Velxio README](https://github.com/davidmonterocrespo24/velxio), [ESP32_EMULATION.md §10.4/§17.3](https://raw.githubusercontent.com/davidmonterocrespo24/velxio/master/docs/ESP32_EMULATION.md) | Um instalador `.exe`/`.msi` no Windows e `AppImage`/`.deb` no Linux. Nada de Docker, Python ou MSYS2. Ver [11](11-plataformas-windows-linux.md). | 2 |
| A4 | **Os emuladores ESP32 abertos não têm binário para Windows.** esp32sim publica só Linux e macOS; esp-emulator idem (só o *relay* tem Windows). | [releases esp32sim](https://github.com/mikroverk/esp32sim/releases), [releases esp-emulator](https://github.com/espressif/esp-emulator/releases) | Windows é plataforma de primeira classe, com CI ([11](11-plataformas-windows-linux.md)). | 1 |
| A5 | **SimulIDE (o offline gratuito clássico) só tem ESP32 experimental** (GPIO e I2C, versão de teste instável). Tinkercad não tem ESP32. Proteus é pago e depende de modelo de terceiros. | [fórum SimulIDE](https://simulide.com/p/forum/topic/tester-builds-1-2-0/?part=3), [comparativo](https://www.cirkitdesigner.com/compare/best-esp32-simulators) | Nosso foco é exatamente o buraco: ESP32 completo, offline, grátis. | 1–2 |
| A6 | **Tudo em inglês.** Nenhum dos simuladores tem interface em português. | — (observação) | pt-BR primeiro (D4), exemplos comentados em português. | 2 |

### 2. Vários dispositivos e rádio

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| B1 | **Só um microcontrolador por simulação.** Pedido aberto mais votado do Wokwi. No Velxio, uma instância de ESP32 por processo (estado global do QEMU). | WF#186 (39), [Velxio §13](https://raw.githubusercontent.com/davidmonterocrespo24/velxio/master/docs/ESP32_EMULATION.md) | Vários MCUs no mesmo projeto, no mesmo "ar" virtual e com fios entre eles (UART/I2C de um para o outro). | 3 |
| B2 | **Sem Bluetooth LE.** | WF#225 (26), Velxio §13 "No BLE" | esp32sim tem controlador BLE em nível de pacote (L5); vários ESP32 se enxergam; ponte opcional para o BLE do PC. | 4 |
| B3 | **Sem ESP8266.** Ainda muito usado (NodeMCU, Wemos D1, ESP-01). | WF#314 (17), [VX#261](https://github.com/davidmonterocrespo24/velxio/issues/261), WF#169 ESP-01 AT (44 comentários) | Oportunidade: o ESP8266 também é Xtensa (LX106); o núcleo do esp32sim é ponto de partida. Novo `mcus/esp8266`. | v2.x |
| B4 | **Rede engessada.** Velxio: SSIDs fixos no código C. Wokwi: sem SoftAP, sem Ethernet, sem simular queda do Wi-Fi; gateway para a rede local é pago. | Velxio §6/§13, WF#304, WF#416, WF#741, [Wokwi pricing](https://wokwi.com/pricing) | APs configuráveis (nome, senha, canal, RSSI), SoftAP, Ethernet (W5500/LAN8720), **botão "derrubar Wi-Fi"**, perda/latência ajustáveis, ponte para a LAN de graça (D8). | 3 |
| B5 | **LoRa** e outros rádios (nRF24, 433 MHz). | WF#344 | Rádio virtual genérico entre peças (SX1278, nRF24L01) no mesmo ar. | 4+ |
| B6 | **ESP-NOW e enxames.** | [ES#305/#306](https://github.com/mikroverk/esp32sim/issues/305) (no roteiro deles) | Vem junto com B1; contribuir upstream. | 3 |

### 3. Fidelidade elétrica e de periféricos

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| C1 | **Analógico fraco.** Sem transistores, divisor resistivo não funciona, peça digital "bloqueia" sinal analógico, DAC não acende LED RGB. Velxio: sem DAC, ADC só em pinos mapeados à mão. | WF#180 (14), WF#203 (7, 18 comentários), WF#583, WF#482, Velxio §13 | Solver resistivo (D6) + transistor/MOSFET como chave controlada + DAC ligado ao solver. ADC em todos os pinos com ADC. | 2 |
| C2 | **Sem touch capacitivo** (Velxio). | Velxio §13 | Peça "dedo/área de toque" nos pinos TOUCH. | 4 |
| C3 | **Motor DC, ponte H, motor de passo.** | WF#220 (8), WF#191 | L298N, A4988/DRV8825, motor DC com rotação visual. | 4 |
| C4 | **Flash fixa de 4 MB** (Velxio); flash de 16/32 MB perdia escrita (EE, corrigido). | Velxio §13, [EE#6/#8](https://github.com/espressif/esp-emulator/issues/6) | Tamanho de flash e PSRAM escolhidos por placa/projeto. Teste de ouro para escrita acima de 4 MB. | 1 |
| C5 | **Botão "perfeito" demais.** Simuladores não simulam *bounce*, e o firmware que funciona no simulador falha na placa. | — (observação de uso) | Bounce configurável no botão (padrão ligado, 5 ms). Também ruído no ADC e tolerância de resistor opcionais. | 2 |
| C6 | **Hora errada.** RTC corre no tempo real enquanto a simulação corre em outro ritmo. | WF#931 | Tempo emulado único para tudo (RTC, NTP virtual, timers); indicador "1,0× tempo real" na barra. | 1 |

### 4. Persistência e arquivos

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| D1 | **EEPROM/flash some ao reiniciar.** | WF#231 (7), WF#717, [VX#203](https://github.com/davidmonterocrespo24/velxio/issues/203) | A flash de cada MCU é um arquivo do projeto (`flash.bin`); sobrevive a reinício. Botão "apagar flash". | 1 |
| D2 | **Não dá para subir arquivos para LittleFS/SPIFFS.** | WF#431 (9) | Pasta `data/` do projeto vira imagem LittleFS/SPIFFS/FAT gravada na partição certa. Explorador de arquivos da flash durante a execução. | 2 |
| D3 | **Cartão SD.** | [WF#581](https://github.com/wokwi/wokwi-features/issues/581) | Peça SD apontando para uma pasta ou imagem `.img` do PC. | 4 |

### 5. Código, bibliotecas e versões

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| E1 | **Versão do core Arduino.** Velxio só aceita core 3.x (sketches 2.x com `ledcSetup` falham); o Wokwi já compilou com core antigo e quebrou placa nova. | Velxio §13, [fórum Arduino — Nesso N1](https://forum.arduino.cc/t/wokwi-has-arduino-nesso-n1-h-but/1426742) | Versão do core escolhida por projeto. Erro conhecido de migração 2.x→3.x vira dica com a correção (`ledcSetup` → `ledcAttach`). | 2 |
| E2 | **Biblioteca não encontrada / maiúscula-minúscula** (`<arduino.h>` × `<Arduino.h>`). | [fórum Arduino — SpeedyStepper](https://forum.arduino.cc/t/problem-using-wokwi-with-speedystepper-h-library/1060588) | Gerenciador de bibliotecas (via `arduino-cli`), pasta `libraries/` do projeto, e dica automática para include com caixa errada. | 2 |
| E3 | **Erro de compilação ilegível** e sem uso de Flash/RAM. | WF#1 | Erros traduzidos e ligados à linha; barra com uso de flash/RAM. | 2 |
| E4 | **Projeto ESP-IDF não é cidadão de primeira classe.** | WF#418 | Abrir pasta ESP-IDF/PlatformIO/Rust; o app detecta e chama a ferramenta (D9). | 2 |
| E5 | **Autocompletar fraco.** | WF#209 | `clangd` com o `compile_commands.json` gerado na compilação. | 4+ |

### 6. Depuração e observação

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| F1 | **Depurador com problemas.** | WF#579 | Stub GDB + breakpoints no editor; trace de GPIO/registradores. | 4+ |
| F2 | **Uma UART só no monitor.** | WF#732 | Uma aba por UART; cada UART pode virar porta TCP ou pty/COM para ferramentas externas. | 2 |
| F3 | **Sem osciloscópio/analisador lógico.** | [VX#6](https://github.com/davidmonterocrespo24/velxio/issues/6) | Aba Lógica (VCD) e plotter serial (D5 de [05](05-telas-e-fluxo.md)). | 2 |

### 7. Peças customizadas e comunidade

| # | Dor | Evidência | Como respondemos | Fase |
|---|---|---|---|---|
| G1 | **Criar peça é difícil** (custom chip exige C/wasm; sem editor visual de peça). | WF#302 (11), WF#301 (27), WF#654, WF#706 | Três níveis: (1) peça **declarativa** em JSON/SVG para coisas simples (LED de 7 segmentos, teclado); (2) Rust nativo (D7; sem `.wasm`, D18). Editor visual de pinos. | 4 |
| G2 | **Organizar e achar projetos.** | WF#100, WF#743, WF#650 (zip) | Projeto é pasta/zip comum; abrir/exportar zip; galeria local de exemplos com busca. | 2 |
| G3 | **Exportar o circuito.** | WF#345 (foto do circuito) | Exportar PNG/SVG da bancada + **lista de materiais** + tabela de ligações pino a pino. | 2 |
| G4 | **Celular/tablet.** | VX#9, VX#11, VX#13 | Fora: o projeto é local, sem WebAssembly (D18). | — |

---

## Parte 2 — Melhorias que ninguém faz (diferenciais)

Coisas que nenhum dos emuladores levantados oferece hoje (gratuitamente, ou de jeito nenhum):

| # | Melhoria | Por que importa | Fase |
|---|---|---|---|
| O1 | **ESP32 nativo e rápido no Windows e no PC x86_64.** O JIT do esp32sim só gera código ARM (AArch64); em Intel/AMD roda interpretado. Um backend JIT **x86_64** (contribuído ao esp32sim) beneficia Windows e Linux. | A maioria dos PCs de escola e de trabalho é x86_64 com Windows. | 1 (medir) → 5 |
| O2 | **O emulador como porta COM.** O ESP32 emulado aparece como porta serial (pty no Linux; RFC2217/TCP e, opcionalmente, COM virtual no Windows): grava-se com `esptool`/Arduino IDE/PlatformIO como se fosse a placa. | O iniciante usa o fluxo que já conhece; o veterano testa o *upload* de verdade. | 3 |
| O3 | **Assistente de montagem real.** Antes de montar na bancada física: avisos de pinos de *strapping*, 5 V em pino 3,3 V, corrente total no pino de 3V3, GPIO só-entrada, conflito ADC2 × Wi-Fi. | Evita queimar placa e "não boota e não sei por quê". | 2 |
| O4 | **Injeção de falhas.** Queda de Wi-Fi, perda de pacote, *brownout*, sensor desconectado, bounce, ruído no ADC — com botão ou roteiro. | O firmware robusto se prova nos casos ruins, que o simulador perfeito esconde. | 3 |
| O5 | **Gravar e reproduzir (time travel).** A emulação é determinística: grava-se a sessão (entradas + rede) e reproduz igual; voltar no tempo até o momento do bug. | Bug intermitente vira reproduzível. | 5+ |
| O6 | **ESP32 visível na LAN de graça.** Ponte para a rede real: o app de celular ou o Home Assistant da casa enxergam o ESP32 emulado. | No Wokwi é recurso pago (gateway privado). | 3 |
| O7 | **Lista de compras.** Do circuito pronto: lista de materiais com quantidades e a tabela de ligações para imprimir. | Fecha o ciclo simulação → bancada. | 2 |
| O8 | **Modo aula offline com correção automática.** O professor distribui o projeto com testes de ouro ("o LED deve piscar a 1 Hz", "a serial deve imprimir X"); o aluno vê ✔/✘ na hora. | Laboratório de escola sem internet boa; Wokwi Classroom é pago. | 5+ |
| O9 | **Servidor MCP com o agente ao vivo** — o cursor da IA aparece montando o laboratório ([14](14-mcp-e-agente.md)). Montagem ✅ 03/12/2026; execução (serial, pinos) com a fase 1. | Pedido em [VX#17](https://github.com/davidmonterocrespo24/velxio/issues/17); ninguém mostra o agente trabalhando em tempo real. | ✅/1 |
| O10 | **Hardware-in-the-loop.** ESP32 emulado conversando com um sensor real via adaptador USB (I2C/SPI/UART), ou placa real conversando com peças virtuais. | Testar firmware novo com o sensor de verdade sem gravar a placa a cada mudança. | depois |
| O11 | **Estimativa de consumo** aproximada por modo (ativo, modem sleep, deep sleep) a partir do tempo em cada estado. | Projeto a bateria precisa de ordem de grandeza, mesmo aproximada. | depois |
| O12 | **Importar de vários serviços** (Wokwi, Velxio, Fritzing, SimulIDE, Arduino IDE, PlatformIO, KiCad, EasyEDA — D19) e **exportar** (`diagram.json`, netlist KiCad). | Ninguém fica preso a um simulador; caminho para a placa de circuito impresso. Importar ✅ 03/12/2026 (`laboratorio_importar`): Wokwi, Fritzing, SimulIDE, Arduino IDE, PlatformIO; exportar ✅ (`laboratorio_exportar`): `diagram.json` e netlist KiCad. Pendentes: Velxio (sem formato público), ESP-IDF, KiCad e EasyEDA como origem. | ✅/2–5 |
| O13 | **Hotspot real**: a placa Wi-Fi do PC vira o SoftAP do ESP32 emulado; o celular conecta e usa o portal de configuração (WiFiManager) de verdade ([12](12-rede.md)). | Testar o fluxo de provisionamento, que é onde mais se erra em IoT, sem placa. | 5+ |
| O14 | **Scan com redes reais**: `WiFi.scanNetworks()` mostra as redes que o PC enxerga, com RSSI real. | Realismo e teste de lógica de escolha de rede. | 4 |
| O15 | **Ponte BLE**: o app do celular (nRF Connect, app próprio) enxerga o ESP32 emulado. | Desenvolver app mobile + firmware sem placa. | 4+ |
| O17 | **ESP-NOW entre placas emuladas e físicas** (adaptador com injeção, Linux). | Testar enxame misto: metade real, metade emulada. | depois |
| O18 | **Laboratório no servidor**: dezenas/centenas de dispositivos numa máquina forte, interface remota; vários alunos no mesmo laboratório. | Escala além do PC e aula sem instalar nada pesado. | 5 |
| O19 | **Ferramentas de laboratório**: clonar N vezes, gravar em lote, roteiros de cenário, monitor de recursos por dispositivo. | Teste de carga de broker/servidor e de comportamento em massa — impossível com placa física sem comprar 50 placas. | 3 |
| O16 | **Modo Simulação estilo Packet Tracer**: pacotes de rede e transações I2C/SPI animados, passo a passo (D14). | Ensinar IoT e depurar protocolo vendo o que acontece. | 3 |

## Fontes

- Issues: [wokwi-features por reações](https://github.com/wokwi/wokwi-features/issues?q=is%3Aissue+sort%3Areactions-%2B1-desc),
  [Velxio](https://github.com/davidmonterocrespo24/velxio/issues), [esp32sim](https://github.com/mikroverk/esp32sim/issues),
  [esp-emulator](https://github.com/espressif/esp-emulator/issues)
- [Velxio — ESP32_EMULATION.md (Known Limitations)](https://raw.githubusercontent.com/davidmonterocrespo24/velxio/master/docs/ESP32_EMULATION.md)
- [Wokwi — offline mode](https://docs.wokwi.com/vscode/offline-mode), [licença VS Code](https://wokwi.com/license), [preços](https://wokwi.com/pricing)
- [SimulIDE — builds de teste com ESP32](https://simulide.com/p/forum/topic/tester-builds-1-2-0/?part=3)
- [Cirkit — comparativo de simuladores ESP32](https://www.cirkitdesigner.com/compare/best-esp32-simulators)
- [Fórum Arduino — Wokwi e core antigo](https://forum.arduino.cc/t/wokwi-has-arduino-nesso-n1-h-but/1426742), [include com caixa errada](https://forum.arduino.cc/t/problem-using-wokwi-with-speedystepper-h-library/1060588)
