# Progresso — f1-nucleo (núcleo comum, placa, flash, ELF e GPIO)

Ramo `fase/f1-nucleo`. Data: 03/12/2026.

## O que foi feito

- Crate **`nucleo`** (novo, sem dependências, sem E/S):
  - `tempo.rs`: `Instante` (ns inteiros desde o boot) e `Relogio` (ciclos ⇄ instante, conta
    inteira; `ciclos()` arredonda para cima, então "rode até t" nunca para antes de t). D13.
  - `pino.rs`: `PinoId`, `Nivel`, `EventoPino { pino, nivel, t }`.
  - `firmware.rs`: `Firmware::{Arquivo, Partes}` e `FormatoFirmware::{ImagemFlash, App, Partes, Elf}`.
  - `microcontrolador.rs`: trait `Microcontrolador` (carregar, reset, agora, executar_ate, UART
    por número, pino ler/definir/soltar, observar pinos + eventos datados, analógico, persistir),
    `InfoMcu`, `PlacaInfo`, `Estado`. Compatível com objeto (`Box<dyn Microcontrolador>`, testado).
- **`mcus/esp32`** implementa o trait para `Esp32`:
  - `placa.rs`: `devkit-v1` (4 MB, sem PSRAM), `esp32-wrover`, `s3-devkitc-1`,
    `s3-devkitc-1-n16r8`; tamanho de flash e PSRAM aplicados no chip.
  - `flash.rs`: flash persistente em arquivo (`usar_flash_em_arquivo`, `salvar_flash`/`persistir`),
    por setor de 4 KiB, só grava o que mudou.
  - `elf.rs`: ELF32 Xtensa; só RAM roda direto, com flash vira imagem de app (estilo `elf2image`).
  - Trace de GPIO: `observar_gpio` / `eventos_gpio` sobre `observe_gpio` / `take_gpio_events` do
    esp32sim, convertidos para o relógio emulado.
  - ADC por milivolts (`analogico_definir`/`analogico_ler`), UART por número (entrada nas 3; saída
    só da UART0, L27), `precisa_rom()`.
  - `amostras.rs`: firmware de amostra (pisca um pino) montado à mão, código do projeto.
- **`emulador-mcu rodar`**: `--placa`, `--flash`, `--trace-gpio[=arquivo]`; firmware pode faltar
  se `--flash` já tem o firmware; ELF aceito; usa o trait por baixo.
- Teste de ouro: hello_world agora na placa `devkit-v1`; novos `hello_world_classico_flash_persistente`,
  `blink_gpio_eventos_datados` e `blink_elf_guardado_confere`.
- Docs: `docs/03` (estado de D13), `docs/06` (L1 parcial resolvida; L27–L29 abertas),
  `mcus/esp32/README.md`, `THIRD_PARTY_LICENSES` (bootloader/partições embutidos).

## Como testar

```
cargo test -p nucleo -p mcu-esp32        # 35 + 4 testes (os de hello_world precisam da ROM)
emulador-mcu rodar mcus/esp32/testes/blink-gpio/blink.elf --segundos 0.001 --trace-gpio
emulador-mcu rodar --placa devkit-v1 --segundos 3 --flash f.bin --bootloader B --particoes P app.bin
emulador-mcu rodar --flash f.bin         # segunda vez: boot só pelo arquivo
```

## Observações

- O esp32sim não tem firmware de GPIO pré-compilado com licença livre (só hello_world); o ouro
  de GPIO usa o blink montado à mão.
- O meio período do blink não é perfeitamente constante (4800 ns, às vezes 6400 ns): vem do
  modelo de custo do esp32sim; o teste tolera < 2×.
- Bootloader/partições embutidos são cópia dos de `testes/hello-classico` (mesma licença).

## O que falta / para o integrador

- `docs/07` e `docs/09` não foram editados (fora da fronteira): incluir `nucleo` na tabela de
  crates, o trait real (difere do rascunho: `executar_ate` + `eventos_pino`, sem `Serial`/`Rede`),
  e `mcus/esp32/dados/classico/*` na tabela de licenças.
- `docs/08`: marcar a parte de núcleo/placas/flash/ELF/GPIO da fase 1.
- Saída das UART1/2 (L27), pinos nomeados da placa (L28), partições próprias com ELF (L29).
- Sem build release nem medida de desempenho nesta micro fase.
