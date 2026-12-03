# mcus/esp32 — família ESP32

Crate `mcu-esp32`. Roda firmware real de ESP32 sobre o núcleo do
[esp32sim](https://github.com/mikroverk/esp32sim) (MIT, decisão D2).

## Núcleo

- Dependência Git fixada no commit `8d018ca9831631fbd5aa3f0065084d013f851769` (03/12/2026,
  v0.4.0). Trocar de commit = mudar o `rev` em `Cargo.toml` e rodar os testes de ouro.
- Só os crates do chip: `emu-core`, `esp-periph`, `esp-soc`, `xtensa-lx7`, `esp32`, `esp32s3`.
  Nada de `cli`, `wasm` ou `wasm-jit` (D18). Os recursos `wasm-*` do `xtensa-lx7` ficam
  desligados; o código wasm só compila para `wasm32`.
- Esses crates não têm dependência externa. Build debug do zero no Windows: 35 s com `-j 2`.
- Correção no núcleo vai primeiro como PR para o esp32sim.

## Chips

| Chip | No esp32sim | Aqui |
|---|---|---|
| ESP32 (clássico, 2× LX6) | *early* | boot pela ROM; hello_world igual à saída de ouro |
| ESP32-S3 (2× LX7) | *mature* | boot pela ROM; hello_world roda. Boot direto no app é experimental |

Modelo de placa no esp32sim: módulo puro (`esp32dev`).

## Placas

`--placa` escolhe o chip e o tamanho da flash e da PSRAM (`src/placa.rs`, tabela `PLACAS`).

| `--placa` | Chip | Flash | PSRAM |
|---|---|---|---|
| `devkit-v1` (padrão do ESP32) | ESP32 | 4 MB | — |
| `esp32-wrover` | ESP32 | 4 MB | 4 MB |
| `s3-devkitc-1` (padrão do S3) | ESP32-S3 | 8 MB | 2 MB |
| `s3-devkitc-1-n16r8` | ESP32-S3 | 16 MB | 8 MB |

Placa nova = uma linha em `PLACAS` e o teste `placas_tem_flash_e_psram_proprias` já a confere.
Pinos dedicados da placa (LED, botão BOOT) entram na bancada (fase 2, L28 no docs/06).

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
| `uart_ler(porta)` / `uart_escrever(porta, bytes)` | UART0 sai e entra; UART1/2 só entram (L27) |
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

`--chip esp32|esp32s3` continua valendo e escolhe a placa padrão do chip; se pedir um chip
diferente do da placa, dá erro. O trace tem uma linha por borda:
`[gpio] 0.000004800 s GPIO2 baixo`. A UART0 vai para o stdout; o resumo (tempo emulado × real,
instruções) vai para o stderr. Código de saída 0 se andou o tempo todo; diferente de 0 se o
emulador parou.

## ROMs (D10)

ROMs da Espressif (`esp-rom-elfs`, Apache-2.0), release `20260528`. Não ficam no repositório.
O `rodar` baixa no primeiro uso (≈ 5 MB, `curl` + `tar` do sistema) e confere o SHA-256 do
pacote e de cada ROM. Ordem de busca:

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
- `hello_world_classico_imagem_flash`: o mesmo firmware montado como imagem inteira da flash.
- `hello_world_classico_flash_persistente`: roda 1 s com `--flash`, grava o arquivo (4 MB) e
  dá boot de novo só por ele.
- `blink_gpio_eventos_datados`: firmware de amostra que pisca o GPIO2 (montado à mão em
  `src/amostras.rs`, sem ROM); os 40 primeiros eventos datados têm de ser iguais a
  `testes/blink-gpio/esperado-eventos.txt`. `EMULADOR_REGERAR_OURO=1` reescreve o arquivo (no
  WSL com o cargo do Windows, exporte também `WSLENV=EMULADOR_REGERAR_OURO`).
- `blink_elf_guardado_confere`: `testes/blink-gpio/blink.elf` (para rodar na linha de comando) é
  o que `amostras` gera.

Firmware e saída do hello_world vêm do esp32sim (licenças em
`testes/hello-classico/NOTICE.txt` e no [docs/07](../../docs/07-referencias-e-licencas.md)). O
esp32sim não traz firmware de GPIO pré-compilado com licença livre (só hello_world; os testes de
GPIO dele montam o hardware em Rust), então o blink é código nosso. Sem ROM, os testes de
hello_world avisam `PULADO` no stderr e passam; com `EMULADOR_EXIGIR_ROM=1` (CI) eles falham.

## Limites conhecidos

- ESP32 clássico só dá boot pela ROM (o esp32sim não tem boot direto no app para ele).
- Boot direto no app do S3: o hello_world do esp32sim entra em pânico (*Unhandled debug
  exception*). Use a imagem inteira ou os três arquivos.
- Só a saída da UART0 sai pela fachada (L27). Wi-Fi, BLE e placas com tela existem no esp32sim e
  entram quando o laboratório precisar.
- Pinos nomeados da placa (LED, BOOT) ainda não existem (L28).
- O ELF do ESP32 clássico com segmentos de flash usa as partições padrão embutidas (L29).
