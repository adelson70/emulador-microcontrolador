# mcus/esp8266 — família ESP8266

Fase 6. Crate `mcu-esp8266`. Implementa o trait `nucleo::Microcontrolador`.

- **CPU:** perfil `Lx106` do `xtensa-lx7` do esp32sim (MIT), no commit fixado do
  `mcus/esp32` (D2). ABI call0, sem janelas, sem JIT, sem acesso desalinhado.
- **Máquina:** nossa. O esp32sim ainda não tem a do ESP8266 (issue #214 dele).
- **Relógio:** 80 MHz fixo. `ets_update_cpu_frequency(160)` só muda o que
  `ets_get_cpu_frequency` devolve.

## Placas

| `--placa` | Placa | Flash | LED (ativo em baixo) |
|---|---|---|---|
| `nodemcu` (padrão) | NodeMCU 1.0 (ESP-12E) | 4 MB | GPIO2 (D4); GPIO16 (D0) também |
| `d1-mini` | Wemos/LOLIN D1 mini | 4 MB | GPIO2 (D4) |
| `esp-01` | ESP-01 | 1 MB | GPIO1 (TX); no ESP-01S é o GPIO2 |

Rótulos D0..D8, RX e TX → GPIO em `Placa::gpio` (`placa.rs`). Pinos do trait:
`PinoId(0..=16)` = GPIO0..16.

## Como rodar

```sh
emulador-mcu rodar --chip esp8266 mcus/esp8266/exemplos/pisca.bin --segundos 2
emulador-mcu rodar --chip esp8266 --placa d1-mini app.bin --trace-gpio
emulador-mcu rodar --chip esp8266 firmware.elf
emulador-mcu rodar --chip esp8266 --rom minha-rom.bin app.bin   # ROM do próprio usuário
```

`exemplos/pisca.bin` é nosso (programa montado à mão): saúda pela UART0 com
`ets_printf` e pisca o GPIO2 a cada 500 ms. Regenerar:
`cargo run -p mcu-esp8266 --example gerar -- mcus/esp8266/exemplos`.

## Firmware aceito

| Arquivo | Como carrega | Formato |
|---|---|---|
| Imagem `0xE9` do esptool (app) | segmentos de RAM na RAM; segmentos da janela da flash (`irom0`) gravados na flash no lugar que o endereço pede | `App` |
| Imagem inteira do núcleo Arduino (`eboot` em 0, app em `0x1000`) | arquivo todo na flash; boot direto no app, **pulando o eboot** | `ImagemFlash` |
| ELF (Xtensa, 32 bits, LE) | `PT_LOAD` na RAM (com `.bss` zerado) ou na flash (`0x4020_0000 + deslocamento`) | `Elf` |

Não aceito ainda: imagem `0xEA` (formato novo do SDK NONOS, `boot_v1.x`) e os
dois arquivos separados do SDK NONOS (`0x00000.bin` + `0x10000.bin`).

## Boot e ROM

A ROM de máscara do ESP8266 não é distribuída pela Espressif com licença que
permita baixar (o `esp-rom-elfs` só traz chips ESP32). Não vai no repositório e
não é baixada. O boot é **direto**: o emulador faz o que a ROM faria (copia os
segmentos e salta para a entrada). Chamada a `0x4000_xxxx`:

- se a função tem gancho, o Rust faz o trabalho e volta (`ret`);
- se não tem, a execução **para** e diz o endereço e o nome (ex.: `ets_run`).

Ganchos (`rom.rs`, endereços do `eagle.rom.addr.v6.ld`, só fatos):
`ets_delay_us`, `ets_get/update_cpu_frequency`, `ets_putc`, `uart_tx_one_char`,
`uart_rx_one_char`, `uart_div_modify`, `ets_printf` (`%d %i %u %x %X %c %s %p`,
largura, `0`, `-`), `memcpy/memmove/memset/memcmp/bzero` (e as `ets_`),
`strlen/strcmp/strncmp/strcpy/strncpy`, `__divsi3/__udivsi3/__umodsi3`,
`__muldi3/__divdi3/__udivdi3/__umoddi3`, `SPIRead`, `SPIWrite`,
`SPIEraseSector/Block/Chip`, `SPIUnlock`, `Wait_SPI_Idle`,
`Cache_Read_Enable/Disable`, `ets_isr_mask/unmask`, `_xtos_ints_on/off`,
`xthal_set_intclear`, `xthal_get_ccount`, `rtc_get_reset_reason` e, sem efeito,
`ets_install_putc1`, `ets_install_uart_printf`, `ets_wdt_*`, `rom_i2c_*`.

Com `--rom` (até 64 KB, mapeada em `0x4000_0000`) o boot é pelo vetor de reset;
nesse caso nenhum gancho roda. Não testado com uma ROM real (não temos uma).

## Periféricos

| Bloco | Endereço | O que faz |
|---|---|---|
| UART0 / UART1 | `0x6000_0000` / `0x6000_0f00` | TX na hora, RX com FIFO de 128, interrupções RXFULL/RXTOUT/TXEMPTY. UART1 só transmite |
| GPIO0..15 | `0x6000_0300` | saída, habilitação, W1TS/W1TC, entrada, interrupção por borda e nível |
| GPIO16 | `0x6000_0768/774/78c` (RTC) | saída, habilitação e leitura; sem interrupção |
| IO_MUX | `0x6000_0800` | só o bit de pull-up (decide o nível do pino solto) |
| FRC1 | `0x6000_0600` | 23 bits regressivo, recarga, pré-escala 1/16/256, interrupção 9 |
| FRC2 | `0x6000_0620` | 32 bits progressivo com alarme; a interrupção não chega ao CPU |
| SPI0 + flash | `0x6000_0200` | READ, PP, SE, BE, CE, RDID, RDSR, WREN/WRDI pelos registradores `SPI_CMD/ADDR/W0..15`; a flash grava só 1→0; JEDEC Winbond |
| Janela da flash (XIP) | `0x4020_0000` | 1 MB da flash; `Cache_Read_Enable` escolhe o MB |
| CCOUNT/CCOMPARE0 | núcleo | interrupção 6 |
| Outros (`0x6000_0xxx`, DPORT `0x3ff0_0xxx`) | | guardam o valor escrito; os não conhecidos ficam listados (`registradores_desconhecidos`; a CLI mostra no fim) |

Interrupções: GPIO = 4, UART = 5, CCOMPARE0 = 6, FRC1 = 9 (`ets_sys.h`).

## O que falta

- **Firmware real do SDK NONOS / Arduino.** Depende do agendador da ROM
  (`ets_run`, `ets_task`, `ets_post`), dos temporizadores de software
  (`ets_timer_*`), de `ets_isr_attach` com o despachante de interrupções da ROM
  e das bibliotecas binárias de Wi-Fi/PHY. Hoje para na primeira dessas
  chamadas, com o nome. Não há firmware Arduino de licença livre no repositório
  (falta a toolchain xtensa-lx106 aqui para compilar um).
- Wi-Fi, ADC (A0/TOUT), I2S, SPI1 (HSPI), watchdog, deep sleep, memória RTC
  (`0x6000_1000`), NMI do FRC1 (o PWM do SDK usa).
- Acessos de 8/16 bits à IRAM e à flash: no chip dão `LoadStoreError` (causa 3),
  que o núcleo Arduino trata por software; aqui funcionam direto.
- 160 MHz; temporização da UART (TX instantâneo); registrador de página do cache.
- `ets_printf` sempre na UART0 (ignora `ets_install_putc1`).
- Interrupções não entram durante `ets_delay_us` (o gancho segura o CPU).
- Ligação com o laboratório (`execucao::criar_por_chip`) e com o MCP.
- Flash persistente em arquivo (`--flash`) e `persistir`.
- Nada foi comparado com hardware real.

## Testes

`cargo test -p mcu-esp8266`: testes unitários por módulo e os de ouro em
`testes/ouro.rs` (programas call0 montados à mão com o mini-montador de
`testes/comum/montador.rs`, conferido byte a byte com a tabela de instruções e o
desmontador do esp32sim). Nenhum firmware nem ROM de terceiros.
