# f8-rp2040-mais — periféricos, segundo núcleo e firmware real do RP2040

Ramo `fase/f8-rp2040-mais`. O agente parou com o disco cheio (03/12/2026): o código estava pronto
e sem commit, e os firmwares de teste não tinham sido compilados. Na integração 2 os firmwares
foram compilados (`mcus/rp2040/firmware`, `cargo build --release` para `thumbv6m-none-eabi`) e
guardados em `mcus/rp2040/dados/firmware/` (ELF sem símbolos, 3–4 KiB cada).

## O que foi feito (crate `mcu-rp2040`)

- Port do rp2040js (MIT): PWM, ADC, PIO, DMA, SPI, I2C e RTC.
- Segundo núcleo e FIFO entre núcleos (escritos do zero); o adaptador do `execucao` passa a
  dizer 2 núcleos, e o ADC lê a tensão do circuito nos GPIO 26–29.
- Leitor de ELF (`elf.rs`) e bootrom oficial B2 sob demanda (`bootrom.rs`): baixada da release
  da Raspberry Pi para `%LOCALAPPDATA%\emulador-mcu\roms\rp2040` (Linux:
  `~/.local/share/...`), com SHA-256 do arquivo e da imagem conferidos. Não vai no repo nem no
  executável (BSD-3-Clause, ver `THIRD_PARTY_LICENSES`).
- Firmwares reais (Rust + rp2040-hal 0.12): `pisca`, `serial`, `ws2812` (por PIO), `nucleos`
  e `ws2812-rom` (usa funções da ROM).

## Verificação (integração 2)

- `mcu-rp2040` + `execucao`: 76 testes ok; `testes/firmware.rs` 8/8 ok com a bootrom real
  baixada (`EMULADOR_TESTE_BOOTROM=1`): partida pela ROM, dois núcleos pela ROM e pelo HAL,
  WS2812 por PIO, serial e pisca do GP25. Sem a bootrom, os 3 testes dela saem cedo (passam sem
  conferir nada).
- fmt, clippy `-D warnings` e `cargo test --workspace` limpos.

## O que falta

- USB e Pico W (CYW43/Wi-Fi).
- Firmware do SDK C (só Rust testado).
- Teste da bootrom no CI (hoje só roda com a variável ligada).
