//! Família AVR: ATmega328P (Arduino Uno/Nano).
//!
//! Port para Rust do núcleo do [avr8js](https://github.com/wokwi/avr8js) (MIT, Uri Shaked): CPU
//! com todas as instruções do ATmega328P, GPIO com eventos datados, Timer0/1/2, USART0, ADC,
//! EEPROM e interrupções. O aviso de copyright do avr8js está em `THIRD_PARTY_LICENSES`.
//!
//! ```
//! use mcu_avr::Atmega328p;
//! let mut mcu = Atmega328p::novo();
//! // LDI R16,0x2A ; RJMP .-1
//! mcu.carregar_binario(&[0x0A, 0xE2, 0xFF, 0xCF]).unwrap();
//! mcu.executar_ciclos(10);
//! assert_eq!(mcu.registrador(16), 0x2A);
//! ```

mod adc;
mod cpu;
mod eeprom;
mod gpio;
mod hex;
mod mcu;
pub mod regs;
mod timer;
mod usart;

pub use gpio::{pino_arduino, EstadoPino, EventoGpio, Porta};
pub use hex::{ler_hex, ErroHex};
pub use mcu::{Atmega328p, ErroCarga};
pub use usart::ByteSerial;
