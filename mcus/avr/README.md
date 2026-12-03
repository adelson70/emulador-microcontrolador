# mcus/avr — família AVR (ATmega328P)

Crate `mcu-avr`. Emula o **ATmega328P** (Arduino Uno e Nano) a 16 MHz por padrão. É um port
para Rust do núcleo do [avr8js](https://github.com/wokwi/avr8js) (MIT, Uri Shaked; commit
`bee6f0a94e0e27786f6bc21aee3c775849fb50fd`). Aviso de copyright em `THIRD_PARTY_LICENSES`
e em `docs/07`. Sem dependências externas.

## O que o código tem

| Módulo | O quê |
|---|---|
| `cpu.rs` | Decodificação e execução de todas as instruções do ATmega328P, flags e ciclos |
| `mcu.rs` | `Atmega328p`: memória, relógio, tabela de 26 vetores, GPIO, API pública |
| `gpio.rs` | PORTB, PORTC, PORTD: eventos datados, pull-up, sobreposição pelos timers |
| `timer.rs` | Timer0, Timer1 (16 bits) e Timer2: normal, CTC, PWM rápido, PWM de fase (e freq.) correta |
| `usart.rs` | USART0 assíncrona: TX com buffer duplo, RX com FIFO de 2 bytes, interrupções |
| `adc.rs` | ADC de 10 bits, conversão única e rodar livre, tensões dos canais vindas de fora |
| `eeprom.rs` | EEPROM de 1 KB com a janela do EEMPE e o tempo de gravação do datasheet |
| `hex.rs` | Leitor de Intel HEX (tipos 00 a 05, soma de verificação) |

## Uso

```rust
use mcu_avr::{Atmega328p, Porta};
use std::time::Duration;

let mut mcu = Atmega328p::novo();               // 16 MHz
mcu.carregar_hex(&std::fs::read_to_string("blink.hex")?)?;
mcu.executar_por(Duration::from_secs(2));       // 2 s emulados
for e in mcu.eventos_gpio() {                   // mudanças de pino, em ordem de ciclo
    if e.porta == Porta::B && e.mudou(5) {
        println!("PB5 = {} em {} ns", e.nivel(5), mcu.ciclo_para_ns(e.ciclo));
    }
}
print!("{}", String::from_utf8_lossy(&mcu.serial_texto())); // saída da UART0
```

Entradas de fora: `definir_pino(porta, pino, Some(nivel))` (botão, sensor), `None` solta o pino;
`serial_receber(&[u8])` (RX); `adc_definir_canal(canal, volts)`.
Mapa dos pinos do Arduino: `pino_arduino(n)` (D0–D7 = PD0–PD7, D8–D13 = PB0–PB5, A0–A5 = PC0–PC5).

### Tempo e eventos

- O relógio é o contador de ciclos de CPU. `ciclo_para_ns` converte. A 16 MHz, 1 ciclo = 62,5 ns.
- Cada efeito nos pinos (GPIO e saídas OC0x/OC1x/OC2x dos timers) sai com o **ciclo em que
  valeu** (`EventoGpio::ciclo`). A UART marca cada byte no ciclo em que o último bit terminou
  (`ByteSerial::ciclo`).
- Os timers não contam tick a tick: saltam de marco em marco (casamento de comparação, TOP,
  BOTTOM). Dormir (`SLEEP`) também salta até o próximo evento. Por isso um programa ocioso roda
  centenas de vezes mais rápido que o tempo real.

### Ligação com o núcleo comum

O crate `nucleo` (trait `Microcontrolador`) ainda não está na `main`. Por isso a API é própria
(`Atmega328p`). Ela já tem o formato do que o trait pede: `carregar_*`, `reiniciar`,
`executar_ate(ciclo)` e `eventos_gpio()` datados, `definir_pino`, serial por bytes. Quem integra
só precisa escrever o adaptador (ciclo → `Instante`, `EventoGpio` → `EventoPino`).

## Instruções

Todas as do ATmega328P, menos SPM, com ciclos
do datasheet (CBI/SBI 2, LD/ST/LDS/STS/PUSH/POP 2, LPM 3, JMP 3, CALL 4, RCALL 3, RET/RETI 4,
desvio tomado 2, `skip` +1 ou +2, interrupção 4):

- Aritméticas e lógicas: ADD, ADC, ADIW, SUB, SUBI, SBC, SBCI, SBIW, AND, ANDI, OR, ORI, EOR, COM,
  NEG, SBR, CBR, INC, DEC, TST, CLR, SER, MUL, MULS, MULSU, FMUL, FMULS, FMULSU.
- Desvio: RJMP, IJMP, JMP, RCALL, ICALL, CALL, RET, RETI, CPSE, CP, CPC, CPI, SBRC, SBRS, SBIC,
  SBIS, BRBS, BRBC, BREQ, BRNE, BRCS, BRCC, BRSH, BRLO, BRMI, BRPL, BRGE, BRLT, BRHS, BRHC, BRTS,
  BRTC, BRVS, BRVC, BRIE, BRID.
- Transferência: MOV, MOVW, LDI, LDS, LD (X, X+, -X, Y, Y+, -Y, Z, Z+, -Z), LDD, STS, ST, STD, LPM
  (três formas), IN, OUT, PUSH, POP.
- Bits: SBI, CBI, LSL, LSR, ROL, ROR, ASR, SWAP, BSET, BCLR, BST, BLD, SEC, CLC, SEN, CLN, SEZ, CLZ,
  SEI, CLI, SES, CLS, SEV, CLV, SET, CLT, SEH, CLH.
- Controle: NOP, SLEEP (modo idle e demais: só para a CPU, não desliga periféricos), WDR e BREAK
  (sem efeito).

**Não executam (viram NOP e entram em `instrucoes_desconhecidas()`):** SPM (autoprogramação),
e as que o ATmega328P não tem: EIJMP, EICALL, ELPM, LAC, LAS, LAT, XCH, DES.

## O que falta (limites conhecidos)

- **SPI, TWI (I2C), comparador analógico, watchdog e captura de entrada (ICP1) não estão
  modelados.** Os registradores existem como memória comum; nada reage a eles. SPI e TWI são o
  próximo passo (o `docs/08` decide a fase).
- Só o disparo do ADC em rodar livre (ADTS = 0). Os outros gatilhos (comparador, INT0, comparação
  dos timers) não disparam. Sem amostragem diferencial nem ganho; o sensor de temperatura é fixo
  em 25 °C.
- Modos de sono: `SLEEP` só vale com `SE` ligado e acorda em qualquer interrupção habilitada,
  em todos os modos (inclusive power-down, onde o relógio dos timers deveria parar).
- A flag de comparação do timer sobe no tick em que o contador chega ao valor de OCR (convenção
  do avr8js); no chip real sobe um tick depois. O período de cada modo é igual.
- `PRR` (economia de energia), `MCUSR`, fusíveis, lock bits e `OSCCAL` são memória comum.
- Gravação na EEPROM: 3,6 ms apagar+gravar, 1,8 ms só um dos dois (datasheet: 3,4 ms e 1,8 ms).
- Sem clock diferente de 16 MHz nos testes (a API aceita `com_frequencia`, mas só 16 MHz foi
  conferido).
- Sem comparação direta com o avr8js nem com um ATmega328P real: os testes usam valores do
  datasheet e fórmulas escritas de outro jeito (ver abaixo).

## Testes (`testes/`)

`cargo test -p mcu-avr`. Os programas são montados à mão: `testes/comum/mod.rs` é um montador
mínimo (funções que devolvem o opcode) e `com_vetores` monta a tabela de interrupções.

| Arquivo | Cobre |
|---|---|
| `instrucoes.rs` | Resultado, flags e ciclos de cada família de instrução; **ADD, ADC, SUB, SBC, CP, CPC, AND, OR, EOR conferidos contra fórmulas independentes para os 65 536 pares de operandos** |
| `gpio.rs` | Piscar PB5 com período exato em ciclos (3n+2 alto, 3n+4 baixo) e a 0,5 s a 16 MHz; pull-up; PINx inverte PORTx; PCINT0; INT0 |
| `timers.rs` | Contagem por prescaler; estouro com ISR a cada 2048 ciclos; **Timer1 em CTC gerando interrupção a cada 8000 ciclos**; PWM de servo 50 Hz (OC1A); `analogWrite` em OC0A; Timer2; clock externo T0; fase correta |
| `usart.rs` | **"Ola\n" a 9600 baud (16 640 ciclos por caractere, 1,04 ms)**; 115200 com U2X; eco; interrupções RX, TX e UDRE |
| `perifericos.rs` | ADC (escala, ADLAR, AREF, rodar livre com interrupção); EEPROM (leitura, gravação com tempo, janela do EEMPE, interrupção); sono; latência de 4 ciclos; SEI; prioridade de vetores |
| `hex.rs` | Intel HEX: linhas, endereço estendido, soma errada, linha inválida, fora da flash |

## Desempenho

`cargo run --release -p mcu-avr --example desempenho` (1 thread, 5 s emulados por cenário).
Medido em 03/12/2026 no PC de desenvolvimento (Windows, máquina compartilhada, perfil release
com LTO "thin"):

| Cenário | MHz emulados | vezes o tempo real |
|---|---|---|
| Laço de ULA (SUBI/SBCI/BRNE) | 164 | 10x |
| Piscar PB5 (264 mil eventos de GPIO em 5 s) | 201 | 12x |
| Timer0 estourando a cada 256 ciclos + ISR | 294 | 18x |
| Timer1 CTC a cada 20 ciclos + ISR (carga extrema) | 89 | 5,6x |
| UART 115200 enviando sem parar | 235 | 15x |
| SLEEP acordando a cada 2048 ciclos | 10 144 | 634x |

O `docs/13` ainda não tem meta para o AVR. Tempo real é 16 MHz emulados; o pior cenário medido
fica 5,6 vezes acima. Dá para rodar várias placas Uno por núcleo do PC. Os números variam com a
carga da máquina (medido com outros builds rodando).
