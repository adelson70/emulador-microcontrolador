# mcus/esp32 — família ESP32

Crate `mcu-esp32`. Roda firmware real de ESP32 sobre o núcleo do
[esp32sim](https://github.com/mikroverk/esp32sim) (MIT, decisão D2).

## Núcleo

- Dependência Git fixada no commit `8d018ca9831631fbd5aa3f0065084d013f851769` (03/12/2026,
  v0.4.0). Trocar de commit = mudar o `rev` em `Cargo.toml` e rodar os testes de ouro.
- Só os crates do chip: `emu-core`, `esp-periph`, `esp-soc`, `xtensa-lx7`, `esp32`, `esp32s3`,
  `riscv-rv32`, `esp32c3`, `esp32c6`.
  Nada de `cli`, `wasm` ou `wasm-jit` (D18). Os recursos `wasm-*` do `xtensa-lx7` ficam
  desligados; o código wasm só compila para `wasm32`.
- Esses crates não têm dependência externa. Build debug do zero no Windows: 35 s com `-j 2`.
- Correção no núcleo vai primeiro como PR para o esp32sim.

## Chips

| Chip | No esp32sim | Relógio | Aqui |
|---|---|---|---|
| ESP32 (clássico, 2× LX6) | *early* | 240 MHz | boot pela ROM; hello_world igual à saída de ouro |
| ESP32-S3 (2× LX7) | *mature* | 240 MHz | boot pela ROM (hello_world igual ao ouro do esp32sim) e boot direto no app |
| ESP32-C3 (1× RISC-V RV32IMC) | *draft* | 160 MHz | boot pela ROM; hello_world roda (ouro nosso) |
| ESP32-C6 (1× RISC-V RV32IMAC) | *draft* | 160 MHz | boot pela ROM; hello_world roda (ouro nosso) |

O relógio emulado de cada chip conta no `CPU_HZ` do esp32sim (`Chip::frequencia_hz`). Modelo de
placa no esp32sim: módulo puro (`esp32dev` no clássico, `none` no S3 e no C6). No S3 isso
importa: o padrão do esp32sim é o kit Atech, com tela e botões ligados a pinos.

### Boot direto no app do S3

`carregar` com só o app (`.bin` que começa com `0xE9`) dá boot direto em 0x10000, sem ROM de
boot nem bootloader (a ROM ainda é carregada se houver: o app chama funções dela). Até a fase 5
o hello_world do S3 parava em *Unhandled debug exception*. Causa: o `boot_app` do esp32sim deixa
vazia a área de salvamento do quadro de quem chamou o `call_start_cpu0`. Quando as janelas de
registradores dão a volta (8 chamadas aninhadas), o tratador `WindowOverflow8` lê ali o ponteiro
de pilha do quadro de baixo, acha zero, grava em `0xffffffe0` e dá exceção dupla. A fachada
(`Esp32::boot_direto`) enche 1 KiB abaixo da pilha inicial com o topo da pilha e grava em
`RTC_CNTL_STORE4` a frequência do cristal no formato do IDF 5.5 (sem isso, o app avisa
"invalid RTC_XTAL_FREQ_REG"). Correção a propor no `boot_core` e no
`preset_after_bootloader` do esp32sim (D2). No C3 e no C6 o boot direto é recusado (o
esp32sim ainda não o suporta).

## Placas

`--placa` escolhe o chip e o tamanho da flash e da PSRAM (`src/placa.rs`, tabela `PLACAS`).

| `--placa` | Chip | Flash | PSRAM |
|---|---|---|---|
| `devkit-v1` (padrão do ESP32) | ESP32 | 4 MB | — |
| `esp32-wrover` | ESP32 | 4 MB | 4 MB |
| `s3-devkitc-1` (padrão do S3) | ESP32-S3 | 8 MB | 2 MB |
| `s3-devkitc-1-n16r8` | ESP32-S3 | 16 MB | 8 MB |
| `c3-devkitm-1` (padrão do C3) | ESP32-C3 | 4 MB | — |
| `c6-devkitc-1` (padrão do C6) | ESP32-C6 | 8 MB | — |

Placa nova = uma linha em `PLACAS` e o teste `placas_tem_flash_e_psram_proprias` já a confere.

### Placas na bancada

A pinagem de cada DevKit fica no catálogo do laboratório (`laboratorio/src/catalogo.rs`,
`PLACAS` e `DETALHES`), copiada da ordem dos conectores J1 (esquerda) e J3 (direita) nos guias
da Espressif. Pinos repetidos levam sufixo (`3V3_2`, `GND2`…).

| Dispositivo | Chip | Pinos | LED da placa | BOOT | Console (TX/RX) | I2C padrão (SDA/SCL) |
|---|---|---|---|---|---|---|
| `esp32-devkit-v1` | ESP32 | 2×15 | GPIO2 | — (fora do conector) | GPIO1/GPIO3 | GPIO21/GPIO22 |
| `esp32-s3-devkitc-1` | ESP32-S3 | 2×22 | GPIO38 (RGB, v1.1; GPIO48 na v1.0) | GPIO0 | GPIO43/GPIO44 | GPIO8/GPIO9 |
| `esp32-c3-devkitm-1` | ESP32-C3 | 2×15 | GPIO8 (RGB) | GPIO9 | GPIO21/GPIO20 | GPIO8/GPIO9 |
| `esp32-c6-devkitc-1` | ESP32-C6 | 2×16 | GPIO8 (RGB) | GPIO9 | GPIO16/GPIO17 | GPIO23/GPIO22 |

Avisos elétricos por placa (`laboratorio/src/circuito.rs`):

| Placa | Strapping | Só entrada | ADC2 (não lê com Wi-Fi) | Já usados |
|---|---|---|---|---|
| DevKit V1 | GPIO12 alto = erro (flash em 1,8 V) | GPIO34–39 | GPIO2, 4, 12–15, 25–27 | GPIO1/3 (console) |
| S3-DevKitC-1 | GPIO45 alto = erro (VDD_SPI 1,8 V); GPIO0 em GND e GPIO46 alto = alerta | — | GPIO11–20 | GPIO19/20 (USB), 43/44 (console) |
| C3-DevKitM-1 | GPIO9, GPIO8 e GPIO2 em GND = alerta | — | GPIO5 | GPIO18/19 (USB), 20/21 (console) |
| C6-DevKitC-1 | GPIO9 e GPIO8 em GND = alerta | — | — | GPIO12/13 (USB), 16/17 (console) |

Nomes aceitos nos fios: `4`, `IO4`, `D4`, `GPIO4`; `TX`, `RX`; `LED`/`RGB`; `BOOT`; `EN` = `RST`;
`VIN` = `5V`. A interface desenha a placa a partir do catálogo (`desenharPlaca` em
`app/ui/app.js`): pinos, serigrafia, LED e botão BOOT.

## Uso

Pelo trait `nucleo::Microcontrolador` (o que o laboratório usa):

```rust
use mcu_esp32::{rom, Esp32, Placa};
use nucleo::{Firmware, Instante, Microcontrolador, Nivel, PinoId};

let mut mcu = Esp32::da_placa(Placa::buscar("devkit-v1").unwrap());
mcu.carregar_rom(&rom::ler_verificada(chip, &rom::localizar(chip).unwrap())?)?;
mcu.carregar(Firmware::Arquivo(&imagem_flash))?;     // imagem, app ou ELF; ou Firmware::Partes
mcu.observar_pinos(true);                            // liga o trace de GPIO
mcu.executar_ate(Instante::de_ms(3000));             // relógio emulado único (D13)
print!("{}", String::from_utf8_lossy(&mcu.uart_ler(0)?));
for e in mcu.eventos_pino() { println!("{} {} {:?}", e.t, e.pino, e.nivel); }
mcu.pino_definir(PinoId(0), Nivel::Baixo)?;          // botão apertado
mcu.persistir()?;                                    // flash → arquivo
```

| Trait `Microcontrolador` | O que faz |
|---|---|
| `carregar(Firmware)` | grava o firmware (imagem da flash, app, ELF, ou bootloader+partições+app) |
| `reset()` | volta ao início do boot com a mesma flash; o relógio não volta a zero |
| `agora()` / `executar_ate(t)` | relógio emulado (240 MHz de referência); `Estado::Rodando` ou `Parado(motivo)` |
| `uart_ler(porta)` / `uart_escrever(porta, bytes)` | UART0 sai e entra; UART1/2 entram e saem (saída capturada sob demanda: a primeira `uart_ler(1\|2)` liga e, no clássico, desliga o salto do ocioso) |
| `pino_ler` / `pino_definir` / `pino_soltar` | nível do pino (saída do chip ou entrada de fora) |
| `observar_pinos(bool)` / `eventos_pino()` | trace de GPIO com instante emulado de cada borda |
| `analogico_definir(pino, mV)` / `analogico_ler(pino)` | ADC: tensão aplicada e contagem da última conversão |
| `persistir()` | grava no arquivo da flash o que mudou (setores de 4 KiB) |

A fachada `Esp32` também tem `novo(chip)`, `da_placa(placa)`, `carregar_firmware`,
`carregar_partes`, `carregar_elf`, `usar_flash_em_arquivo(caminho)`, `rodar_por(duracao)`,
`uart_saida()` e `gpio_*`, usadas pelos testes e pelo `rodar`.

### Firmware em ELF

`carregar` detecta o ELF pelo conteúdo (`src/elf.rs`, leitor próprio de ELF32 Xtensa):

- **Só segmentos de RAM** (IRAM/DRAM): copiados para a RAM, a CPU 0 começa no ponto de entrada;
  não precisa de bootloader.
- **Com segmentos mapeados da flash** (IROM/DROM): vira imagem de app (como o `esptool
  elf2image`: cabeçalho, segmentos alinhados a 64 KiB, soma e SHA-256) gravada em 0x10000.
  No ESP32 clássico usa o bootloader e as partições que já estão na flash ou, se não houver, os
  embutidos (`dados/classico/`, ESP-IDF 5.5.4); no S3 dá boot direto no app.

### Flash persistente

`--flash arquivo.bin` (ou `usar_flash_em_arquivo`) liga a flash a um arquivo do tamanho da placa:

- arquivo novo ou vazio: a flash começa apagada e o arquivo nasce no primeiro `persistir`;
- arquivo com conteúdo: vira a flash (completado com `0xFF`). Com bootloader, partições e app, o
  chip dá boot só por ele, sem passar firmware. Um firmware passado depois grava por cima e
  preserva o resto (NVS, SPIFFS);
- arquivo maior que a flash da placa é recusado (nada é cortado em silêncio);
- `persistir` compara setor a setor (hash de 8 bytes por setor) e grava só o que mudou.

## Linha de comando

```
emulador-mcu rodar firmware.factory.bin --placa devkit-v1 --segundos 5
emulador-mcu rodar app.bin --bootloader bootloader.bin --particoes partitions.bin
emulador-mcu rodar programa.elf --flash minha-flash.bin
emulador-mcu rodar blink.elf --segundos 0.001 --trace-gpio            # trace no stderr
emulador-mcu rodar blink.elf --trace-gpio=eventos.txt                 # trace em arquivo
emulador-mcu rodar --flash minha-flash.bin                            # boot só pelo arquivo
```

`--chip esp32|esp32s3|esp32c3|esp32c6` continua valendo e escolhe a placa padrão do chip; se pedir um chip
diferente do da placa, dá erro. O trace tem uma linha por borda:
`[gpio] 0.000004800 s GPIO2 baixo`. A UART0 vai para o stdout; o resumo (tempo emulado × real,
instruções) vai para o stderr. Código de saída 0 se andou o tempo todo; diferente de 0 se o
emulador parou.

## ROMs (D10)

ROMs da Espressif (`esp-rom-elfs`, Apache-2.0), release `20260528`. Não ficam no repositório.
O `rodar` baixa no primeiro uso (≈ 5 MB, `curl` + `tar` do sistema) e confere o SHA-256 do
pacote e de cada ROM (ESP32, S3, C3 e C6; os hashes são os do `tools/fetch-rom-elfs.sh` do
esp32sim). Quem já tinha só as duas primeiras baixa de novo ao pedir um C3 ou C6. Ordem de busca:

1. `--rom ARQUIVO`;
2. `$EMULADOR_ROM_DIR`, depois `$ESP32SIM_ROM_DIR`;
3. pasta de dados: `%LOCALAPPDATA%\emulador-mcu\roms\esp-rom-elfs-20260528\` (Windows),
   `~/.local/share/emulador-mcu/roms/esp-rom-elfs-20260528/` (Linux);
4. cópia do ESP-IDF em `~/.espressif/tools/esp-rom-elfs/*/`.

## Testes de ouro

`testes/ouro.rs` (`cargo test -p mcu-esp32`):

- `hello_world_classico`: ROM → bootloader → app na placa `devkit-v1`, 3 s emulados; a UART0 tem
  de ser igual byte a byte a `testes/hello-classico/esperado-uart0.txt`. Depois confere que a
  contagem segue.
- `hello_world_s3`: o mesmo no `s3-devkitc-1` (`testes/hello-s3/`); a saída esperada é a de ouro
  do esp32sim, byte a byte.
- `hello_world_s3_boot_direto`: só o app do S3, boot direto; sem pânico, sem aviso de cristal,
  chega ao "Hello world!" e volta depois do reset.
- `hello_world_c3`, `hello_world_c6`: ROM → bootloader → app no `c3-devkitm-1` e no
  `c6-devkitc-1` (RISC-V). As saídas esperadas foram geradas aqui (`EMULADOR_REGERAR_OURO=1`) e
  comparadas com as do esp32sim: só mudam a linha `rst:` (lá imitam um módulo real), 1 ms em
  carimbos e, no C6, o tamanho da flash.
- `hello_world_classico_imagem_flash`: o mesmo firmware montado como imagem inteira da flash.
- `hello_world_classico_flash_persistente`: roda 1 s com `--flash`, grava o arquivo (4 MB) e
  dá boot de novo só por ele.
- `blink_gpio_eventos_datados`: firmware de amostra que pisca o GPIO2 (montado à mão em
  `src/amostras.rs`, sem ROM); os 40 primeiros eventos datados têm de ser iguais a
  `testes/blink-gpio/esperado-eventos.txt`. `EMULADOR_REGERAR_OURO=1` reescreve o arquivo (no
  WSL com o cargo do Windows, exporte também `WSLENV=EMULADOR_REGERAR_OURO`).
- `blink_elf_guardado_confere`: `testes/blink-gpio/blink.elf` (para rodar na linha de comando) é
  o que `amostras` gera.

Firmware e saída do hello_world vêm do esp32sim (licenças no `NOTICE.txt` de cada pasta e no
[docs/07](../../docs/07-referencias-e-licencas.md)). O
esp32sim não traz firmware de GPIO pré-compilado com licença livre (só hello_world; os testes de
GPIO dele montam o hardware em Rust), então o blink é código nosso. Sem ROM, os testes de
hello_world avisam `PULADO` no stderr e passam; com `EMULADOR_EXIGIR_ROM=1` (CI) eles falham.

## Limites conhecidos

- ESP32 clássico, C3 e C6 só dão boot pela ROM (o esp32sim não tem boot direto para eles).
- C3 e C6: ELF não é aceito (o leitor de ELF é só Xtensa); use a imagem inteira ou os três
  arquivos. O esp32sim marca os dois como *draft*. Em build debug no PC rodam a ~0,1× do tempo
  real (o S3, a 1,7×).
- C3 e C6 ainda não rodam pelo laboratório: `execucao::criar_por_chip` só aceita `esp32` e
  `esp32s3` (fora da fronteira desta fase; ver `docs/progresso/f5-familia-esp32.md`). Pela linha
  de comando funcionam (`--chip esp32c3`/`esp32c6` ou `--placa c3-devkitm-1`).
- Só a saída da UART0 sai pela fachada (L27). Wi-Fi, BLE e placas com tela existem no esp32sim e
  entram quando o laboratório precisar.
- ~~O LED RGB das DevKits novas não acende (L28)~~ — resolvido em 03/12/2026: no S3, C3 e C6 o
  modelo de placa é o `PlacaRmt` (`src/rmt.rs`), igual ao `none` do esp32sim mais a fila dos
  quadros que o RMT transmite (`Esp32::quadros_rmt`, `cores_ws2812`). A bancada pinta o LED da
  placa e as NeoPixels ligadas ao pino. Falta: WS2812 por bit-bang nesses chips e RMT no clássico
  (o modelo `esp32dev` do esp32sim fica).
- O ELF do ESP32 clássico com segmentos de flash usa as partições padrão embutidas (L29).
