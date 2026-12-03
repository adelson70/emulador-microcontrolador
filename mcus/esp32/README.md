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

Placa: módulo puro (`esp32dev`). Flash de 4 MB no clássico; 8 MB + 2 MB de PSRAM no S3.

## Uso

```rust
use mcu_esp32::{rom, Chip, Esp32, Estado};
use std::time::Duration;

let mut mcu = Esp32::novo(Chip::Esp32);
let caminho = rom::localizar(Chip::Esp32).expect("ROM");
mcu.carregar_rom(&rom::ler_verificada(Chip::Esp32, &caminho)?)?;
mcu.carregar_partes(&bootloader, &particoes, &app)?;   // ou carregar_firmware(&imagem_flash)
assert_eq!(mcu.rodar_por(Duration::from_secs(3)), Estado::Rodando);
print!("{}", String::from_utf8_lossy(&mcu.uart_saida()));
```

| Função | O que faz |
|---|---|
| `Esp32::novo(chip)` / `com_mac(chip, mac)` | chip novo, flash apagada |
| `carregar_rom(&elf)` | ROM de máscara (precisa para boot pela ROM) |
| `carregar_firmware(&bytes)` | imagem inteira da flash (`esptool merge_bin`) ou só o app (S3) |
| `carregar_partes(boot, particoes, app)` | os três arquivos do build, como o `esptool write_flash` |
| `rodar_ciclos(n)` / `rodar_por(duracao)` | anda o relógio emulado (240 MHz de referência); reinício do firmware volta pela ROM |
| `uart_saida()` / `uart_escrever(&bytes)` | UART0 |
| `gpio_ler(pino)` | nível do pino (saída do chip ou entrada de fora); `None` se o pino não existe |
| `gpio_definir(pino, nivel)` / `gpio_soltar(pino)` | força um nível de fora / solta |
| `tempo_emulado()`, `instrucoes()`, `reinicios()` | contadores |

## Linha de comando

```
emulador-mcu rodar firmware.factory.bin --chip esp32 --segundos 5
emulador-mcu rodar app.bin --bootloader bootloader.bin --particoes partitions.bin
```

A UART0 vai para o stdout; o resumo (tempo emulado × real, instruções) vai para o stderr.
Código de saída 0 se andou o tempo todo; diferente de 0 se o emulador parou.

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

- `hello_world_classico`: ROM → bootloader → app, 3 s emulados; a UART0 tem de ser igual byte a
  byte a `testes/hello-classico/esperado-uart0.txt`. Depois confere que a contagem segue.
- `hello_world_classico_imagem_flash`: o mesmo firmware montado como imagem inteira da flash.

Firmware e saída esperada vêm do esp32sim (licenças em `testes/hello-classico/NOTICE.txt` e no
[docs/07](../../docs/07-referencias-e-licencas.md)). Sem ROM, os testes avisam `PULADO` no stderr
e passam; com `EMULADOR_EXIGIR_ROM=1` (CI) eles falham.

## Limites conhecidos

- Firmware em ELF ainda não é aceito (use o `.bin`).
- ESP32 clássico só dá boot pela ROM (o esp32sim não tem boot direto no app para ele).
- Boot direto no app do S3: o hello_world do esp32sim entra em pânico (*Unhandled debug
  exception*). Use a imagem inteira ou os três arquivos.
- Só UART0 sai pela fachada. UART1/2, Wi-Fi, BLE, placas com tela e trace de GPIO existem no
  esp32sim e entram quando o laboratório precisar.
- Flash só em memória (não persiste em arquivo ainda).
