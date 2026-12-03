# 06 — Lacunas e pendências

O que ainda não sabemos. Cada item diz **como fechar** e **quem decide** (medição técnica ×
decisão do dono do projeto). Ao fechar, mover para "Resolvidas" com data e resultado.

## Abertas

| # | Lacuna | Como fechar | Decide |
|---|---|---|---|
| L1 | **ESP32 clássico é *early* no esp32sim.** Não sabemos quais periféricos faltam para os exemplos comuns do DevKit V1 (ex.: RMT receive e watchdog não existem; ADC clássico?). | Fase 1: rodar a bateria de exemplos Arduino (Blink, AnalogRead, WiFiClient, WebServer, DHT, SSD1306) e listar o que falha. | medição |
| L2 | **Desempenho no Windows x86_64.** O JIT do esp32sim gera código só para AArch64 (e wasm); em PC Intel/AMD roda o interpretador de blocos. Não sabemos se chega a tempo real. | Fase 1: medir hello_world e WiFiClient no PC (razão tempo emulado/tempo real). Se < 1×, avaliar backend x86_64 para o JIT (contribuição upstream). Parcial em 03/12/2026 (build **debug**, PC Windows x86_64): hello_world do ESP32 clássico a 0,9–1,0× e do ESP32-S3 a 1,7×. Em release (03/12/2026, Windows x86_64, Ryzen 5 4600G): 1,84× no teto de CPU e 22,2× no hello em laço; falta WiFiClient e Linux/arm64 ([13](13-laboratorio-e-desempenho.md)). | medição parcial |
| L6 | **Modelo elétrico** (D6): tensão em ADC e brilho de LED com solver resistivo — precisão aceitável para quais circuitos? | Protótipo na fase 2 com 5 circuitos de referência. | medição |
| L7 | **STM32 / Cortex-M:** usar crate existente de emulação ARM ou escrever núcleo próprio? | Pesquisa quando chegar a v2.x. | decisão |
| L8 | **Nome e logo definitivos.** "emulador-microcontrolador" é o nome do repositório; o executável se chama `emulador-mcu`. | Dono do projeto. | decisão |
| L9 | **Assinatura do executável no Windows** (SmartScreen avisa em exe não assinado). | Antes da v1.0: certificado de código ou distribuir também por winget/scoop. | decisão |
| L10 | **Tamanho da toolchain Arduino** (~500 MB) assusta iniciante. | Avaliar compilação opcional num servidor próprio (sem quebrar o "offline"). | decisão |
| L11 | **ESP-NOW e vários ESP32 no mesmo ar.** A base tem `StationLink` compartilhado; falta confirmar dois chips no mesmo processo. | Fase 3. | medição |
| L12 | **Protoboard no WebKitGTK** (Linux) × WebView2 (Windows): desempenho de SVG com muitas peças e fios pode diferir. | Fase 2: bancada com 50 peças e 100 fios a 60 fps nos dois. Se o Linux não aguentar, desenhar a bancada em canvas/WebGL. | medição |
| L13 | **Porta COM virtual no Windows** (para Arduino IDE gravar no emulador) exige driver de kernel assinado. com0com tem problemas de assinatura no Windows 11. | Começar com TCP/RFC2217 (esptool e PlatformIO aceitam); pesquisar driver assinado de licença livre antes de prometer COM. | medição → decisão |
| L14 | ~~Ponte para a LAN no Windows via Wintun~~ — Wintun é camada 3 e não serve para ponte L2. Substituída por L17. | — | — |
| L17 | **Npcap no Windows**: injeção de quadros com MAC alheio funciona em placas comuns? Instalação "sem admin" dele basta? Licença: não redistribuível sem OEM (o app só orienta). | Fase 3: protótipo de ponte com cabo e com Wi-Fi. | medição |
| L18 | **MAC-NAT em Wi-Fi**: DHCP do roteador com MAC do PC e *client-id* do ESP32 — quantos roteadores domésticos dão IP separado? | Testar em 3–4 roteadores comuns (TP-Link, Intelbras, roteador de operadora). | medição |
| L19 | **Hotspot real**: API de Hotspot Móvel do Windows aceita SSID/senha arbitrários e conexão sem internet? Quais placas Wi-Fi no Linux fazem AP + cliente ao mesmo tempo? | Fase 5+. | medição |
| L20 | **Ponte BLE** com o adaptador do PC (Windows tem API de periférico GATT; Linux via BlueZ). | Fase 4+. | medição |
| L22 | **Custo real por ESP32** (CPU e memória) em firmware IoT típico, ocioso e a 100%, em x86_64 e arm64 — define quantos cabem e recalibra as metas de [13](13-laboratorio-e-desempenho.md). | Fase 1: `cargo bench` com os cenários fixos. Medido em 03/12/2026 (Windows x86_64): 16,4 MB por ESP32, ocioso 3,35 % de um núcleo (meta < 1 % não atingida), IoT 4,5 %; faltam 20/100 ESP32 IoT, Linux x86_64 e arm64 (depende da primeira execução do CI). | medição parcial |
| L23 | **ESP-NOW com placas físicas**: quais adaptadores Wi-Fi USB fazem monitor + injeção no Linux; no Windows provavelmente inviável. | Pesquisa + teste com 1–2 adaptadores. | medição |
| L24 | **Vários ESP32 no mesmo processo no esp32sim**: estado global, custo de cada instância, compartilhamento de ROM/código entre clones. | Fase 1–3; contribuir upstream ([ES#305](https://github.com/mikroverk/esp32sim/issues/305)). 4 chips em paralelo medidos em 03/12/2026 (`desempenho`, [13](13-laboratorio-e-desempenho.md)); falta 20 e 100. | medição parcial |
| L25 | **Tinkercad**: existe exportação do circuito em formato aberto (ex.: `.brd`)? Se não, só o código. | Testar uma exportação real. | medição |
| L26 | **Formato de projeto do Velxio**: estável/documentado? | Ler o código (só para entender o formato; nada copiado — AGPL). | medição |
| L27 | **UART1 e UART2 do ESP32 não saem pela fachada.** O esp32sim só captura a UART0 (`console.uart0`); `uart_ler(1\|2)` devolve "não suportado". Entrada (`uart_escrever`) funciona nas três. | Ler o buffer de TX das UARTs 1 e 2 no `Bus` do esp32sim (ou PR que exponha a captura) e ligar no `uart_ler`. 03/12/2026: o esp32sim já entrega cada byte de qualquer UART por `BoardModel::uart_tx` (com porta, pinos e baud) e aceita bytes de volta por `uart_rx`, mas só com `uses_uart_pins = true`, que no clássico desliga o salto do tempo ocioso (`mcus/esp32/src/ocioso.rs`). Caminho: ligar a captura sob demanda (peça UART/GPS na bancada ou aba da UART aberta) no `PlacaRmt` de `src/rmt.rs`. | medição |
| L28 | **Pinos dedicados da placa.** `devkit-v1` só define flash e PSRAM; o LED da placa (GPIO2) e o botão BOOT (GPIO0) ainda não são peças nem pinos nomeados. | Fase 2 (bancada): tabela de pinos por placa. | medição |
| L29 | **ELF com segmentos de flash no ESP32 clássico** usa o bootloader e as partições padrão embutidos (ESP-IDF 5.5.4, 4 MB). Layout com partições próprias (OTA, SPIFFS grande) só entra pela imagem inteira ou pelos três arquivos. | Aceitar `--particoes` junto de ELF quando alguém precisar. | decisão |
| L21 | **Modo Simulação** com rede real: pacotes da ponte não são determinísticos — pausar o relógio com a LAN real ligada exige *buffer* e aviso. | Fase 3. | decisão |
| L15 | **Antivírus no Windows** deixa a compilação Arduino muito lenta e pode marcar o emulador (JIT gera código em tempo de execução). | Medir com Defender ligado; documentar exclusão opcional; assinar o executável (L9). | medição |

## Limites que não serão fechados (inerentes a emulador)

Registrados para responder "faz tudo que a placa real faz?" com honestidade:

- O rádio é virtual: alcance, RSSI, colisão e perda são **modelados** pelo crate `radio`
  (distância no Mapa, perda de percurso log-distância, sorteio), não medidos; sem multipercurso,
  desvanecimento, ruído de outros aparelhos nem erro de bit.
- Consumo de energia, deep sleep com corrente real, brownout por fonte fraca.
- Ruído e não linearidade do ADC real; tolerância de componentes.
- Temporização em nível de nanossegundo sob carga (o emulador é preciso em instruções, não em
  ciclos de barramento/cache).
- Periférico não emulado = firmware que depende dele não funciona até alguém escrever o modelo.

## Resolvidas

| # | Resolução | Data |
|---|---|---|
| L16 | **ESP8266**: o esp32sim fixado já traz o perfil `Lx106` (call0, sem janelas, sem JIT) do `xtensa-lx7`; serve inteiro como CPU. A máquina não existe lá (issue #214) e foi feita por nós em `mcus/esp8266` (fase 6): UART0/1, GPIO0..16, FRC1/FRC2, SPI0 + flash (XIP), imagem `0xE9`, ELF e ~55 funções da ROM em Rust. Os periféricos do ESP8266 são bem diferentes dos do ESP32 (outro mapa, FRC em vez de TIMG, GPIO16 no RTC). A ROM do ESP8266 não tem fonte com licença livre: boot direto. SDK NONOS/Arduino depende de serviços da ROM (`ets_run`, `ets_timer_*`, `ets_isr_attach`) e do Wi-Fi binário; ainda não roda (ver `mcus/esp8266/README.md`). | 03/12/2026 |
| L1 (parcial) | O ELF de app passou a ser aceito (fase 1, `f1-nucleo`): só RAM roda direto; com flash vira imagem de app. A flash persiste em arquivo e o trace de GPIO sai datado. Falta ainda a bateria de exemplos Arduino. | 03/12/2026 |
| L3 | O esp32sim compila no Windows (MSVC, Rust 1.96) sem mudar nada: só os crates do chip, sem dependência externa nenhuma. Build debug do zero de `mcu-esp32` em 35 s com `-j 2`. Roda o hello_world do ESP32 clássico byte a byte igual à saída de ouro do esp32sim. | 03/12/2026 |
| L4 | Peças `.wasm` saíram do projeto (D18); o formato de peças do esp-emulator deixa de importar. Peças de terceiros = declarativas (JSON/SVG) ou Rust. | 03/12/2026 |
| L12 (parcial) | Interface com SVG: bancada com ~1.000 elementos (protoboard + placa + peças + fios) renderiza bem no navegador; medir com 50 peças/100 fios na fase 2. | 03/12/2026 |
| L5 | O esp32sim emula o controlador BLE **no nível de pacote HCI, sem RF** (`esp_soc::ble::Controller`, atrás da VHCI no ESP32 clássico/S3/C3 e de um remendo do NimBLE no C6; no C3 há ainda um controlador experimental no nível de registrador, `--ble full`). Liga com `enable_ble(elf)` quando o ELF tem os símbolos do controlador; nossa fachada `mcus/esp32` ainda não chama. Só LE, um enlace ACL com o par virtual, MTU 23, sem pareamento nem criptografia de sessão; o esp32sim diz que isso basta para os exemplos Arduino (Bluedroid) — não verificado aqui com firmware. **HCI virtual entre dispositivos é viável** para anúncio/varredura: embrulhando o `Controller` (é `HciController`) dá para ler o que o firmware anuncia na fila `to_peer` do `Link` e entregar os vizinhos com `Session::set_nearby` (viram "LE Advertising Report" ADV_SCAN_IND + SCAN_RSP). Provado em `radio/testes/ble_esp32sim.rs` com dois controladores do esp32sim e o `Ar` decidindo pela distância. Conexão GATT entre dois ESP32 emulados **não** cabe hoje (o relato é "não conectável" e cada controlador só conecta ao par virtual); fica pendente. Ligação com a execução: Onda B ([progresso](progresso/f4-radio.md)). | 03/12/2026 |
