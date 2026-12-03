//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/uart.ts` e `src/utils/fifo.ts`.
//! Copyright (c) 2021 Uri Shaked.
//!
//! UART PL011 (UART0 e UART1). O transmissor é instantâneo (o byte sai na hora, sem o tempo
//! do baud rate) e o FIFO de transmissão está sempre vazio.

use std::collections::VecDeque;

const UARTDR: u32 = 0x0;
const UARTRSR: u32 = 0x4;
const UARTFR: u32 = 0x18;
const UARTILPR: u32 = 0x20;
const UARTIBRD: u32 = 0x24;
const UARTFBRD: u32 = 0x28;
const UARTLCR_H: u32 = 0x2c;
const UARTCR: u32 = 0x30;
const UARTIFLS: u32 = 0x34;
const UARTIMSC: u32 = 0x38;
const UARTRIS: u32 = 0x3c;
const UARTMIS: u32 = 0x40;
const UARTICR: u32 = 0x44;
const UARTDMACR: u32 = 0x48;

const FR_RXFF: u32 = 1 << 6;
const FR_TXFE: u32 = 1 << 7;
const FR_RXFE: u32 = 1 << 4;
const CR_RXE: u32 = 1 << 9;
const CR_TXE: u32 = 1 << 8;
const CR_UARTEN: u32 = 1;
const LCRH_FEN: u32 = 1 << 4;
const INT_TX: u32 = 1 << 5;
const INT_RX: u32 = 1 << 4;

const TAMANHO_FIFO: usize = 32;

#[derive(Debug, Clone)]
pub struct Uart {
    controle: u32,
    linha: u32,
    ifls: u32,
    dmacr: u32,
    fifo_rx: VecDeque<u8>,
    mascara_int: u32,
    status_int: u32,
    div_inteiro: u32,
    div_fracao: u32,
    /// Bytes que o firmware enviou, na ordem. O dono do emulador esvazia com `Rp2040::uart_saida`.
    pub saida: Vec<u8>,
}

impl Default for Uart {
    fn default() -> Self {
        Self::nova()
    }
}

impl Uart {
    pub fn nova() -> Self {
        Uart {
            controle: CR_RXE | CR_TXE,
            linha: 0,
            ifls: 0x12,
            dmacr: 0,
            fifo_rx: VecDeque::new(),
            mascara_int: 0,
            status_int: 0,
            div_inteiro: 0,
            div_fracao: 0,
            saida: Vec::new(),
        }
    }

    pub fn habilitada(&self) -> bool {
        self.controle & CR_UARTEN != 0
    }

    /// Divisor de baud (inteiro + fração/64).
    pub fn divisor(&self) -> f64 {
        f64::from(self.div_inteiro) + f64::from(self.div_fracao) / 64.0
    }

    /// Baud rate configurado, dado o `clk_peri`. Zero se o divisor ainda não foi escrito.
    pub fn baud(&self, clk_peri: u32) -> u32 {
        let d = self.divisor();
        if d == 0.0 {
            0
        } else {
            (f64::from(clk_peri) / (d * 16.0)).round() as u32
        }
    }

    /// Bits por caractere (5 a 8).
    pub fn bits_por_palavra(&self) -> u32 {
        5 + ((self.linha >> 5) & 3)
    }

    fn flags(&self) -> u32 {
        (if self.fifo_rx.len() >= TAMANHO_FIFO {
            FR_RXFF
        } else {
            0
        }) | (if self.fifo_rx.is_empty() { FR_RXFE } else { 0 })
            | FR_TXFE
    }

    /// Entrega um byte ao receptor (o circuito escreveu no pino RX).
    pub fn receber(&mut self, byte: u8) {
        if self.controle & (CR_UARTEN | CR_RXE) != (CR_UARTEN | CR_RXE) {
            return;
        }
        if self.fifo_rx.len() < TAMANHO_FIFO {
            self.fifo_rx.push_back(byte);
        }
        self.status_int |= INT_RX;
    }

    /// Nível da linha de interrupção.
    /// DREQ do TX (sempre pronto: o envio é instantâneo) ou do RX (tem byte), se o DMA da UART
    /// estiver ligado (UARTDMACR).
    pub fn dreq(&self, rx: bool) -> bool {
        if rx {
            self.dmacr & 1 != 0 && !self.fifo_rx.is_empty()
        } else {
            self.dmacr & 2 != 0
        }
    }

    pub fn irq(&self) -> bool {
        // o FIFO de transmissão é sempre vazio: a interrupção de TX fica sempre pendente
        (self.status_int | INT_TX) & self.mascara_int != 0
    }

    pub fn ler(&mut self, off: u32) -> u32 {
        match off {
            UARTDR => {
                let v = self.fifo_rx.pop_front().map_or(0, u32::from);
                if self.fifo_rx.is_empty() {
                    self.status_int &= !INT_RX;
                }
                v
            }
            UARTRSR => 0,
            UARTFR => self.flags(),
            UARTILPR => 0,
            UARTIBRD => self.div_inteiro,
            UARTFBRD => self.div_fracao,
            UARTLCR_H => self.linha,
            UARTCR => self.controle,
            UARTIFLS => self.ifls,
            UARTIMSC => self.mascara_int,
            UARTRIS => self.status_int | INT_TX,
            UARTMIS => (self.status_int | INT_TX) & self.mascara_int,
            UARTDMACR => self.dmacr,
            0xfe0 => 0x11,
            0xfe4 => 0x10,
            0xfe8 => 0x34,
            0xfec => 0x00,
            0xff0 => 0x0d,
            0xff4 => 0xf0,
            0xff8 => 0x05,
            0xffc => 0xb1,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, valor: u32, bruto: u32) {
        match off {
            UARTDR => {
                if self.controle & (CR_UARTEN | CR_TXE) == (CR_UARTEN | CR_TXE) {
                    self.saida.push(valor as u8);
                }
            }
            UARTIBRD => self.div_inteiro = valor & 0xffff,
            UARTFBRD => self.div_fracao = valor & 0x3f,
            UARTLCR_H => {
                self.linha = valor;
                if self.linha & LCRH_FEN == 0 {
                    // sem FIFO, o receptor tem 1 posição; mantemos o FIFO, só registramos
                }
            }
            UARTCR => self.controle = valor,
            UARTIFLS => self.ifls = valor & 0x3f,
            UARTIMSC => self.mascara_int = valor & 0x7ff,
            UARTICR => self.status_int &= !bruto,
            UARTDMACR => self.dmacr = valor & 7,
            _ => {}
        }
    }
}
