# Progresso: f7-avr-mais (AVR: SPI, TWI, watchdog e Mega)

Ramo `fase/f7-avr-mais`, 03/12/2026. **Fase incompleta**: o código dos periféricos está pronto e
compila, mas os testes novos não foram rodados. O disco C: da máquina lotou no meio da fase
(de 9,5 GB livres para 0; depois ficou em ~240 MB). A regra da fase manda parar a parte pesada
com menos de 6 GB livres. Nenhum build nem teste rodou depois disso.

## O que foi feito (crate `mcu-avr`)

- **Modelo de chip** (`modelo.rs`, novo): `Modelo` descreve o que muda entre os chips (flash,
  SRAM, EEPROM, portas, tabela de vetores, timers, USARTs, pinos de cada função).
  `ATMEGA328P` e `ATMEGA2560`. O mapa de E/S do `McuAvr` é montado do modelo.
- **`McuAvr`** substitui `Atmega328p` (o nome antigo continua como `type`). Construtores
  `novo()`, `com_frequencia(f)`, `atmega2560()`, `com_modelo(&modelo, f)`.
- **Frequência** diferente de 16 MHz: timers, USART, ADC, EEPROM e watchdog usam a frequência do
  chip.
- **ATmega2560**:
  - PC de 22 bits: 3 bytes na pilha; CALL, RET, RETI e interrupção com 5 ciclos; RCALL, ICALL
    e EICALL com 4.
  - EIJMP, EICALL e ELPM, com EIND e RAMPZ.
  - Portas A–L (H–L na E/S estendida, 0x100+).
  - USART0–3.
  - Timers 3, 4 e 5, e o canal C nos timers de 16 bits.
  - INT4–7 em PE4–7.
  - 57 vetores.
  - ADC com 16 canais (MUX5).
  - Mapa de pinos do Mega: `pino_arduino_mega` e `numero_arduino_mega`. D13 = PB7 e A0 = 54 = PF0,
    conferidos com o `pins_arduino.h`.
- **SPI mestre** (`spi.rs`):
  - Modos 0–3, DORD, SPI2X e WCOL; SPIF limpo ao atender a interrupção.
  - SCK e MOSI nos pinos com o ciclo exato. MISO vem do pino ou de `spi_conectar`.
  - O registro fica em `spi_transferencias()`.
- **TWI/I2C mestre** (`twi.rs`):
  - START, START repetido, endereço, escrita, leitura com ACK/NACK, STOP.
  - SCL e SDA em dreno aberto nos pinos, com eventos datados. Um bit dura
    `16 + 2·TWBR·4^TWPS` ciclos.
  - O ACK é amostrado no pino SDA no fim do pulso alto de SCL. Por isso uma peça de pinos tem
    meio bit para responder (a bancada usa fatia de 2 µs).
  - Escravo por byte: `i2c_conectar(EscravoI2c)`. Os eventos ficam em `eventos_i2c()`.
- **Comparador analógico** (`comparador.rs`): AIN0/AIN1, bandgap, ACME, ACI por borda, e
  captura do Timer1 (ACIC).
- **Watchdog** (`watchdog.rs`):
  - 128 kHz, com interrupção, reset e os dois juntos.
  - Janela de 4 ciclos do WDCE. WDRF força WDE.
  - O reset pelo watchdog não volta o relógio, marca WDRF e deixa o watchdog em 16 ms.
  - `resets_watchdog()` conta os resets. A energização deixa PORF em MCUSR.
- **Captura de entrada** do Timer1 (e 3–5 no Mega) em ICPn, com ICES; ICR trava o byte alto.
- **ADC** em conversão única, rodar livre e disparo automático. O disparo vem das flags do
  comparador, INT0, Timer0 e Timer1, na borda da flag.
- **Sono**:
  - Idle não para nada.
  - Redução de ruído do ADC para os timers e começa uma conversão.
  - Power-down, power-save, standby e extended standby param os timers e só acordam por fontes
    assíncronas (INTn por nível, PCINT, watchdog, TWI).
  - Acordar custa 4 ciclos + 16K ciclos de partida (6 em standby). Sem I ligado em SREG não
    acorda.
- **Adaptador** `execucao/src/avr.rs`: só a correção mínima. `Porta::indice()` agora é a letra
  (A = 0), então o vetor `ultimo` passou de 3 para 11 posições. Sem isso a porta D sairia do
  vetor.
- **Esboços de teste** em `mcus/avr/testes/esbocos/`: pisca, serial, serial_mega, wire,
  wire_leitura, spi, watchdog, watchdog_irq, sono, captura, analogico.
- `mcus/avr/testes/arduino/mod.rs` compila os esboços com o `arduino-cli` da pasta de dados do
  app. Os HEX não vão para o repositório, porque levam o núcleo LGPL. Sem o arduino-cli o teste
  é pulado; com `EMU_EXIGIR_ARDUINO=1` ele falha.
- README do crate atualizado.

## O que foi verificado

- Antes de o disco lotar, `cargo test -p mcu-avr` passou: os 84 testes antigos e o doctest,
  sem warnings no build do crate, já com todo o código novo em `src/`.
- Compilação manual dos esboços pelo arduino-cli do app (no WSL, via `WSLENV`): pisca, serial,
  wire, spi e o pisca do Mega geraram HEX. Esses HEX **não** foram rodados no emulador.
- Segunda rodada (depois da reprovação do validador, 03/12): `cargo fmt --all` aplicado em
  `gpio.rs`, `mcu.rs`, `modelo.rs`, `timer.rs`, `twi.rs` e `usart.rs`; `cargo fmt --all -- --check`
  agora sai com 0. A linha em branco solta no fim de `mcus/avr/Cargo.toml` foi desfeita.
  O disco continuava com ~236 MB livres (`df -h /mnt/c`), então build, clippy e testes
  **seguem sem rodar**. Os rascunhos ficaram fora do build de propósito: registrar como
  `[[test]]` um código que nunca compilou poderia quebrar o `cargo test --workspace` de quem
  integrar.

## O que falta (pendente)

1. **Rodar os testes novos.** Os rascunhos estão em `mcus/avr/rascunhos/` e não entram no build:
   - `perifericos2.rs`: testes montados à mão (SPI, TWI, watchdog, sono, ADC, captura,
     comparador, Mega).
   - `firmware_real.rs`: testes com HEX real:
     - Blink com meio período de 500 ms no Uno, no Mega, a 8 MHz e a 20 MHz.
     - Serial a 9600 e as quatro USARTs do Mega.
     - Wire com START, endereço e ACK no pino.
     - SPI, watchdog, sono, captura e analogRead.

   Para ativar: mover cada um para `mcus/avr/testes/`, registrar como `[[test]]` no `Cargo.toml`
   e rodar:

   ```
   EMU_EXIGIR_ARDUINO=1 WSLENV=EMU_EXIGIR_ARDUINO cargo test -p mcu-avr --test firmware_real
   ```

   Ajustar o código onde o teste mostrar erro. Não ajustar a folga sem motivo no datasheet.
   Os critérios de pronto da fase dependem disso e **não foram atingidos**:
   - Blink com o período certo.
   - Serial.
   - Wire com START, endereço e ACK nos pinos.
   - O Mega rodando o Blink.
2. **Adaptador com o Mega.** A versão em `mcus/avr/rascunhos/avr_adaptador.rs` ainda não foi
   compilada. Ela traz:
   - `Avr::mega()` e a numeração D0–D53 / A0–A15.
   - UART 0–3.
   - AIN do comparador por `analogico_definir`.
   - `chip_mut()` para ligar escravos.

   Ela substitui `execucao/src/avr.rs`.
3. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` e
   `cargo test --workspace` com o estado final. Nada disso rodou depois que o disco lotou. Em
   particular, o `execucao` não foi compilado com o `mcu-avr` novo. A única mudança nele é
   o tamanho do vetor `ultimo`.
4. Desempenho: `cargo run --release -p mcu-avr --example desempenho`. O mapa de E/S agora é uma
   tabela por modelo, e `recalcular_proximo` olha mais periféricos. Pode haver regressão;
   comparar com a tabela do README (limite de 10%).

## Notas para quem integrar

Fora das pastas desta fase, não editado:

- `execucao/src/firmware.rs:247` cria `Avr::novo()` só para "atmega328p" | "avr" | "arduinouno".
  Falta o caso do Mega ("atmega2560" | "arduinomega" → `Avr::mega()`).
- `laboratorio`: o catálogo não tem a placa Arduino Mega.
- `docs/07` e `THIRD_PARTY_LICENSES` dizem que SPI, TWI e watchdog ficaram de fora do port do
  avr8js. O watchdog agora segue o avr8js (com atribuição no cabeçalho). SPI e TWI tomaram o
  avr8js como referência de registradores e foram reescritos para gerar eventos nos pinos. Os
  cabeçalhos dos arquivos dizem o que é port e o que é nosso.
- `docs/08` e `docs/09` ficam para a integração (`modelo.rs`, `spi.rs`, `twi.rs`, `watchdog.rs`,
  `comparador.rs` e `rascunhos/` no crate).

## Limites conhecidos (também no README)

- SPI e TWI só como mestre. Sem arbitragem nem clock stretching.
- Timer2 assíncrono (TOSC) não existe. USART, SPI e TWI não param no sono profundo.
- Sem o atraso do ICNC. Sem o ADC diferencial.

## Integração 2 (03/12/2026): rascunhos ativados

Feito na `main` por um agente só depois da limpeza do disco:

- `perifericos2.rs` e `firmware_real.rs` movidos para `testes/` e registrados no `Cargo.toml`;
  `rascunhos/avr_adaptador.rs` virou `execucao/src/avr.rs`; `execucao/src/firmware.rs` cria o
  Mega para `atmega2560` / `arduinomega`.
- Primeira rodada (`EMU_EXIGIR_ARDUINO=1`): 8 falhas, **todas do teste**, nenhuma do chip:

| Teste | Causa | Correção |
|---|---|---|
| `pisca_a_8_e_a_20_mhz`, `serial_a_20_mhz_mantem_o_baud` | o arduino-cli reaproveitava objetos e `core.a` do cache e ignorava `build.f_cpu`: o HEX "20 MHz" era igual ao de 16 MHz | `testes/arduino/mod.rs`: com propriedades extras, `--build-path` e cache próprios |
| `pisca_a_8_e_a_20_mhz` (depois) | no núcleo 1.8.8, `micros()` usa `64 / clockCyclesPerMicrosecond()` inteiro (3, não 3,2): na placa real o `delay(500)` a 20 MHz dura 533,33 ms | esperar 533,33 ms a 20 MHz |
| `wire_gera_start_endereco_e_ack_nos_pinos` | 28 subidas de SCL: a 28ª é a do STOP (SCL sobe antes do SDA), como no barramento real | esperar 27 pulsos + a do STOP |
| `spi_modo_3_lsb_primeiro_e_miso_lido_do_pino` | com CPOL = 1, ligar o SPI leva o SCK ao repouso alto: uma subida antes da transferência | contar só as bordas da transferência |
| `captura_de_entrada_na_borda_de_descida` | o Timer1 começa no ciclo 6 (LDI+STS+LDI+STS), não 3 | `c - 6` |
| `power_down_nao_acorda_com_timer_e_acorda_com_int0_em_nivel` | PD2 solto lê 0 e o INT0 por nível baixo disparava logo | PD2 em 1 até a hora de acordar |
| `mega_eijmp_eicall_e_elpm_passam_dos_64_k` | o ELPM implícito (R0) não avança Z; o `ELPM R1, Z+` lê o mesmo byte | esperar 0xAB em R1 |
| `mega_interrupcao_custa_5_ciclos_e_usa_o_vetor_23` | prescaler 1 estoura a cada 256 ciclos; 300 ciclos pegavam o 2º estouro | 100 ciclos |

- Resultado: `perifericos2` 25/25, `firmware_real` 17/17 com HEX do arduino-cli (Uno, Mega,
  Pro Mini 8 MHz, Uno a 20 MHz). Desempenho medido e registrado no `mcus/avr/README.md`
  (SLEEP −21%, justificado; o resto dentro de 10%).
- Falta: placa Mega no catálogo do laboratório; captura de entrada e sono ligados à interface.
