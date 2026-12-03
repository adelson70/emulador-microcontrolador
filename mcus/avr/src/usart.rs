//! USART em modo assíncrono (USART0 do ATmega328P; USART0 a USART3 do ATmega2560).
//!
//! Baseado no modelo `AVRUSART` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES), com o
//! mesmo cálculo de tempo por caractere. Diferenças: o transmissor tem registrador de deslocamento
//! mais o buffer de UDR0 (dois níveis, como no chip) e cada byte sai datado no ciclo em que o
//! último bit termina; o receptor tem FIFO de 2 bytes e marca overrun (DOR).

use crate::regs::*;
use std::collections::VecDeque;

const RXC: u8 = 0x80;
const TXC: u8 = 0x40;
const UDRE: u8 = 0x20;
const DOR: u8 = 0x08;
const U2X: u8 = 0x02;
const MPCM: u8 = 0x01;
const TXEN: u8 = 0x08;
const RXEN: u8 = 0x10;
const UCSZ2: u8 = 0x04;

/// Endereços de uma USART.
pub(crate) struct CfgUsart {
    pub ucsra: usize,
    pub ucsrb: usize,
    pub ucsrc: usize,
    pub ubrrl: usize,
    pub ubrrh: usize,
    pub udr: usize,
}

/// USART com UCSRnA em `base` (UCSRnB = base+1, UCSRnC = base+2, UBRRn = base+4/5, UDRn = base+6).
pub(crate) const fn usart(base: usize) -> CfgUsart {
    CfgUsart {
        ucsra: base,
        ucsrb: base + 1,
        ucsrc: base + 2,
        ubrrl: base + 4,
        ubrrh: base + 5,
        udr: base + 6,
    }
}

/// Byte que o firmware enviou pela UART, datado no fim do último bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteSerial {
    pub ciclo: u64,
    pub byte: u8,
}

pub(crate) struct Usart {
    pub cfg: &'static CfgUsart,
    tx_fim: u64,
    tx_buffer: Option<u8>,
    rx_fila: VecDeque<u8>,
    rx_proximo: u64,
    rx_fifo: [u8; 2],
    rx_n: usize,
    pub saida: Vec<ByteSerial>,
}

impl Usart {
    pub fn nova(cfg: &'static CfgUsart) -> Self {
        Usart {
            cfg,
            tx_fim: u64::MAX,
            tx_buffer: None,
            rx_fila: VecDeque::new(),
            rx_proximo: u64::MAX,
            rx_fifo: [0; 2],
            rx_n: 0,
            saida: Vec::new(),
        }
    }

    pub fn reiniciar(&mut self, dados: &mut [u8; TAM_DADOS]) {
        let cfg = self.cfg;
        *self = Usart::nova(cfg);
        dados[cfg.ucsra] = UDRE;
        dados[cfg.ucsrb] = 0;
        dados[cfg.ucsrc] = 0x06; // 8 bits por caractere
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.tx_fim.min(self.rx_proximo)
    }

    fn ubrr(&self, dados: &[u8; TAM_DADOS]) -> u64 {
        (((dados[self.cfg.ubrrh] & 0x0F) as u64) << 8) | dados[self.cfg.ubrrl] as u64
    }

    fn bits_por_caractere(&self, dados: &[u8; TAM_DADOS]) -> u64 {
        let ucsz = ((dados[self.cfg.ucsrc] >> 1) & 3) | (dados[self.cfg.ucsrb] & UCSZ2);
        match ucsz {
            0 => 5,
            1 => 6,
            2 => 7,
            3 => 8,
            _ => 9,
        }
    }

    /// Ciclos de CPU que um caractere leva na linha (início + dados + paridade + parada).
    pub fn ciclos_por_caractere(&self, dados: &[u8; TAM_DADOS]) -> u64 {
        let c = self.cfg;
        let mult = if dados[c.ucsra] & U2X != 0 { 8 } else { 16 };
        let paridade = if dados[c.ucsrc] & 0x20 != 0 { 1 } else { 0 };
        let parada = if dados[c.ucsrc] & 0x08 != 0 { 2 } else { 1 };
        (self.ubrr(dados) + 1) * mult * (1 + self.bits_por_caractere(dados) + parada + paridade)
    }

    /// Baud rate configurado, para a frequência de CPU `freq`.
    pub fn baud(&self, dados: &[u8; TAM_DADOS], freq: u32) -> u32 {
        let mult = if dados[self.cfg.ucsra] & U2X != 0 {
            8
        } else {
            16
        };
        (freq as u64 / (mult * (1 + self.ubrr(dados)))) as u32
    }

    fn iniciar_tx(&mut self, inicio: u64, dados: &[u8; TAM_DADOS], byte: u8) {
        self.tx_fim = inicio + self.ciclos_por_caractere(dados);
        self.saida.push(ByteSerial {
            ciclo: self.tx_fim,
            byte,
        });
    }

    /// Escrita em UDRn. O byte só entra se o transmissor estiver habilitado.
    pub fn escrever_udr(&mut self, v: u8, ciclo: u64, dados: &mut [u8; TAM_DADOS]) {
        if dados[self.cfg.ucsrb] & TXEN == 0 {
            return;
        }
        if self.tx_fim == u64::MAX {
            // Transmissor ocioso: o byte vai direto para o registrador de deslocamento.
            self.iniciar_tx(ciclo, dados, v);
        } else if self.tx_buffer.is_none() {
            self.tx_buffer = Some(v);
            dados[self.cfg.ucsra] &= !UDRE;
        }
        // Com o buffer cheio (UDRE = 0) o hardware ignora a escrita.
    }

    /// Leitura de UDRn: tira o byte mais antigo do FIFO de recepção.
    pub fn ler_udr(&mut self, dados: &mut [u8; TAM_DADOS]) -> u8 {
        if self.rx_n == 0 {
            return 0;
        }
        let v = self.rx_fifo[0];
        self.rx_fifo[0] = self.rx_fifo[1];
        self.rx_n -= 1;
        if self.rx_n == 0 {
            dados[self.cfg.ucsra] &= !RXC;
        }
        v
    }

    /// Escrita em UCSRnA: só U2X e MPCM são graváveis; TXC se limpa escrevendo 1.
    pub fn escrever_ucsra(&mut self, v: u8, dados: &mut [u8; TAM_DADOS]) {
        let mut novo = dados[self.cfg.ucsra] & !(U2X | MPCM);
        novo |= v & (U2X | MPCM);
        if v & TXC != 0 {
            novo &= !TXC;
        }
        dados[self.cfg.ucsra] = novo;
    }

    pub fn escrever_ucsrb(&mut self, v: u8, dados: &mut [u8; TAM_DADOS]) {
        let antigo = dados[self.cfg.ucsrb];
        dados[self.cfg.ucsrb] = v;
        if v & TXEN != 0 && antigo & TXEN == 0 {
            dados[self.cfg.ucsra] |= UDRE;
        }
        if v & RXEN == 0 && antigo & RXEN != 0 {
            self.rx_n = 0;
            dados[self.cfg.ucsra] &= !(RXC | DOR);
        }
    }

    /// Enfileira bytes vindos de fora (o outro lado da linha). Cada byte chega depois do tempo
    /// de um caractere, um atrás do outro.
    pub fn receber(&mut self, bytes: &[u8], agora: u64, dados: &[u8; TAM_DADOS]) {
        if bytes.is_empty() {
            return;
        }
        let ocioso = self.rx_fila.is_empty() && self.rx_proximo == u64::MAX;
        self.rx_fila.extend(bytes.iter().copied());
        if ocioso {
            self.rx_proximo = agora + self.ciclos_por_caractere(dados);
        }
    }

    pub fn processar(&mut self, agora: u64, dados: &mut [u8; TAM_DADOS]) {
        while self.tx_fim <= agora {
            let fim = self.tx_fim;
            if let Some(b) = self.tx_buffer.take() {
                self.iniciar_tx(fim, dados, b);
                dados[self.cfg.ucsra] |= UDRE;
            } else {
                self.tx_fim = u64::MAX;
                dados[self.cfg.ucsra] |= TXC;
            }
        }
        while self.rx_proximo <= agora {
            let chegada = self.rx_proximo;
            let Some(b) = self.rx_fila.pop_front() else {
                self.rx_proximo = u64::MAX;
                break;
            };
            if dados[self.cfg.ucsrb] & RXEN != 0 {
                if self.rx_n < 2 {
                    self.rx_fifo[self.rx_n] = b;
                    self.rx_n += 1;
                    dados[self.cfg.ucsra] |= RXC;
                } else {
                    dados[self.cfg.ucsra] |= DOR;
                }
            }
            self.rx_proximo = if self.rx_fila.is_empty() {
                u64::MAX
            } else {
                chegada + self.ciclos_por_caractere(dados)
            };
        }
    }
}
