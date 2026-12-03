//! Família AVR: ATmega328P (Arduino Uno/Nano) e ATmega2560 (Arduino Mega 2560).
//!
//! Port para Rust do núcleo do [avr8js](https://github.com/wokwi/avr8js) (MIT, Uri Shaked): CPU,
//! GPIO com eventos datados, timers, USART, ADC, EEPROM, SPI, TWI, watchdog e interrupções. O
//! aviso de copyright do avr8js está em `THIRD_PARTY_LICENSES`. O que mudou e o que é código
//! nosso está no cabeçalho de cada arquivo.
//!
//! ```
//! use mcu_avr::McuAvr;
//! let mut mcu = McuAvr::novo(); // ATmega328P a 16 MHz
//! // LDI R16,0x2A ; RJMP .-1
//! mcu.carregar_binario(&[0x0A, 0xE2, 0xFF, 0xCF]).unwrap();
//! mcu.executar_ciclos(10);
//! assert_eq!(mcu.registrador(16), 0x2A);
//! ```

mod adc;
mod comparador;
mod cpu;
mod eeprom;
mod gpio;
mod hex;
mod mcu;
pub mod modelo;
pub mod regs;
mod spi;
mod timer;
mod twi;
mod usart;
mod watchdog;

pub use gpio::{
    numero_arduino_mega, pino_arduino, pino_arduino_mega, EstadoPino, EventoGpio, Porta,
};
pub use hex::{ler_hex, ErroHex};
pub use mcu::{Atmega328p, ErroCarga, McuAvr};
pub use modelo::{Modelo, ATMEGA2560, ATMEGA328P};
pub use spi::TransferenciaSpi;
pub use twi::{EscravoI2c, EventoI2c, TipoEventoI2c};
pub use usart::ByteSerial;
