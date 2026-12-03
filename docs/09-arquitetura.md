# 09 — Arquitetura

Estado real do workspace em 03/12/2026 (depois da integração final: auditoria e docs/site) e, mais abaixo, o **plano** das
pastas que ainda não existem. Atualizar junto com o código.

## O que já existe (03/12/2026)

```
emulador-microcontrolador/
├── Cargo.toml            workspace (18 membros)
├── nucleo/               trait Microcontrolador + tipos comuns, sem dependências e sem E/S:
│                         tempo.rs (Instante, Relogio, D13), pino.rs (PinoId, Nivel, EventoPino),
│                         firmware.rs (Firmware, FormatoFirmware), erro.rs, microcontrolador.rs
├── laboratorio/          modelo (Laboratorio, Dispositivo, Peca, Fio, Link), catálogo, comandos,
│                         rede (DHCP/sub-redes/MAC), circuito (netlist + avisos) — sem E/S
├── servidor/             app local: estado + desfazer + salvar, rotas HTTP, WebSocket, espera da
│                         animação do agente, proteção de Host/Origin e segredo por sessão
│                         (sessao.rs: chave, cookie/Bearer, pasta privada do usuário);
│                         embute app/ui;
│                         exec.rs: sessões de execução por dispositivo, mensagem WS `execucao`,
│                         esboço do editor gravado em <pasta privada>/esbocos/;
│                         rede_lab.rs: ações rede_estado/rede_publicar/eventos/
│                         simulacao, mensagem WS `rede` (100 ms), tarefa que anda a rede;
│                         aula.rs: aula_abrir/aula_corrigir/aula_fechar e sessao_gravar/
│                         sessao_parar/sessao_reproduzir sobre o crate `sessao`;
│                         App::novo bloqueia a própria porta na rede do lab (EMU-SA-01);
│                         testes/seguranca_rede.rs, testes/aula_sessao.rs
├── execucao/             firmware rodando no laboratório: mcu.rs (trait McuLigado sobre
│                         Microcontrolador), adaptadores esp32.rs, avr.rs, rp2040.rs; bancada.rs
│                         (chip ↔ netlist ↔ eletrica + pecas, fila de eventos, sondas, captura
│                         de tela); sessao.rs (uma thread por dispositivo, troca quadros com a
│                         rede a cada 1 ms emulado); firmware.rs; rede_lab.rs (RedeLaboratorio:
│                         uma rede::Rede por roteador Wi-Fi do Mapa;
│                         bloquear_porta_do_pc / portas_pc_bloqueadas)
├── rede/                 rede virtual (D15), movida por Rede::avancar(instante_us): switch,
│                         wifi (802.11 ↔ Ethernet), gateway (NAT com smoltcp, portas publicadas),
│                         dhcp, dns, relay, pilha, servico, estacao (PC virtual), http, mqtt,
│                         espnow, eventos (JSON para o modo Simulação), pcap (captura .pcap), simulacao.rs (switch
│                         retém quadros do filtro; passo a passo), ponte (feature `ponte`:
│                         Npcap/AF_PACKET; wpcap.dll só de %SystemRoot%\System32). Ligada à
│                         execução por execucao/src/rede_lab.rs. Segurança do NAT: o
│                         destino_real (gateway.rs) recusa 127.x e as portas de
│                         ConfigRede::portas_pc_bloqueadas (Rede::bloquear_porta_pc);
│                         MAX_REMETENTES_UDP = 256 por porta UDP publicada
├── mcp/                  servidor MCP stdio (JSON-RPC), 42 ferramentas (13 de execução, 5 de rede
│                         e Simulação)
├── importar/             importadores (D19): wokwi, fritzing (.fzz/.fz), simulide, arduino,
│                         platformio, placas, exportar (diagram.json do Wokwi e netlist KiCad),
│                         projeto (arquivo .zip do laboratório), zip.rs (leitor e gravador
│                         mínimos, deflate + CRC-32); testes/ com arquivos próprios por formato
├── eletrica/             solver elétrico (D6), sem dependências: análise nodal + iteração de
│                         estados (LED, NPN, MOSFET-N), avisos, resolver_com por evento.
│                         Usado pela bancada de `execucao`
├── pecas/                comportamento das peças: trait Peca, decodificadores I2C/SPI, DHT22,
│                         HC-SR04, SSD1306, LCD I2C, servo, NeoPixel, MPU6050, buzzer, relé,
│                         botão, analógicas, SD, L298N, motor DC, passo (28BYJ-48, A4988), touch,
│                         encoder, teclado 4x4, 7 segmentos, BME280, DS18B20, GPS; UART e 1-Wire
│                         genéricos; declarativa.rs (peças JSON + SVG do usuário, D7); radio/
│                         (SX1276, nRF24L01+ sobre o crate `radio`); `Banco` de teste. Usado pela
│                         bancada de `execucao`
├── radio/                o "ar" dos rádios virtuais, sem dependências: alcance (RSSI por
│                         distância), colisão, perda com semente, tempo no ar de LoRa/nRF24/BLE
├── sessao/               gravar e reproduzir sessão (`Ensaio` num relógio emulado único,
│                         `*.sessao.json`) e modo aula (`Roteiro` com checagens e nota 0–100)
├── compilar/             arduino-cli e mklittlefs sob demanda (SHA-256 fixado), núcleo por projeto,
│                         dicas em pt-BR, LittleFS
├── desempenho/           medir | adotar | listar e cargo bench (8 cenários); linha de base em
│                         docs/desempenho
├── mcus/esp32/           crate mcu-esp32: `Esp32` sobre o esp32sim, implementa `Microcontrolador`;
│                         chips ESP32, S3, C3 e C6 (RISC-V, crates esp32c3/esp32c6 do esp32sim);
│                         placas, flash em arquivo, ELF, trace de GPIO, ROMs com SHA-256;
│                         rede.rs: gancho de quadros Ethernet crus (modo relé do esp32sim)
├── mcus/esp8266/         crate mcu-esp8266: Lx106 sobre o esp32sim, UART, GPIO, FRC1/2, SPI0 +
│                         flash, imagem 0xE9 e ELF, funções da ROM em Rust (boot direto), placas
│                         NodeMCU, D1 mini e ESP-01
├── mcus/avr/             crate mcu-avr: ATmega328P e ATmega2560 (port do avr8js; `McuAvr` por
│                         `Modelo`), SPI, TWI, watchdog, comparador; o adaptador para o trait fica
│                         em execucao/src/avr.rs (Uno e Mega)
├── mcus/rp2040/          crate mcu-rp2040: RP2040 (port do rp2040js), dois núcleos, PIO, DMA, PWM,
│                         ADC, I2C, SPI, RTC; .bin, .uf2 e ELF; bootrom B2 sob demanda (SHA-256);
│                         firmware/ (fontes Rust dos firmwares de teste, fora do workspace) e
│                         dados/firmware/*.elf. API própria (`Rp2040`); o adaptador fica em
│                         execucao/src/rp2040.rs
├── app/cli/              binário emulador-mcu (abrir | mcp | rodar [--chip atmega328p|rp2040|esp8266] |
│                         compilar)
├── app/ui/               index.html, app.js (Mapa, Bancada, placas, cursor do agente), execucao.js
│                         (barra de execução, Serial, Plotter, Lógica, Compilação, peças vivas),
│                         editor.js (editor C/C++ próprio), simulacao.js (modo Simulação),
│                         estilo.css; testes/ (roteiro no Obscura)
├── exemplos/             laboratorio-iot.json, rede-wifi-apsta/, webserver/, mqtt/,
│                         uno-pisca-servo/ (Uno: LED no D13 + servo no D9)
├── site/                 site do projeto (GitHub Pages, workflow site.yml); telas em site/img
│                         tiradas com o Obscura (docs/progresso/docs-site/telas-site.mjs)
├── docs/seguranca/       resultado das auditorias security-audit (auditoria-03-12-2026.md)
├── assets/               logo em SVG
└── .github/workflows/    ci.yml (fmt, clippy, testes, desempenho: Windows, Linux x86_64 e arm64),
                          release.yml (executáveis por tag v*), site.yml
```

Dependências entre crates: `mcu-esp32` → `nucleo`; `execucao` → `nucleo`, `laboratorio`,
`eletrica`, `pecas`, `mcu-esp32`, `mcu-avr`, `mcu-rp2040`, `rede`; `servidor` → `laboratorio`,
`importar`, `execucao`, `compilar`, `rede`; `mcp` → `servidor`, `laboratorio`, `execucao`, `mcu-esp32`; `emulador-mcu`
(app/cli) → `nucleo`, `mcu-esp32`, `compilar`, `servidor`, `laboratorio`, `mcp`, `execucao`;
`importar` e `pecas` → `laboratorio`; `desempenho` → `mcu-esp32`, `laboratorio`. `rede` não
depende de outro crate do workspace; `execucao` e `servidor` dependem dele (integração 3).
`mcu-esp32` usa os crates `esp-soc`, `esp32`, `esp32s3`, `esp32c3`, `esp32c6`, `esp-periph` e
`emu-core` do esp32sim (mesmo commit fixado; `riscv-rv32` vem junto pelo C3/C6).

Rodar: `cargo run -p emulador-mcu -- abrir exemplos/laboratorio-iot.json`. Testes: `cargo test --workspace`.

### `nucleo` e o trait `Microcontrolador` (real)

O trait **implementado** difere do rascunho abaixo: não há `Serial`/`Rede` como traits, e o laço é
`executar_ate` + `eventos_pino`.

```rust
pub trait Microcontrolador {
    fn info(&self) -> InfoMcu;
    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro>;
    fn reset(&mut self);
    fn agora(&self) -> Instante;
    fn executar_ate(&mut self, ate: Instante) -> Estado;
    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro>;
    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro>;
    fn pino_ler(&self, pino: PinoId) -> Option<Nivel>;
    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro>;
    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro>;
    fn observar_pinos(&mut self, ligado: bool);
    fn eventos_pino(&mut self) -> Vec<EventoPino>;
    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro>;
    fn analogico_ler(&self, pino: PinoId) -> Option<u16>;
    fn persistir(&mut self) -> Result<(), Erro> { /* padrão: nada */ }
}
```

Implementam o trait: `mcus/esp32` (`Esp32`) e os adaptadores de `execucao` (`Esp32Ligado`, `Avr`,
`Pico`). `execucao::McuLigado` estende o trait com o modo de cada pino e o `vdd`, que a bancada usa
para resolver o circuito. O `Nivel` do `eletrica` é próprio e a bancada o converte para o do
`nucleo`. Também diverge do
rascunho o trait `Peca` de `pecas` (sem `DefPino`, `CtxPeca` e `Barramento`; recebe níveis
resolvidos dos nós e devolve o que passa a dirigir).

### `mcus/esp32` (fase 1)

Fachada nossa, em português, que esconde o `Machine<S: Soc>` do esp32sim. Trocar o commit fixado
não muda quem usa o crate.

```rust
let mut mcu = Esp32::novo(Chip::Esp32);          // ou Esp32S3, Esp32C3, Esp32C6
mcu.carregar_rom(&elf)?;                          // rom::localizar / rom::baixar
mcu.carregar_firmware(&imagem_flash)?;            // ou carregar_partes(boot, particoes, app)
mcu.rodar_por(Duration::from_secs(3));            // ou rodar_ciclos(n); devolve Estado
mcu.uart_saida();  mcu.uart_escrever(b"...");     // UART0
mcu.gpio_ler(2);   mcu.gpio_definir(0, false);  mcu.gpio_soltar(0);
```

Placas (`devkit-v1`, `esp32-wrover`, `s3-devkitc-1`, `s3-devkitc-1-n16r8`, `c3-devkitm-1`,
`c6-devkitc-1`), flash persistente em
arquivo (`usar_flash_em_arquivo`, `persistir`), ELF e trace de GPIO estão descritos em
[`mcus/esp32/README.md`](../mcus/esp32/README.md).

O resto deste documento é o **plano** para as próximas fases; as pastas que já existem estão
marcadas.

## Pastas (plano; ✅ = já existe)

```
emulador-microcontrolador/
├── Cargo.toml              workspace; cada família é uma feature do executável
├── nucleo/                 ✅ traits e tipos comuns a todos os chips
│   ├── microcontrolador.rs   trait Microcontrolador (passo, reset, pinos, serial, rede)
│   ├── pino.rs               Nivel, Direcao, EventoPino, PinoId
│   ├── tempo.rs              relógio emulado, agendador, ritmo tempo real/máximo
│   └── firmware.rs           carregar .bin/.elf/trio, detectar formato
├── mcus/                   UMA PASTA POR FAMÍLIA
│   ├── esp32/                adaptador sobre o esp32sim (ESP32, S3, C3, C6…)
│   │   ├── placas/             devkit-v1.rs, esp32dev-38.rs, s3-devkitc.rs…
│   │   └── README.md           o que é emulado, limites, como adicionar placa
│   ├── avr/                  ✅ (fase 7) ATmega328P; falta 2560 (adaptador em `execucao/`)
│   └── rp2040/               ✅ (fase 8) port do rp2040js (adaptador em `execucao/`)
├── circuito/               netlist, solver digital + resistivo, avisos elétricos
│                           (✅ solver em `eletrica/`; netlist e avisos em `laboratorio/`)
├── pecas/                  ✅ peças nativas (uma por arquivo) + carregador de peças declarativas (JSON/SVG)
├── rede/                   ✅ modos Isolada/NAT/Publicada/Ponte/Hotspot (D15), roteador e switch
│   │                         virtuais, redirecionamento de porta, mDNS, pcap, falhas, MAC-NAT
│   │                         (✅ até Publicada + ponte em feature + pcap.rs; falta mDNS, falhas, MAC-NAT)
│   └── auxiliar/             binário mínimo com privilégio (raw socket/TAP/Npcap) que só troca
│                             quadros com a placa de rede do PC; o app fala com ele por socket local
├── simulacao/              modo Simulação (D14): fila de eventos, passo a passo, filtros
│                           (✅ em `rede/src/simulacao.rs` + `servidor/src/rede_lab.rs` + `app/ui/simulacao.js`)
├── laboratorio/            agendador multi-dispositivo, janelas de sincronização, clones,
│                           gravação em lote, roteiros de cenário, monitor de recursos
├── benches/                ✅ (como `desempenho/`) cenários de desempenho (1 ocioso, 1 IoT, 1 a 100%, 20 e 100 IoT)
├── compilador/             ✅ (como `compilar/`; falta idf.py/pio/cargo) integração arduino-cli / idf.py / pio / cargo, download sob demanda
├── importar/               ✅ importadores (Wokwi, Velxio, Fritzing, SimulIDE, PlatformIO…) e exportadores (D19)
├── app/
│   ├── cli/                  binário emulador-mcu (sem tela)
│   └── desktop/              Tauri 2: src-tauri (Rust) + ui/ (TypeScript, wokwi-elements, Monaco;
│                             telas Mapa e Bancada)
├── exemplos/               ✅ projetos prontos (Blink, WebServer, MQTT, DHT22…; hoje rede-wifi-apsta,
│                           webserver, mqtt e uno-pisca-servo)
├── testes/                 testes de ouro (saída serial/trace esperados)
└── docs/
```

Um único binário: `app/desktop` (com tela) aceita os mesmos subcomandos de `app/cli` quando
chamado com argumentos, então o usuário baixa um arquivo só.

## Traits centrais (rascunho)

```rust
/// Um microcontrolador emulado. Cada pasta em mcus/ implementa isto.
pub trait Microcontrolador {
    fn info(&self) -> InfoMcu;                       // nome, família, placas suportadas
    fn carregar(&mut self, fw: &Firmware) -> Result<()>;
    fn reset(&mut self);
    /// Avança até `ate` (tempo emulado); devolve os eventos de pino ocorridos.
    fn executar(&mut self, ate: Instante, saida: &mut Vec<EventoPino>) -> Estado;
    /// O circuito muda o nível/tensão de um pino (botão, sensor…).
    fn aplicar_pino(&mut self, pino: PinoId, valor: ValorPino);
    fn serial(&mut self, porta: u8) -> &mut dyn Serial;
    fn rede(&mut self) -> Option<&mut dyn Rede>;
}

/// Uma peça na protoboard.
pub trait Peca {
    fn pinos(&self) -> &[DefPino];
    fn ao_mudar_pino(&mut self, pino: usize, valor: ValorPino, ctx: &mut CtxPeca);
    fn barramento(&mut self) -> Option<Barramento<'_>>; // I2C/SPI/UART/1-Wire
    fn estado_visual(&self) -> EstadoVisual;           // brilho, texto, framebuffer…
}
```

## Caminho de um sinal: `digitalWrite(2, HIGH)` até o LED acender

1. O firmware escreve no registrador `GPIO_OUT_W1TS` — instrução Xtensa executada pelo esp32sim.
2. O modelo de GPIO do esp32sim emite um evento de pino; o adaptador `mcus/esp32` o converte em
   `EventoPino { pino: GPIO2, valor: Alto, t }`.
3. `circuito` recalcula o nó ligado ao GPIO2: fonte 3,3 V → resistor 220 Ω → LED → GND; o solver
   resistivo dá a corrente (~6 mA).
4. A peça LED recebe a corrente, vira `EstadoVisual::Brilho(0.6)`.
5. A camada Tauri envia o estado para a interface (lote a cada quadro, ~60 Hz); o SVG do LED acende.

No sentido contrário (botão apertado → `digitalRead`), a interface manda o evento, o `circuito`
resolve o nó (pull-up interno puxado a GND) e chama `aplicar_pino` no microcontrolador.

## Threads

- **Emulação:** cada microcontrolador é uma tarefa num pool de threads do tamanho dos núcleos;
  ocioso não ocupa thread; regimes sincronizado (janelas) e tempo real (D16, [13](13-laboratorio-e-desempenho.md)).
- **Circuito:** na mesma thread do MCU (evita latência); com vários MCUs, sincronizados por
  instante.
- **Rede:** crate `rede` (smoltcp no roteador, sockets do sistema no NAT), avançado pelo mesmo
  relógio emulado (`Rede::avancar`). Hoje (03/12/2026) cada execução roda numa thread por
  dispositivo (`execucao/src/sessao.rs`) e troca quadros com a rede a cada 1 ms emulado; sem
  sessão trocando quadros, uma tarefa do servidor anda a rede pelo relógio do PC. O pool e os
  regimes de tempo ainda são plano.
- **Interface:** thread principal do Tauri; recebe estado por canal, nunca bloqueia a emulação.
