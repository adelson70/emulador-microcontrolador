# 09 — Arquitetura

Estrutura planejada. Nada disso existe ainda (fase 0); este doc é o mapa para a fase 1 em diante
e deve ser atualizado junto com o código.

## O que já existe (03/12/2026)

```
emulador-microcontrolador/
├── Cargo.toml            workspace
├── laboratorio/          modelo (Laboratorio, Dispositivo, Peca, Fio, Link), catálogo, comandos,
│                         rede (DHCP/sub-redes/MAC), circuito (netlist + avisos) — sem E/S
├── servidor/             app local: estado + desfazer + salvar, rotas HTTP, WebSocket, espera da
│                         animação do agente, proteção de Host/Origin; embute app/ui
├── mcp/                  servidor MCP stdio (JSON-RPC), 23 ferramentas = comandos
├── importar/             importadores (D19): wokwi.rs (diagram.json → ESP32 + bancada), fritzing.rs
│                         (só inventário), zip.rs (leitor mínimo); deps miniz_oxide e roxmltree;
│                         testes/ com diagramas próprios
├── mcus/esp32/           crate mcu-esp32: fachada `Esp32` sobre o esp32sim (ESP32, ESP32-S3),
│                         ROMs (achar/baixar com SHA-256), detecção do firmware; testes/ de ouro
├── app/cli/              binário emulador-mcu (abrir | mcp | rodar)
├── app/ui/               index.html, app.js, estilo.css (Mapa, Bancada, cursor do agente)
├── exemplos/             laboratorio-iot.json
├── site/                 site do projeto (GitHub Pages, workflow site.yml)
├── assets/               logo em SVG
└── .github/workflows/    release.yml (executáveis Windows/Linux por tag v*), site.yml
```

Rodar: `cargo run -p emulador-mcu -- abrir exemplos/laboratorio-iot.json`. Testes: `cargo test --workspace`.

### `mcus/esp32` (fase 1)

Fachada nossa, em português, que esconde o `Machine<S: Soc>` do esp32sim. Trocar o commit fixado
não muda quem usa o crate.

```rust
let mut mcu = Esp32::novo(Chip::Esp32);          // ou Chip::Esp32S3
mcu.carregar_rom(&elf)?;                          // rom::localizar / rom::baixar
mcu.carregar_firmware(&imagem_flash)?;            // ou carregar_partes(boot, particoes, app)
mcu.rodar_por(Duration::from_secs(3));            // ou rodar_ciclos(n); devolve Estado
mcu.uart_saida();  mcu.uart_escrever(b"...");     // UART0
mcu.gpio_ler(2);   mcu.gpio_definir(0, false);  mcu.gpio_soltar(0);
```

Ainda não implementa o trait `Microcontrolador` (abaixo): ele nasce quando o laboratório passar a
rodar o chip.

O resto deste documento é o **plano** para as próximas fases.

## Pastas (plano)

```
emulador-microcontrolador/
├── Cargo.toml              workspace; cada família é uma feature do executável
├── nucleo/                 traits e tipos comuns a todos os chips
│   ├── microcontrolador.rs   trait Microcontrolador (passo, reset, pinos, serial, rede)
│   ├── pino.rs               Nivel, Direcao, EventoPino, PinoId
│   ├── tempo.rs              relógio emulado, agendador, ritmo tempo real/máximo
│   └── firmware.rs           carregar .bin/.elf/trio, detectar formato
├── mcus/                   UMA PASTA POR FAMÍLIA
│   ├── esp32/                adaptador sobre o esp32sim (ESP32, S3, C3, C6…)
│   │   ├── placas/             devkit-v1.rs, esp32dev-38.rs, s3-devkitc.rs…
│   │   └── README.md           o que é emulado, limites, como adicionar placa
│   ├── avr/                  (fase 6) ATmega328P/2560, port do avr8js
│   └── rp2040/               (fase 7) port do rp2040js
├── circuito/               netlist, solver digital + resistivo, avisos elétricos
├── pecas/                  peças nativas (uma por arquivo) + carregador de peças declarativas (JSON/SVG)
├── rede/                   modos Isolada/NAT/Publicada/Ponte/Hotspot (D15), roteador e switch
│   │                         virtuais, redirecionamento de porta, mDNS, pcap, falhas, MAC-NAT
│   └── auxiliar/             binário mínimo com privilégio (raw socket/TAP/Npcap) que só troca
│                             quadros com a placa de rede do PC; o app fala com ele por socket local
├── simulacao/              modo Simulação (D14): fila de eventos, passo a passo, filtros
├── laboratorio/            agendador multi-dispositivo, janelas de sincronização, clones,
│                           gravação em lote, roteiros de cenário, monitor de recursos
├── benches/                cenários de desempenho (1 ocioso, 1 IoT, 1 a 100%, 20 e 100 IoT)
├── compilador/             integração arduino-cli / idf.py / pio / cargo, download sob demanda
├── importar/               importadores (Wokwi, Velxio, Fritzing, SimulIDE, PlatformIO…) e exportadores (D19)
├── app/
│   ├── cli/                  binário emulador-mcu (sem tela)
│   └── desktop/              Tauri 2: src-tauri (Rust) + ui/ (TypeScript, wokwi-elements, Monaco;
│                             telas Mapa e Bancada)
├── exemplos/               projetos prontos (Blink, WebServer, MQTT, DHT22…)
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
- **Rede:** a pilha de NAT do esp32sim, com sockets do sistema.
- **Interface:** thread principal do Tauri; recebe estado por canal, nunca bloqueia a emulação.
