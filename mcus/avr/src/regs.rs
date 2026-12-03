//! Mapa de memória e endereços de registradores (espaço de dados).
//!
//! Os endereços valem para o ATmega328P e para o ATmega2560 (os que só existem num deles estão
//! marcados). O que muda de um chip para o outro fica em `modelo.rs`.
//!
//! Endereços conferidos com o datasheet (seção "Register Summary"). Os mesmos valores aparecem
//! nas tabelas de configuração do avr8js (MIT, Uri Shaked).

/// Tamanho do vetor interno do espaço de dados: o do maior chip (ATmega2560: 32 registradores,
/// 64 de E/S, 416 de E/S estendida e 8 KB de SRAM). O ATmega328P usa só os primeiros 0x900.
pub const TAM_DADOS: usize = 0x2200;
/// ATmega328P: primeiro endereço da SRAM.
pub const INICIO_SRAM: usize = 0x100;
/// ATmega328P: último endereço da SRAM (valor inicial do ponteiro de pilha).
pub const FIM_SRAM: u16 = 0x8FF;
/// ATmega328P: flash de 32 KB = 16 K palavras de 16 bits.
pub const FLASH_PALAVRAS: usize = 0x4000;
/// ATmega328P: EEPROM de 1 KB.
pub const EEPROM_BYTES: usize = 1024;

pub const SPL: usize = 0x5D;
pub const SPH: usize = 0x5E;
pub const SREG: usize = 0x5F;

// Bits do SREG.
pub const FLAG_C: u8 = 1 << 0;
pub const FLAG_Z: u8 = 1 << 1;
pub const FLAG_N: u8 = 1 << 2;
pub const FLAG_V: u8 = 1 << 3;
pub const FLAG_S: u8 = 1 << 4;
pub const FLAG_H: u8 = 1 << 5;
pub const FLAG_T: u8 = 1 << 6;
pub const FLAG_I: u8 = 1 << 7;

// GPIO (endereços de dados). Índice 0 = B, 1 = C, 2 = D.
pub const PIN: [usize; 3] = [0x23, 0x26, 0x29];
pub const DDR: [usize; 3] = [0x24, 0x27, 0x2A];
pub const PORT: [usize; 3] = [0x25, 0x28, 0x2B];

// Interrupções externas e de mudança de pino.
pub const PCIFR: usize = 0x3B;
pub const EIFR: usize = 0x3C;
pub const EIMSK: usize = 0x3D;
pub const PCICR: usize = 0x68;
pub const EICRA: usize = 0x69;
pub const PCMSK: [usize; 3] = [0x6B, 0x6C, 0x6D];

// Sono, reset, ponteiros estendidos.
pub const SMCR: usize = 0x53;
pub const MCUSR: usize = 0x54;
pub const MCUCR: usize = 0x55;
/// Só no ATmega2560: byte alto de Z para ELPM.
pub const RAMPZ: usize = 0x5B;
/// Só no ATmega2560: byte alto de Z para EIJMP/EICALL.
pub const EIND: usize = 0x5C;
pub const WDTCSR: usize = 0x60;
/// Só no ATmega2560: controle de INT4..INT7.
pub const EICRB: usize = 0x6A;

// SPI.
pub const SPCR: usize = 0x4C;
pub const SPSR: usize = 0x4D;
pub const SPDR: usize = 0x4E;

// Comparador analógico.
pub const ACSR: usize = 0x50;

// TWI (I2C).
pub const TWBR: usize = 0xB8;
pub const TWSR: usize = 0xB9;
pub const TWAR: usize = 0xBA;
pub const TWDR: usize = 0xBB;
pub const TWCR: usize = 0xBC;

// EEPROM.
pub const EECR: usize = 0x3F;
pub const EEDR: usize = 0x40;
pub const EEARL: usize = 0x41;
pub const EEARH: usize = 0x42;

// ADC.
pub const ADCL: usize = 0x78;
pub const ADCH: usize = 0x79;
pub const ADCSRA: usize = 0x7A;
pub const ADCSRB: usize = 0x7B;
pub const ADMUX: usize = 0x7C;

// USART0.
pub const UCSR0A: usize = 0xC0;
pub const UCSR0B: usize = 0xC1;
pub const UCSR0C: usize = 0xC2;
pub const UBRR0L: usize = 0xC4;
pub const UBRR0H: usize = 0xC5;
pub const UDR0: usize = 0xC6;

// Números dos vetores de interrupção do ATmega328P (o endereço de palavra é 2 × número, também
// no ATmega2560, cuja tabela está em `modelo.rs`).
pub const VET_RESET: usize = 0;
pub const VET_INT0: usize = 1;
pub const VET_INT1: usize = 2;
pub const VET_PCINT0: usize = 3;
pub const VET_PCINT1: usize = 4;
pub const VET_PCINT2: usize = 5;
pub const VET_WDT: usize = 6;
pub const VET_TIMER2_COMPA: usize = 7;
pub const VET_TIMER2_COMPB: usize = 8;
pub const VET_TIMER2_OVF: usize = 9;
pub const VET_TIMER1_CAPT: usize = 10;
pub const VET_TIMER1_COMPA: usize = 11;
pub const VET_TIMER1_COMPB: usize = 12;
pub const VET_TIMER1_OVF: usize = 13;
pub const VET_TIMER0_COMPA: usize = 14;
pub const VET_TIMER0_COMPB: usize = 15;
pub const VET_TIMER0_OVF: usize = 16;
pub const VET_SPI: usize = 17;
pub const VET_USART_RX: usize = 18;
pub const VET_USART_UDRE: usize = 19;
pub const VET_USART_TX: usize = 20;
pub const VET_ADC: usize = 21;
pub const VET_EE_READY: usize = 22;
pub const VET_ACOMP: usize = 23;
pub const VET_TWI: usize = 24;
pub const VET_SPM: usize = 25;
pub const NUM_VETORES: usize = 26;
