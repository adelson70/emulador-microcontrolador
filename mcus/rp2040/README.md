# mcus/rp2040 — família RP2040 (Raspberry Pi Pico)

Crate `mcu-rp2040`. Port para Rust do [rp2040js](https://github.com/wokwi/rp2040js) (MIT,
Copyright (c) 2021 Uri Shaked), commit `a4068f7b65aafd313a9bf41c1256252f7a0df0c6`. Cada arquivo
portado cita no cabeçalho o `.ts` de onde veio. Aviso completo em `THIRD_PARTY_LICENSES` e `docs/07`.

Sem WebAssembly e sem recurso externo (D18). Só uma dependência: `sha2` (conferir o SHA-256 da bootrom).

## Uso

```rust
let mut pico = mcu_rp2040::Rp2040::novo();
pico.carregar_uf2(&std::fs::read("blink.uf2")?)?;   // ou carregar_binario(&bytes)
pico.reiniciar()?;
pico.executar_ate_ps(1_000_000_000);                 // 1 ms de tempo emulado
for ev in pico.tomar_eventos_pino() { /* ev.pino, ev.estado, ev.tempo_ps */ }
let texto = pico.uart_saida(0);                      // o que o firmware escreveu na UART0
pico.aplicar_pino(14, true);                         // o circuito põe o GPIO14 em nível alto
```

- `executar_ate_ps` e `executar_passos` param em `BKPT`, em lockup ou no instante pedido. O `WFI`
  e o `WFE` dormem: o tempo pula direto para o próximo evento (alarme, SysTick, watchdog).
- Tempo emulado em picossegundos, derivado dos ciclos e do `clk_sys` (125 MHz no início; muda
  quando o firmware configura XOSC/PLL/CLOCKS).
- Reset por watchdog preserva SRAM, SCRATCH0-7 e o motivo (`resets_watchdog` conta).

### Boot sem bootrom

O emulador **não usa a bootrom** (BSD-3, não embutida). `reiniciar()` pula o boot2 (os 256 bytes
do início da flash, que só ligam o XIP) e começa na tabela de vetores em `0x10000100`, com
SP e PC tirados dela. Se esses dois valores não apontam para SRAM/flash, devolve
`Erro::SemFirmware`. O XIP é lido direto da memória e o `XIP_SSI` responde o bastante para um boot2
real passar.

`carregar_bootrom(bytes, sha256)` existe para o caso de a bootrom ser baixada sob demanda: confere
o tamanho (16 KiB) e o SHA-256 antes de usar, e o boot passa a começar nela. **Não foi testado com a
bootrom real** (o arquivo não foi baixado).

### Formatos

| Formato | Como |
|---|---|
| `.bin` | `carregar_binario`: vai para o início da flash (boot2 + aplicativo) |
| `.uf2` | `carregar_uf2`: blocos de 512 bytes, família RP2040 (`0xe48bff56`) ou sem família; endereços de flash e de SRAM |
| trecho solto | `carregar_em(endereco, bytes)` |

## Cobertura

### Núcleo Cortex-M0+ (ARMv6-M)

Todo o conjunto Thumb do ARMv6-M está decodificado (`src/cpu.rs`). Entre parênteses, o teste de
ouro (`testes/ouro.rs`) que o executa.

| Grupo | Instruções | Teste |
|---|---|---|
| Deslocamento e soma | LSLS/LSRS/ASRS imediato (inclusive #0 = 32), ADDS/SUBS registrador, imediato de 3 e de 8 bits, MOVS, CMP | `deslocamentos_e_somas` |
| ULA | ANDS EORS LSLS LSRS ASRS ADCS SBCS RORS TST RSBS CMP CMN ORRS MULS BICS MVNS, com flags N Z C | `operacoes_da_ula` |
| Registradores altos | ADD, CMP, MOV com R8-R15; BX, BLX; ler PC | `registradores_altos_bx_e_blx` |
| Memória | LDR/STR/LDRB/STRB/LDRH/STRH imediato; LDR/STR/LDRB/STRB/LDRH/STRH/LDRSB/LDRSH registrador; relativo a SP; LDR literal | `leituras_e_escritas` |
| Endereços | ADR, ADD Rd,SP,#imm, ADD/SUB SP,#imm | `pilha_adr_e_extensoes` |
| Extensões | SXTB SXTH UXTB UXTH REV REV16 REVSH | `pilha_adr_e_extensoes` |
| Pilha e blocos | PUSH, POP (inclusive LR/PC), STMIA, LDMIA (com e sem base na lista) | `push_pop_stmia_ldmia` |
| Desvios | B, B cond (as 14 condições), BL (para frente e para trás), BX LR | `condicoes_de_desvio`, `bl_para_frente_e_para_tras` |
| Sistema | MRS/MSR (APSR, XPSR, MSP, PSP, PRIMASK, CONTROL), CPSID/CPSIE, DSB/DMB/ISB, NOP, YIELD, SEV, WFE, WFI, BKPT, SVC, UDF | `msr_mrs_cps_barreiras_e_dicas`, `excecao_svc_entra_e_volta`, `falhas_viram_hardfault`, `wfe_sem_evento_dorme_e_acorda_com_irq_mesmo_mascarada` |

Exceções: entrada e retorno com empilhamento de 8 registradores (`EXC_RETURN` `0xfffffff1/9/d`),
HardFault por instrução indefinida ou acesso desalinhado, lockup (HardFault dentro do HardFault),
SVCall, PendSV, SysTick, 26 IRQs com prioridade de 2 bits, PRIMASK, VTOR. O PSP e o `CONTROL` têm
código e **não têm teste próprio** (só a leitura de MSP e a escrita/leitura de PRIMASK são testadas).

Ciclos: tabela do Cortex-M0+, aproximada (SIO sem espera; APB 3 de leitura e 4 de escrita; SIO
divisor +8). Não é preciso por ciclo; serve para o tempo emulado de pisca-pisca, SysTick e delays.

### Periféricos

| Bloco | Estado | Teste |
|---|---|---|
| SIO: GPIO_IN/OUT/OE com SET/CLR/XOR, divisor por hardware (com e sem sinal), spinlocks, interpoladores 0 e 1 | feito | `sio_*`, `interpolador_*`, `pisca_gpio25` |
| IO_BANK0 / PADS_BANK0: FUNCSEL, sobreposições (OUTOVER etc.), pull, interrupção por nível e borda (proc0) | feito | `interrupcao_de_pino_por_borda`, `pino_aplicado_*` |
| UART0 e UART1 (PL011): FIFO RX de 32, FR, IBRD/FBRD, interrupções RX/TX, baud calculado | feito; TX instantâneo | `uart_imprime_ola`, `uart_recebe_byte_e_gera_irq` |
| TIMER de 64 bits em µs, 4 alarmes, IRQ 0 a 3 | feito | `alarme_do_timer_chama_irq_uma_vez` |
| SysTick | feito: CLKSOURCE=1 conta ciclos de `clk_sys` (testado); CLKSOURCE=0 conta µs do tique do watchdog (não testado) | `systick_conta_e_o_nucleo_dorme_no_wfi` |
| RESETS, PSM | feito (só registradores; reset de IO, PADS e UART zera o bloco) | usado em `pisca_gpio25`, `uart_imprime_ola` |
| CLOCKS, XOSC, PLL_SYS/USB, ROSC | mínimo: calcula `clk_sys`/`clk_peri`; osciladores estáveis na hora | `relogios_trocam_clk_sys` |
| WATCHDOG (contagem, reset, SCRATCH, motivo) | feito | `watchdog_reinicia_e_preserva_scratch_e_sram` |
| XIP flash (4 espelhos de 16 MiB), XIP_SSI mínimo | feito; escrita no XIP é ignorada | `mapa_de_memoria_flash_xip_e_cpuid` |
| Apelidos atômicos XOR/SET/CLR (`+0x1000/0x2000/0x3000`) nos periféricos APB | feito | `apelidos_atomicos_xor_set_clr` |
| SYSINFO, SYSCFG, TBMAN, VREG, BUSCTRL, IO_QSPI | só o que o boot e o SDK leem | — |

Blocos ainda sem modelo (leitura devolve 0, escrita é descartada; o endereço base fica em
`bus.blocos_ignorados`): PWM, ADC, I2C0/1, SPI0/1, RTC, DMA, USB, PIO0/1.

### Pendente

- **Segundo núcleo** (`SIO FIFO`, `core1`): o FIFO aparece sempre vazio; o núcleo 1 não roda.
  Firmware que usa `multicore_launch_core1` tende a travar esperando o núcleo 1.
- **PIO** (as duas instâncias e as quatro máquinas de estado), **DMA**, **PWM**, **ADC**,
  **I2C**, **SPI**, **RTC**, **USB**.
- Bootrom real: não embutida, nunca executada aqui. As funções da ROM (`rom_func_lookup`,
  `memcpy` da ROM, `flash_range_*`) não existem; firmware que as chama não funciona (não verificado o que acontece).
- Trait `Microcontrolador` (docs/09): o crate `nucleo` ainda não está na `main`; quando estiver,
  o adaptador sai de `Rp2040` (`carregar_*`, `reiniciar`, `executar_ate_ps`, `aplicar_pino`,
  `tomar_eventos_pino`, `uart_*`).
- Pico W (CYW43, Wi-Fi): não existe.
- Teste com firmware real compilado (SDK C ou Rust): não feito; os testes usam programas Thumb
  montados à mão.

## Testes

```
cargo test -p mcu-rp2040
```

`testes/ouro.rs` roda programas inteiros e instruções soltas; `testes/montador.rs` é um montador
mínimo de Thumb (rótulos, `BL`, literais, dados) escrito para os testes.

Programas inteiros: pisca GPIO25 (com RESETS e FUNCSEL como no SDK, mesmo resultado via `.bin` e
`.uf2`), UART imprimindo `Ola` com espera pelo FIFO, SysTick com `WFI`, alarme do TIMER com IRQ.
