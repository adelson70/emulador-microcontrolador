//! Modelos de chip AVR: o que muda entre o ATmega328P (Uno/Nano) e o ATmega2560 (Mega).
//!
//! Código nosso, com os dados dos datasheets da Microchip ("Register Summary", "Interrupt
//! Vectors" e "Alternate Port Functions"). Cada pino é `(índice da porta no modelo, bit)`:
//! no ATmega328P as portas são B, C, D (0, 1, 2); no ATmega2560, A a L sem I (0 a 10).

use crate::gpio::Porta;
use crate::regs::*;
use crate::timer::{timer16, timer8, CfgTimer, DIV01, DIV2, OCFA, OCFB, OCFC, TOV};
use crate::usart::{usart, CfgUsart};

/// Pino do chip: (índice da porta no modelo, bit).
pub(crate) type PinoChip = (u8, u8);

/// Uma porta de E/S: letra e endereço de PINx (DDRx = PINx + 1, PORTx = PINx + 2).
pub(crate) struct CfgPorta {
    pub letra: Porta,
    pub pin: usize,
}

/// Como saber se um vetor de interrupção está pedindo atendimento.
#[derive(Clone, Copy)]
pub(crate) enum TipoVetor {
    /// RESET e vetores sem fonte modelada.
    Nenhum,
    /// Flag e bit de habilitação; `limpa` = o hardware zera a flag ao atender.
    Flag {
        flag_reg: u16,
        flag: u8,
        hab_reg: u16,
        hab: u8,
        limpa: bool,
    },
    /// EEPROM pronta: nível (EERIE e EEPE = 0).
    EeReady,
    /// INTn: por nível baixo ou pela flag de borda em EIFR.
    IntExterna(u8),
}

const fn f(flag_reg: usize, flag: u8, hab_reg: usize, hab: u8, limpa: bool) -> TipoVetor {
    TipoVetor::Flag {
        flag_reg: flag_reg as u16,
        flag,
        hab_reg: hab_reg as u16,
        hab,
        limpa,
    }
}

/// Os vetores de um timer de 16 bits na ordem do ATmega2560: CAPT, COMPA, COMPB, COMPC, OVF.
macro_rules! vetores_timer16 {
    ($tifr:expr, $timsk:expr) => {
        [
            f($tifr, 0x20, $timsk, 0x20, true),
            f($tifr, OCFA, $timsk, OCFA, true),
            f($tifr, OCFB, $timsk, OCFB, true),
            f($tifr, OCFC, $timsk, OCFC, true),
            f($tifr, TOV, $timsk, TOV, true),
        ]
    };
}

/// Características de um chip AVR.
pub struct Modelo {
    pub nome: &'static str,
    pub(crate) flash_palavras: usize,
    /// Tamanho do espaço de dados usado (último endereço + 1).
    pub(crate) fim_dados: usize,
    pub(crate) inicio_sram: usize,
    pub(crate) eeprom_bytes: usize,
    /// PC de 22 bits (3 bytes na pilha, CALL/RET/interrupção com 1 ciclo a mais).
    pub(crate) pc22: bool,
    pub(crate) portas: &'static [CfgPorta],
    pub(crate) vetores: &'static [TipoVetor],
    pub(crate) timers: &'static [CfgTimer],
    /// Pino Tn (clock externo) de cada timer.
    pub(crate) pino_t: &'static [Option<PinoChip>],
    /// Pino ICPn (captura de entrada) de cada timer.
    pub(crate) pino_icp: &'static [Option<PinoChip>],
    pub(crate) usarts: &'static [CfgUsart],
    /// Pino de INT0, INT1, …
    pub(crate) int_ext: &'static [PinoChip],
    /// PCMSK0..2: bit k de PCMSKn → pino.
    pub(crate) pcint: [[Option<PinoChip>; 8]; 3],
    /// SS, SCK, MOSI, MISO.
    pub(crate) spi: [PinoChip; 4],
    /// SCL, SDA.
    pub(crate) twi: [PinoChip; 2],
    /// AIN0 (entrada positiva do comparador), AIN1 (negativa).
    pub(crate) ain: [PinoChip; 2],
    /// ATmega2560 (ADC de 16 canais, referências 1,1 V/2,56 V).
    pub(crate) mega: bool,
}

impl Modelo {
    /// Quantos bytes de flash.
    pub fn flash_bytes(&self) -> usize {
        self.flash_palavras * 2
    }

    /// Quantos bytes de SRAM.
    pub fn sram_bytes(&self) -> usize {
        self.fim_dados - self.inicio_sram
    }

    pub fn eeprom_bytes(&self) -> usize {
        self.eeprom_bytes
    }

    /// Quantas USARTs.
    pub fn usarts(&self) -> usize {
        self.usarts.len()
    }

    /// Quantos canais de ADC.
    pub fn canais_adc(&self) -> usize {
        if self.mega {
            16
        } else {
            8
        }
    }

    /// Portas de E/S do chip, em ordem.
    pub fn portas(&self) -> impl Iterator<Item = Porta> + '_ {
        self.portas.iter().map(|p| p.letra)
    }

    /// Índice da porta neste chip.
    pub(crate) fn indice_porta(&self, porta: Porta) -> Option<usize> {
        self.portas.iter().position(|p| p.letra == porta)
    }
}

// ------------------------------------------------------------------ ATmega328P

const PORTAS_328P: [CfgPorta; 3] = [
    CfgPorta {
        letra: Porta::B,
        pin: 0x23,
    },
    CfgPorta {
        letra: Porta::C,
        pin: 0x26,
    },
    CfgPorta {
        letra: Porta::D,
        pin: 0x29,
    },
];

const VETORES_328P: [TipoVetor; 26] = [
    TipoVetor::Nenhum,                               // 0 RESET
    TipoVetor::IntExterna(0),                        // 1 INT0
    TipoVetor::IntExterna(1),                        // 2 INT1
    f(PCIFR, 1, PCICR, 1, true),                     // 3 PCINT0
    f(PCIFR, 2, PCICR, 2, true),                     // 4 PCINT1
    f(PCIFR, 4, PCICR, 4, true),                     // 5 PCINT2
    f(WDTCSR, 0x80, WDTCSR, 0x40, true),             // 6 WDT
    f(0x37, OCFA, 0x70, OCFA, true),                 // 7 TIMER2 COMPA
    f(0x37, OCFB, 0x70, OCFB, true),                 // 8 TIMER2 COMPB
    f(0x37, TOV, 0x70, TOV, true),                   // 9 TIMER2 OVF
    f(0x36, 0x20, 0x6F, 0x20, true),                 // 10 TIMER1 CAPT
    f(0x36, OCFA, 0x6F, OCFA, true),                 // 11 TIMER1 COMPA
    f(0x36, OCFB, 0x6F, OCFB, true),                 // 12 TIMER1 COMPB
    f(0x36, TOV, 0x6F, TOV, true),                   // 13 TIMER1 OVF
    f(0x35, OCFA, 0x6E, OCFA, true),                 // 14 TIMER0 COMPA
    f(0x35, OCFB, 0x6E, OCFB, true),                 // 15 TIMER0 COMPB
    f(0x35, TOV, 0x6E, TOV, true),                   // 16 TIMER0 OVF
    f(SPSR, 0x80, SPCR, 0x80, true),                 // 17 SPI STC
    f(UCSR0A, 0x80, UCSR0B, 0x80, false),            // 18 USART RX
    f(UCSR0A, 0x20, UCSR0B, 0x20, false),            // 19 USART UDRE
    f(UCSR0A, 0x40, UCSR0B, 0x40, true),             // 20 USART TX
    f(ADCSRA, 0x10, ADCSRA, 0x08, true),             // 21 ADC
    TipoVetor::EeReady,                              // 22 EE READY
    f(ACSR, 0x10, ACSR, 0x08, true),                 // 23 ANALOG COMP
    f(TWCR, 0x80, TWCR, 0x01, false),                // 24 TWI
    f(0x57, 0x80, 0x57, 0x80, true),                 // 25 SPM READY
];

const TIMERS_328P: [CfgTimer; 3] = [
    timer8(0x44, 0x35, 0x6E, [(2, 6), (2, 5)], DIV01, true),
    timer16(0x80, 0x36, 0x6F, 2, [(0, 1), (0, 2), (0, 0)]),
    timer8(0xB0, 0x37, 0x70, [(0, 3), (2, 3)], DIV2, false),
];

const USARTS_328P: [CfgUsart; 1] = [usart(0xC0)];

const fn grupo(porta: u8, n: u8) -> [Option<PinoChip>; 8] {
    let mut g = [None; 8];
    let mut i = 0;
    while i < n {
        g[i as usize] = Some((porta, i));
        i += 1;
    }
    g
}

/// ATmega328P (Arduino Uno e Nano): 32 KB de flash, 2 KB de SRAM, 1 KB de EEPROM.
pub static ATMEGA328P: Modelo = Modelo {
    nome: "atmega328p",
    flash_palavras: 0x4000,
    fim_dados: 0x900,
    inicio_sram: 0x100,
    eeprom_bytes: 1024,
    pc22: false,
    portas: &PORTAS_328P,
    vetores: &VETORES_328P,
    timers: &TIMERS_328P,
    pino_t: &[Some((2, 4)), Some((2, 5)), None],
    pino_icp: &[None, Some((0, 0)), None],
    usarts: &USARTS_328P,
    int_ext: &[(2, 2), (2, 3)],
    pcint: [grupo(0, 8), grupo(1, 7), grupo(2, 8)],
    spi: [(0, 2), (0, 5), (0, 3), (0, 4)],
    twi: [(1, 5), (1, 4)],
    ain: [(2, 6), (2, 7)],
    mega: false,
};

// ------------------------------------------------------------------ ATmega2560

const fn porta(letra: Porta, pin: usize) -> CfgPorta {
    CfgPorta { letra, pin }
}

const PORTAS_2560: [CfgPorta; 11] = [
    porta(Porta::A, 0x20),
    porta(Porta::B, 0x23),
    porta(Porta::C, 0x26),
    porta(Porta::D, 0x29),
    porta(Porta::E, 0x2C),
    porta(Porta::F, 0x2F),
    porta(Porta::G, 0x32),
    porta(Porta::H, 0x100),
    porta(Porta::J, 0x103),
    porta(Porta::K, 0x106),
    porta(Porta::L, 0x109),
];

const fn vetores_2560() -> [TipoVetor; 57] {
    let mut v = [TipoVetor::Nenhum; 57];
    let mut n = 0;
    while n < 8 {
        v[1 + n] = TipoVetor::IntExterna(n as u8); // 1..8 INT0..INT7
        n += 1;
    }
    v[9] = f(PCIFR, 1, PCICR, 1, true);
    v[10] = f(PCIFR, 2, PCICR, 2, true);
    v[11] = f(PCIFR, 4, PCICR, 4, true);
    v[12] = f(WDTCSR, 0x80, WDTCSR, 0x40, true);
    v[13] = f(0x37, OCFA, 0x70, OCFA, true); // TIMER2 COMPA
    v[14] = f(0x37, OCFB, 0x70, OCFB, true);
    v[15] = f(0x37, TOV, 0x70, TOV, true);
    let t1 = vetores_timer16!(0x36, 0x6F); // 16..20
    let mut i = 0;
    while i < 5 {
        v[16 + i] = t1[i];
        i += 1;
    }
    v[21] = f(0x35, OCFA, 0x6E, OCFA, true); // TIMER0 COMPA
    v[22] = f(0x35, OCFB, 0x6E, OCFB, true);
    v[23] = f(0x35, TOV, 0x6E, TOV, true);
    v[24] = f(SPSR, 0x80, SPCR, 0x80, true);
    v[25] = f(0xC0, 0x80, 0xC1, 0x80, false); // USART0 RX
    v[26] = f(0xC0, 0x20, 0xC1, 0x20, false);
    v[27] = f(0xC0, 0x40, 0xC1, 0x40, true);
    v[28] = f(ACSR, 0x10, ACSR, 0x08, true);
    v[29] = f(ADCSRA, 0x10, ADCSRA, 0x08, true);
    v[30] = TipoVetor::EeReady;
    let t3 = vetores_timer16!(0x38, 0x71); // 31..35
    i = 0;
    while i < 5 {
        v[31 + i] = t3[i];
        i += 1;
    }
    v[36] = f(0xC8, 0x80, 0xC9, 0x80, false); // USART1
    v[37] = f(0xC8, 0x20, 0xC9, 0x20, false);
    v[38] = f(0xC8, 0x40, 0xC9, 0x40, true);
    v[39] = f(TWCR, 0x80, TWCR, 0x01, false);
    v[40] = f(0x57, 0x80, 0x57, 0x80, true);
    let t4 = vetores_timer16!(0x39, 0x72); // 41..45
    let t5 = vetores_timer16!(0x3A, 0x73); // 46..50
    i = 0;
    while i < 5 {
        v[41 + i] = t4[i];
        v[46 + i] = t5[i];
        i += 1;
    }
    v[51] = f(0xD0, 0x80, 0xD1, 0x80, false); // USART2
    v[52] = f(0xD0, 0x20, 0xD1, 0x20, false);
    v[53] = f(0xD0, 0x40, 0xD1, 0x40, true);
    v[54] = f(0x130, 0x80, 0x131, 0x80, false); // USART3
    v[55] = f(0x130, 0x20, 0x131, 0x20, false);
    v[56] = f(0x130, 0x40, 0x131, 0x40, true);
    v
}

const VETORES_2560: [TipoVetor; 57] = vetores_2560();

// Índices das portas no ATmega2560.
const PB: u8 = 1;
const PD: u8 = 3;
const PE: u8 = 4;
const PG: u8 = 6;
const PH: u8 = 7;
const PJ: u8 = 8;
const PK: u8 = 9;
const PL: u8 = 10;

const TIMERS_2560: [CfgTimer; 6] = [
    timer8(0x44, 0x35, 0x6E, [(PB, 7), (PG, 5)], DIV01, true),
    timer16(0x80, 0x36, 0x6F, 3, [(PB, 5), (PB, 6), (PB, 7)]),
    timer8(0xB0, 0x37, 0x70, [(PB, 4), (PH, 6)], DIV2, false),
    timer16(0x90, 0x38, 0x71, 3, [(PE, 3), (PE, 4), (PE, 5)]),
    timer16(0xA0, 0x39, 0x72, 3, [(PH, 3), (PH, 4), (PH, 5)]),
    timer16(0x120, 0x3A, 0x73, 3, [(PL, 3), (PL, 4), (PL, 5)]),
];

const USARTS_2560: [CfgUsart; 4] = [usart(0xC0), usart(0xC8), usart(0xD0), usart(0x130)];

/// ATmega2560 (Arduino Mega 2560): 256 KB de flash, 8 KB de SRAM, 4 KB de EEPROM.
pub static ATMEGA2560: Modelo = Modelo {
    nome: "atmega2560",
    flash_palavras: 0x20000,
    fim_dados: 0x2200,
    inicio_sram: 0x200,
    eeprom_bytes: 4096,
    pc22: true,
    portas: &PORTAS_2560,
    vetores: &VETORES_2560,
    timers: &TIMERS_2560,
    pino_t: &[
        Some((PD, 7)),
        Some((PD, 6)),
        None,
        Some((PE, 6)),
        Some((PH, 7)),
        Some((PL, 2)),
    ],
    pino_icp: &[
        None,
        Some((PD, 4)),
        None,
        Some((PE, 7)),
        Some((PL, 0)),
        Some((PL, 1)),
    ],
    usarts: &USARTS_2560,
    int_ext: &[
        (PD, 0),
        (PD, 1),
        (PD, 2),
        (PD, 3),
        (PE, 4),
        (PE, 5),
        (PE, 6),
        (PE, 7),
    ],
    pcint: [
        grupo(PB, 8),
        [
            Some((PE, 0)),
            Some((PJ, 0)),
            Some((PJ, 1)),
            Some((PJ, 2)),
            Some((PJ, 3)),
            Some((PJ, 4)),
            Some((PJ, 5)),
            Some((PJ, 6)),
        ],
        grupo(PK, 8),
    ],
    spi: [(PB, 0), (PB, 1), (PB, 2), (PB, 3)],
    twi: [(PD, 0), (PD, 1)],
    ain: [(PE, 2), (PE, 3)],
    mega: true,
};
