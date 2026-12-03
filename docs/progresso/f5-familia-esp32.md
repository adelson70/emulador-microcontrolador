# Progresso: f5-familia-esp32 (ESP32-S3, C3 e C6)

Ramo `fase/f5-familia-esp32`, 03/12/2026.

## O que foi feito

- **Boot direto do S3 corrigido.** O hello_world do S3 só com o app parava em *Unhandled debug
  exception* (BREAK na DoubleExceptionVector). Causa: o `boot_app` do esp32sim deixa zerada a
  área de salvamento do quadro de quem chamou `call_start_cpu0`; na 8ª chamada aninhada o
  `WindowOverflow8` lê ali o SP de baixo, acha zero e grava em `0xffffffe0`. A fachada
  (`Esp32::boot_direto`, `mcus/esp32/src/lib.rs`) enche 1 KiB abaixo da pilha inicial com o
  topo da pilha. Também grava em `RTC_CNTL_STORE4` (`0x600080C0`) o valor `0x00280028` que o
  bootloader grava (o app avisava "invalid RTC_XTAL_FREQ_REG"). A correção de verdade é um PR no
  esp32sim (D2); ver pendências.
- **S3 com placa "none".** O padrão do esp32sim para o S3 é o kit Atech (tela e botões ligados a
  pinos). Agora a placa do esp32sim é `none`, como a DevKitC-1.
- **ESP32-C3 e ESP32-C6 (RISC-V).** O esp32sim emula os dois (núcleo `riscv-rv32`, marcados
  *draft*). Entraram os crates `esp32c3` e `esp32c6` (mesmo commit fixado). `Chip` ganhou
  `Esp32C3`, `Esp32C6` e `CHIPS`; frequência (160 MHz), núcleos (1) e UARTs (2) vêm do chip.
  ROMs com SHA-256 fixo (`rom.rs`); o download extrai as quatro. Placas `c3-devkitm-1` (4 MB) e
  `c6-devkitc-1` (8 MB). App sozinho e ELF são recusados com mensagem clara nos dois.
- **Catálogo do laboratório** (`laboratorio/src/catalogo.rs`): dispositivos
  `esp32-s3-devkitc-1`, `esp32-c3-devkitm-1`, `esp32-c6-devkitc-1`, com a pinagem real dos
  conectores J1/J3 dos guias da Espressif. Novo `DetalhesPlaca` por placa: LED (e se é RGB),
  botão BOOT, console, I2C padrão, pinos só de entrada, ADC2, strapping e pinos já usados. Vai
  no JSON do catálogo (`detalhes`). Apelidos: `4`, `IO4`, `D4`, `TX`, `RX`, `LED`, `RGB`, `BOOT`,
  `EN`, `VIN`.
- **Avisos elétricos por chip** (`laboratorio/src/circuito.rs`): o aviso de strapping sai da
  tabela da placa (GPIO12 no clássico; GPIO45/GPIO0/GPIO46 no S3; GPIO9/8/2 no C3; GPIO9/8 no
  C6). Só entrada, ADC2 e I2C do SSD1306 seguem a placa. Aviso novo (info) para pino já usado
  (USB nativo, console).
- **Bancada** (`app/ui/app.js`): a placa é desenhada a partir do catálogo (`desenharPlaca`):
  pinos, serigrafia (número do GPIO, TX/RX), módulo com o nome do chip, LED/RGB e botão BOOT.
  O DevKit V1 continua com o mesmo desenho e as mesmas posições de pino.
- **Testes de ouro** (`mcus/esp32/testes/ouro.rs`): `hello_world_s3` (igual byte a byte ao ouro
  do esp32sim), `hello_world_s3_boot_direto`, `hello_world_c3`, `hello_world_c6`. Firmwares em
  `testes/hello-{s3,c3,c6}/` com `NOTICE.txt`.
- **Docs:** `mcus/esp32/README.md` (chips, placas, avisos, boot direto, limites),
  `THIRD_PARTY_LICENSES` e `docs/07` (firmwares novos e crates do esp32sim).

## Como testar

```
cargo test -p mcu-esp32 --test ouro      # 4 hellos; precisa das ROMs (o `rodar` baixa)
cargo test -p laboratorio                 # pinagem, apelidos, strapping por chip
emulador-mcu rodar mcus/esp32/testes/hello-s3/app.bin --chip esp32s3 --segundos 3      # boot direto
emulador-mcu rodar mcus/esp32/testes/hello-c3/app.bin --bootloader mcus/esp32/testes/hello-c3/bootloader.bin \
  --particoes mcus/esp32/testes/hello-c3/particoes.bin --chip esp32c3 --segundos 3
```

No app: adicionar "ESP32-S3-DevKitC-1" no Mapa, abrir a bancada, carregar o hello do S3 e
executar. Ligar um fio de `45` a `3V3` mostra o aviso de strapping em vermelho.

Captura da bancada com o S3 (Obscura): `f5-familia-esp32-bancada-s3.png`.

## Verificado

- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`: limpos.
- `cargo test --workspace`: tudo passa (450 testes); os 4 de ouro rodaram com as ROMs
  presentes (nenhum "PULADO").
- Laboratório pela API (`/api/comando`, porta 4923): S3 com os três arquivos e S3 só com o app
  chegam ao "Hello world!", sem "Guru Meditation" e sem aviso de cristal.
- Bancada no Obscura: S3 (44 pinos), C3 (30), C6 (32) e DevKit V1 (30) desenhados.
- CLI em debug: S3 boot direto a ~1,7× do tempo real; C3 a ~0,10×; C6 a ~0,15×.

## O que falta

- **C3 e C6 no laboratório:** `execucao/src/firmware.rs` (`criar_por_chip`) só aceita `esp32` e
  `esp32s3`; falta uma linha para `esp32c3`/`esp32c6`. Ficou fora da fronteira desta fase. Hoje a
  placa aparece e os avisos funcionam, mas carregar firmware dá "chip desconhecido".
- **ADC por placa:** `execucao/src/bancada.rs` (`adc_do_pino`) conhece só o mapa do clássico.
  No S3 o ADC1 é GPIO1–10; no C3, GPIO0–4; no C6, GPIO0–6.
- **Textos de ajuda:** CLI (`--chip`) e descrições das ferramentas MCP ainda citam só
  `esp32`/`esp32s3` e as placas antigas (`docs/14` junto).
- **PR no esp32sim (D2):** área de salvamento no `boot_core` e `RTC_CNTL_STORE4` no formato do
  IDF 5.5 no `preset_after_bootloader`. Quando entrar, tirar o remendo de `boot_direto`.
- **RISC-V:** sem ELF e sem boot direto no app (C3/C6). Em debug rodam a ~0,1× do tempo real.
- **LED RGB da placa:** desenhado, mas não acende (o WS2812 da placa não é peça ligada ao pino).
- **Licença dos firmwares novos:** o esp32sim não traz NOTICE para os hellos S3/C3/C6. Supomos as
  mesmas bibliotecas do hello clássico, sem conferir no mapa de ligação.
- **docs/08 e docs/09** não foram alterados (fora da fronteira): a fase e os crates novos do
  esp32sim entram lá na integração.
- Fora da fronteira, mas necessário: ajustei o teste `uno_e_pico_tem_bancada_com_os_proprios_pinos`
  em `laboratorio/src/lib.rs` (contava 3 placas; agora são 6).
