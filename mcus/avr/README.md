# mcus/avr — família AVR (ATmega328P e ATmega2560)

Crate `mcu-avr`. Emula o **ATmega328P** (Arduino Uno e Nano) e o **ATmega2560** (Arduino Mega
2560), a 16 MHz por padrão ou em outra frequência. É um port para Rust do núcleo do
[avr8js](https://github.com/wokwi/avr8js) (MIT, Uri Shaked; commit
`bee6f0a94e0e27786f6bc21aee3c775849fb50fd`). Aviso de copyright em `THIRD_PARTY_LICENSES`
e em `docs/07`. O cabeçalho de cada arquivo diz o que veio do avr8js e o que é código nosso.
Sem dependências externas.

## O que o código tem

| Módulo | O quê |
|---|---|
| `modelo.rs` | `Modelo`: o que muda entre os chips (flash, SRAM, EEPROM, portas, vetores, timers, USARTs, pinos de cada função). `ATMEGA328P` e `ATMEGA2560` |
| `cpu.rs` | Todas as instruções dos dois chips, flags e ciclos; PC de 22 bits no ATmega2560 (EIJMP, EICALL, ELPM) |
| `mcu.rs` | `McuAvr` (o nome antigo `Atmega328p` continua valendo): memória, mapa de E/S montado do modelo, relógio, interrupções, sono, reset do watchdog, API pública |
| `gpio.rs` | Portas (B, C, D no 328P; A–L no 2560): eventos datados, pull-up, sobreposição por timers, SPI e TWI |
| `timer.rs` | Timers de 8 bits (0, 2) e de 16 bits (1; 3, 4, 5 no 2560): normal, CTC, PWM rápido, PWM de fase (e freq.) correta, canal C, captura de entrada (ICRn) |
| `usart.rs` | USART assíncrona (USART0; USART0–3 no 2560): TX com buffer duplo, RX com FIFO de 2 bytes, interrupções |
| `spi.rs` | SPI mestre, modos 0–3, MSB/LSB primeiro, SCK e MOSI nos pinos com tempo exato, MISO lido do pino ou de um dispositivo por byte |
| `twi.rs` | TWI (I2C) mestre: START, START repetido, endereço, escrita, leitura com ACK/NACK, STOP; SCL/SDA em dreno aberto nos pinos; ACK amostrado no pino SDA ou dado por um `EscravoI2c` |
| `watchdog.rs` | Watchdog de 128 kHz: interrupção, reset, interrupção + reset, sequência do WDCE, WDRF |
| `comparador.rs` | Comparador analógico: AIN0/AIN1, bandgap de 1,1 V, ACME, ACI por borda, captura do Timer1 (ACIC) |
| `adc.rs` | ADC de 10 bits: conversão única, rodar livre, disparo automático (comparador, INT0, Timer0, Timer1); 16 canais e MUX5 no 2560 |
| `eeprom.rs` | EEPROM (1 KB / 4 KB) com a janela do EEMPE e o tempo de gravação do datasheet |
| `hex.rs` | Leitor de Intel HEX (tipos 00 a 05, soma de verificação) |

## Uso

```rust
use mcu_avr::{McuAvr, Porta, ATMEGA2560};
use std::time::Duration;

let mut mcu = McuAvr::novo();                    // ATmega328P a 16 MHz
// let mut mcu = McuAvr::atmega2560();           // Arduino Mega
// let mut mcu = McuAvr::com_frequencia(8_000_000);
mcu.carregar_hex(&std::fs::read_to_string("blink.hex")?)?;
mcu.executar_por(Duration::from_secs(2));        // 2 s emulados
for e in mcu.eventos_gpio() {                    // mudanças de pino, em ordem de ciclo
    if e.porta == Porta::B && e.mudou(5) {
        println!("PB5 = {} em {} ns", e.nivel(5), mcu.ciclo_para_ns(e.ciclo));
    }
}
print!("{}", String::from_utf8_lossy(&mcu.serial_texto())); // saída da USART0
```

Entradas de fora: `definir_pino(porta, pino, Some(nivel))` (botão, sensor, escravo I2C de
pinos), `None` solta o pino; `serial_receber_em(n, &[u8])`; `adc_definir_canal(canal, volts)`;
`comparador_definir(0|1, volts)` (AIN0/AIN1).
Ligações por byte (sem passar pelos pinos): `spi_conectar(Some(Box::new(|mosi| miso)))` e
`i2c_conectar(Box::new(escravo))` (trait `EscravoI2c`). Registros: `spi_transferencias()`,
`eventos_i2c()` (START, endereço com ACK, bytes, STOP, datados).
Mapa dos pinos: `pino_arduino(n)` (Uno: D0–D7 = PD0–PD7, D8–D13 = PB0–PB5, A0–A5 = PC0–PC5) e
`pino_arduino_mega(n)` (Mega: D0–D53, A0–A15 = 54–69, conferido com o `pins_arduino.h`).

### Tempo e eventos

- O relógio é o contador de ciclos de CPU. `ciclo_para_ns` converte. A 16 MHz, 1 ciclo = 62,5 ns.
- Cada efeito nos pinos (GPIO, saídas OCnx dos timers, SCK/MOSI do SPI, SCL/SDA do TWI) sai com
  o **ciclo em que valeu** (`EventoGpio::ciclo`). A USART marca cada byte no ciclo em que o
  último bit terminou (`ByteSerial::ciclo`).
- Os timers não contam tick a tick: saltam de marco em marco (casamento de comparação, TOP,
  BOTTOM). Dormir (`SLEEP`) também salta até o próximo evento. Por isso um programa ocioso roda
  centenas de vezes mais rápido que o tempo real.

### SPI e I2C nos pinos

- **SPI** (mestre): com SPE e MSTR, SCK e MOSI passam a ser dirigidos pelo SPI (o DDR continua
  mandando, como no chip). Cada bit tem duas bordas a `divisor/2` ciclos uma da outra; o MISO é
  amostrado no pino na borda de amostragem do modo (CPOL/CPHA). Um dispositivo ligado com
  `spi_conectar` responde o byte inteiro no lugar do pino.
- **TWI** (mestre): com TWEN, SCL e SDA viram dreno aberto: linha puxada = pino de saída em 0
  (`EventoGpio::ddr` com o bit ligado); linha solta = entrada (nível alto vem do pull-up, o
  interno se PORT estiver em 1). Um bit dura `16 + 2·TWBR·4^TWPS` ciclos (160 a 100 kHz/16 MHz):
  SDA muda a 1/4 do bit, SCL sobe na metade e desce no fim. O ACK e os bits lidos são amostrados
  no pino SDA **no fim do pulso alto de SCL**: uma peça que só vê os eventos (como as de
  `pecas`) tem meio bit (5 µs a 100 kHz) para puxar SDA. Um `EscravoI2c` ligado direto também
  dá ACK e dados (vale o que puxar primeiro).

### Sono, watchdog e reset

- `SLEEP` só vale com SE. Idle: a CPU para, o resto anda. Redução de ruído do ADC: para os
  timers e começa uma conversão. Power-down, power-save, standby e extended standby: param os
  timers (o relógio de E/S para) e só INTn por nível, mudança de pino (PCINT), watchdog e TWI
  acordam. As bordas de INTn não sobem a flag com o relógio parado.
- Acordar custa 4 ciclos + partida do oscilador: 16K ciclos em power-down/power-save (fusíveis
  do Arduino: cristal, SUT = 11) e 6 em standby. Sem I ligado em SREG a CPU não acorda.
- Watchdog: período `2048 << WDP` ciclos do oscilador de 128 kHz (16 ms a 8 s). Reset pelo
  watchdog zera registradores e periféricos **sem voltar o relógio**, liga WDRF em MCUSR e deixa
  o watchdog ligado em 16 ms (como o chip faz). `resets_watchdog()` conta. Energização
  (`reiniciar`, carga de programa) deixa PORF em MCUSR.

### Ligação com o núcleo comum

O adaptador para o trait `Microcontrolador` está em `execucao/src/avr.rs`: Uno (`Avr::novo()`) e
Mega (`Avr::mega()`, D0–D53, A0–A15, USART0–3, AIN no comparador); o chip `atmega2560` /
`arduinomega` cria o Mega (`execucao/src/firmware.rs`). Falta a placa Mega no catálogo do
laboratório (desenho e pinagem na bancada).

## Instruções

Todas as do ATmega328P e do ATmega2560, menos SPM, com ciclos do datasheet (CBI/SBI 2,
LD/ST/LDS/STS/PUSH/POP 2, LPM/ELPM 3, JMP 3, desvio tomado 2, `skip` +1 ou +2). Com PC de 16 bits
(328P): CALL 4, RCALL/ICALL 3, RET/RETI 4, interrupção 4. Com PC de 22 bits (2560): CALL 5,
RCALL/ICALL/EICALL 4, RET/RETI 5, interrupção 5, 3 bytes na pilha.

- Aritméticas e lógicas: ADD, ADC, ADIW, SUB, SUBI, SBC, SBCI, SBIW, AND, ANDI, OR, ORI, EOR, COM,
  NEG, SBR, CBR, INC, DEC, TST, CLR, SER, MUL, MULS, MULSU, FMUL, FMULS, FMULSU.
- Desvio: RJMP, IJMP, EIJMP\*, JMP, RCALL, ICALL, EICALL\*, CALL, RET, RETI, CPSE, CP, CPC, CPI,
  SBRC, SBRS, SBIC, SBIS, BRBS, BRBC e os apelidos (BREQ, BRNE…).
- Transferência: MOV, MOVW, LDI, LDS, LD, LDD, STS, ST, STD, LPM (três formas), ELPM\* (três
  formas), IN, OUT, PUSH, POP.
- Bits: SBI, CBI, LSL, LSR, ROL, ROR, ASR, SWAP, BSET, BCLR, BST, BLD e os apelidos.
- Controle: NOP, SLEEP (modos acima), WDR (zera o watchdog), BREAK (sem efeito).

\* só no ATmega2560. **Não executam (viram NOP e entram em `instrucoes_desconhecidas()`):** SPM
(autoprogramação) e LAC, LAS, LAT, XCH, DES (que nenhum dos dois tem); no 328P também EIJMP,
EICALL e ELPM.

## O que falta (limites conhecidos)

- SPI e TWI só como **mestre** (sem modo escravo nem reconhecimento de endereço do TWI).
  Arbitragem de vários mestres e alongamento de clock (clock stretching) não existem.
- Na USART não há eventos de pino no TX/RX (os bytes saem por `serial_saida`).
- Timer2 assíncrono (cristal de 32 kHz em TOSC, ASSR) não está modelado: no sono profundo ele
  para junto com os outros. Em power-down a USART, o SPI e o TWI em andamento não param.
- ADC: sem amostragem diferencial nem ganho (os canais diferenciais leem 0); sensor de
  temperatura fixo em 25 °C. O disparo automático é na borda da flag, detectado quando o
  periférico é atendido (no mesmo ciclo do evento do timer).
- Captura de entrada: sem o atraso de 4 ciclos do cancelador de ruído (ICNC).
- A flag de comparação do timer sobe no tick em que o contador chega ao valor de OCR (convenção
  do avr8js); no chip real sobe um tick depois. O período de cada modo é igual.
- `PRR` (economia de energia), fusíveis, lock bits, `CLKPR` e `OSCCAL` são memória comum (a
  frequência é a passada em `com_frequencia`).
- Gravação na EEPROM: 3,6 ms apagar+gravar, 1,8 ms só um dos dois (datasheet: 3,4 ms e 1,8 ms).
- Sem comparação direta com o avr8js nem com um chip real: os testes usam valores do datasheet,
  fórmulas escritas de outro jeito e HEX reais do avr-gcc (abaixo).

## Testes (`testes/`)

`cargo test -p mcu-avr`. Os programas de `instrucoes`, `gpio`, `timers`, `usart` e
`perifericos` são montados à mão (`testes/comum/mod.rs` é um montador mínimo).

Os testes dos periféricos novos (`perifericos2`) e os de HEX real (`firmware_real`) rodam desde a
integração 2 (03/12/2026). Os 8 que falhavam na primeira vez eram erro do teste, não do chip
(detalhes em `docs/progresso/f7-avr-mais.md`).

`firmware_real` usa **HEX reais**: compila os esboços de `testes/esbocos/` com o `arduino-cli`
que o app já baixou (avr-gcc 7.3, núcleo arduino:avr 1.8.8; ver `testes/arduino/mod.rs`). Sem
o arduino-cli esses testes são pulados com um aviso; `EMU_EXIGIR_ARDUINO=1` faz falhar. Os HEX
não entram no repositório (levam o núcleo do Arduino, LGPL, compilado junto).

| Arquivo | Cobre |
|---|---|
| `instrucoes.rs` | Resultado, flags e ciclos de cada família de instrução; **ADD, ADC, SUB, SBC, CP, CPC, AND, OR, EOR conferidos contra fórmulas independentes para os 65 536 pares de operandos** |
| `gpio.rs` | Piscar PB5 com período exato em ciclos; pull-up; PINx inverte PORTx; PCINT0; INT0 |
| `timers.rs` | Contagem por prescaler; estouro com ISR; Timer1 CTC; PWM de servo 50 Hz (OC1A); `analogWrite` em OC0A; Timer2; clock externo T0; fase correta |
| `usart.rs` | "Ola\n" a 9600 baud; 115200 com U2X; eco; interrupções RX, TX e UDRE |
| `perifericos.rs` | ADC; EEPROM; sono idle; latência de 4 ciclos; SEI; prioridade de vetores |
| `perifericos2.rs` (rascunho) | SPI modos 0 e 3, LSB primeiro, WCOL, interrupção; TWI START/STOP nos pinos com o tempo do TWBR; watchdog (16 ms, WDR, sequência do WDCE); sono profundo parando o Timer0, power-down acordando por INT0 com 16K ciclos; redução de ruído do ADC; ADC disparado pelo Timer0; captura na descida; comparador com bandgap capturando no Timer1; ATmega2560: CALL/RET de 5 ciclos e 3 bytes, ELPM/EIJMP/EICALL acima de 64 K, vetor 23 com latência 5, portas H e L, USART1, Timer3 CTC em PE3, OC1C em PB7, INT4, ADC8 com MUX5 |
| `firmware_real.rs` (rascunho) | HEX do avr-gcc: **Blink** no Uno, no Mega (D13 = PB7), a 8 MHz e a 20 MHz (meio período de 500 ms ± 0,05 ms); **Serial** a 9600 (16 640 ciclos por caractere, eco) e a 20 MHz; Serial0–3 no Mega; **Wire** com escravo que só vê os pinos (START, endereço 0x3C, ACK no pino, 160 ciclos por bit, `endTransmission` = 0) e sem escravo (NACK, = 2); `requestFrom` com START repetido num `EscravoI2c`; **SPI** a 1 MHz (128 ciclos por byte; MOSI refeito das bordas de SCK); watchdog em modo reset (MCUSR = 1 e depois 8) e em modo interrupção (62 em 1 s); power-down acordado pelo watchdog com `millis()` parado; captura de entrada em D8; `analogRead` e comparador |
| `hex.rs` | Intel HEX: linhas, endereço estendido, soma errada, linha inválida, fora da flash |

## Desempenho

`cargo run --release -p mcu-avr --example desempenho` (1 thread, 5 s emulados por cenário), no PC
de desenvolvimento (Windows, máquina compartilhada, release com LTO "thin"). "Antes" = 03/12/2026
antes da f7-avr-mais; "depois" = 03/12/2026 na integração 2 (mapa de E/S por modelo, SPI, TWI,
watchdog e comparador).

| Cenário | Antes (MHz) | Depois (MHz) | Depois, vezes o tempo real |
|---|---|---|---|
| Laço de ULA (SUBI/SBCI/BRNE) | 164 | 160 | 10x |
| Piscar PB5 (264 mil eventos de GPIO em 5 s) | 201 | 191 | 12x |
| Timer0 estourando a cada 256 ciclos + ISR | 294 | 277 | 17x |
| Timer1 CTC a cada 20 ciclos + ISR (carga extrema) | 89 | 91 | 5,7x |
| UART 115200 enviando sem parar | 235 | 225 | 14x |
| SLEEP acordando a cada 2048 ciclos | 10 144 | 7 780–7 965 | 486–498x |

Regressão acima de 10% só no SLEEP (−21%, repetida em duas medidas): cada despertar agora também
consulta SPI, TWI, watchdog e o gatilho do ADC (~60 ns a mais por evento). Aceita: é o custo dos
periféricos novos, o chip dormindo segue ~490x mais rápido que o tempo real e os cenários com
código rodando ficaram dentro de 10%.
