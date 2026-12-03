//! TWI (I2C) como mestre: START, endereço, bytes, ACK/NACK, STOP e START repetido, com SCL e SDA
//! saindo nos pinos em dreno aberto e com tempo exato.
//!
//! Registradores, códigos de status (0x08, 0x10, 0x18 … 0x58, 0xF8) e a regra de TWINT seguem o
//! modelo `AVRTWI` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES). Código nosso: a forma de
//! onda nos pinos (para as peças I2C que leem SCL/SDA), o ACK e os bits lidos amostrados no pino
//! SDA e os escravos por byte (`EscravoI2c`). Modo escravo do TWI não está modelado.
//!
//! Tempo: um bit dura `16 + 2 · TWBR · 4^TWPS` ciclos (o SCL do datasheet). Dentro do bit, SDA
//! muda a 1/4, SCL sobe na metade e desce no fim; o ACK e os bits lidos são amostrados no fim
//! do pulso alto de SCL, logo antes da descida.

use crate::mcu::McuAvr;
use crate::regs::*;
use std::collections::VecDeque;

const TWINT: u8 = 0x80;
const TWEA: u8 = 0x40;
const TWSTA: u8 = 0x20;
const TWSTO: u8 = 0x10;
const TWWC: u8 = 0x08;
const TWEN: u8 = 0x04;
const TWIE: u8 = 0x01;

/// Escravo I2C por byte, ligado direto ao TWI (sem passar pelos pinos).
pub trait EscravoI2c {
    /// Endereço de 7 bits.
    fn endereco(&self) -> u8;
    /// Endereço reconhecido; `leitura` = o mestre vai ler.
    fn iniciar(&mut self, _leitura: bool) {}
    /// Byte escrito pelo mestre. Devolve `true` para dar ACK.
    fn escrever(&mut self, byte: u8) -> bool;
    /// Próximo byte que o mestre lê.
    fn ler(&mut self) -> u8;
    /// STOP ou START repetido depois de ter sido endereçado.
    fn parar(&mut self) {}
}

/// O que o TWI fez como mestre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoEventoI2c {
    Inicio,
    Reinicio,
    Endereco {
        endereco: u8,
        leitura: bool,
        ack: bool,
    },
    Escrita {
        byte: u8,
        ack: bool,
    },
    Leitura {
        byte: u8,
        ack: bool,
    },
    Parada,
}

/// Um passo do barramento, datado no ciclo em que terminou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoI2c {
    pub ciclo: u64,
    pub tipo: TipoEventoI2c,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passo {
    /// `true` = solta a linha (nível alto pelo pull-up), `false` = puxa para 0.
    Scl(bool),
    Sda(bool),
    AmostrarAck,
    AmostrarBit(u8),
    FimInicio(bool),
    FimByte,
    FimParada(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operacao {
    Nenhuma,
    Endereco(u8),
    Escrita(u8),
    Leitura(bool),
}

pub(crate) struct Twi {
    passos: VecDeque<(u64, Passo)>,
    op: Operacao,
    /// Depois de um START nosso e antes do STOP.
    barramento_nosso: bool,
    ack: bool,
    lido: u8,
    /// Byte que o escravo interno endereçado vai mandar.
    byte_interno: Option<u8>,
    /// Escravo interno endereçado agora.
    alvo: Option<usize>,
    pub escravos: Vec<Box<dyn EscravoI2c + Send>>,
    pub log: Vec<EventoI2c>,
}

impl Twi {
    pub fn novo() -> Self {
        Twi {
            passos: VecDeque::new(),
            op: Operacao::Nenhuma,
            barramento_nosso: false,
            ack: false,
            lido: 0,
            byte_interno: None,
            alvo: None,
            escravos: Vec::new(),
            log: Vec::new(),
        }
    }

    /// Reset: registradores com o valor inicial do datasheet; escravos ligados ficam.
    pub fn reiniciar(&mut self, dados: &mut [u8; TAM_DADOS]) {
        self.passos.clear();
        self.op = Operacao::Nenhuma;
        self.barramento_nosso = false;
        self.byte_interno = None;
        if let Some(i) = self.alvo.take() {
            self.escravos[i].parar();
        }
        dados[TWSR] = 0xF8;
        dados[TWDR] = 0xFF;
        dados[TWAR] = 0xFE;
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.passos.front().map_or(u64::MAX, |p| p.0)
    }
}

/// Ciclos de CPU por bit de SCL.
fn periodo(dados: &[u8; TAM_DADOS]) -> u64 {
    let ps = 1u64 << (2 * (dados[TWSR] & 3) as u64);
    (16 + 2 * dados[TWBR] as u64 * ps).max(4)
}

impl McuAvr {
    fn twi_linha(&mut self, scl: bool, solta: bool, ciclo: u64) {
        let pino = self.modelo.twi[if scl { 0 } else { 1 }];
        self.periferico_dreno(pino, Some(!solta), ciclo);
    }

    fn twi_status(&mut self, status: u8) {
        self.dados[TWSR] = (self.dados[TWSR] & 3) | status;
        self.dados[TWCR] |= TWINT;
        self.irq_suja = true;
    }

    fn twi_log(&mut self, ciclo: u64, tipo: TipoEventoI2c) {
        self.twi.log.push(EventoI2c { ciclo, tipo });
    }

    fn twi_parar_alvo(&mut self) {
        if let Some(i) = self.twi.alvo.take() {
            self.twi.escravos[i].parar();
        }
        self.twi.byte_interno = None;
    }

    fn agendar(&mut self, passos: &[(u64, Passo)]) {
        self.twi.passos.extend(passos.iter().copied());
        self.proximo_sujo = true;
    }

    fn agendar_inicio(&mut self, c: u64) {
        let t = periodo(&self.dados);
        let h = t / 2;
        if self.twi.barramento_nosso {
            // START repetido: solta SDA e SCL, depois SDA desce com SCL alto.
            self.agendar(&[
                (c, Passo::Sda(true)),
                (c + h, Passo::Scl(true)),
                (c + t, Passo::Sda(false)),
                (c + t + h, Passo::Scl(false)),
                (c + t + h, Passo::FimInicio(true)),
            ]);
        } else {
            self.agendar(&[
                (c, Passo::Sda(false)),
                (c + h, Passo::Scl(false)),
                (c + h, Passo::FimInicio(false)),
            ]);
        }
    }

    fn agendar_byte(&mut self, c: u64, byte: u8, endereco: bool) {
        let t = periodo(&self.dados);
        let (h, q) = (t / 2, t / 4);
        let mut v = Vec::with_capacity(30);
        for i in 0..8u64 {
            let bit = (byte >> (7 - i)) & 1 != 0;
            v.push((c + i * t + q, Passo::Sda(bit)));
            v.push((c + i * t + h, Passo::Scl(true)));
            v.push((c + (i + 1) * t, Passo::Scl(false)));
        }
        v.push((c + 8 * t + q, Passo::Sda(true)));
        v.push((c + 8 * t + h, Passo::Scl(true)));
        v.push((c + 9 * t, Passo::AmostrarAck));
        v.push((c + 9 * t, Passo::Scl(false)));
        v.push((c + 9 * t, Passo::FimByte));
        self.twi.op = if endereco {
            Operacao::Endereco(byte)
        } else {
            Operacao::Escrita(byte)
        };
        self.agendar(&v);
    }

    fn agendar_leitura(&mut self, c: u64, ack: bool) {
        let t = periodo(&self.dados);
        let (h, q) = (t / 2, t / 4);
        let mut v = Vec::with_capacity(30);
        v.push((c + q, Passo::Sda(true)));
        for i in 0..8u64 {
            v.push((c + i * t + h, Passo::Scl(true)));
            v.push((c + (i + 1) * t, Passo::AmostrarBit(i as u8)));
            v.push((c + (i + 1) * t, Passo::Scl(false)));
        }
        v.push((c + 8 * t + q, Passo::Sda(!ack)));
        v.push((c + 8 * t + h, Passo::Scl(true)));
        v.push((c + 9 * t, Passo::Scl(false)));
        v.push((c + 9 * t, Passo::FimByte));
        self.twi.op = Operacao::Leitura(ack);
        self.twi.lido = 0;
        self.twi.byte_interno = self.twi.alvo.map(|i| self.twi.escravos[i].ler());
        self.agendar(&v);
    }

    fn agendar_parada(&mut self, c: u64, depois_inicio: bool) {
        let t = periodo(&self.dados);
        let (h, q) = (t / 2, t / 4);
        self.agendar(&[
            (c + q, Passo::Sda(false)),
            (c + h, Passo::Scl(true)),
            (c + t, Passo::Sda(true)),
            (c + t, Passo::FimParada(depois_inicio)),
        ]);
    }

    /// Escrita em TWCR.
    pub(crate) fn escrever_twcr(&mut self, v: u8, ciclo: u64) {
        let antigo = self.dados[TWCR];
        let limpa_twint = v & TWINT != 0;
        let mut novo = (v & (TWEA | TWSTA | TWSTO | TWEN | TWIE)) | (antigo & TWWC);
        if !limpa_twint {
            novo |= antigo & TWINT;
        }
        self.dados[TWCR] = novo;
        self.irq_suja = true;
        let [scl, sda] = self.modelo.twi;
        if v & TWEN == 0 {
            if antigo & TWEN != 0 {
                // Desligar o TWI aborta tudo e devolve os pinos à GPIO.
                self.twi.passos.clear();
                self.twi.op = Operacao::Nenhuma;
                self.twi.barramento_nosso = false;
                self.twi_parar_alvo();
                self.dados[TWSR] = (self.dados[TWSR] & 3) | 0xF8;
                self.dados[TWCR] &= !TWSTO;
                self.periferico_dreno(scl, None, ciclo);
                self.periferico_dreno(sda, None, ciclo);
            }
            return;
        }
        if antigo & TWEN == 0 {
            self.periferico_dreno(scl, Some(false), ciclo);
            self.periferico_dreno(sda, Some(false), ciclo);
        }
        if !limpa_twint || !self.twi.passos.is_empty() {
            return;
        }
        let status = self.dados[TWSR] & 0xF8;
        if v & TWSTO != 0 {
            if self.twi.barramento_nosso {
                self.agendar_parada(ciclo, v & TWSTA != 0);
            } else {
                self.dados[TWCR] &= !TWSTO;
                if v & TWSTA != 0 {
                    self.agendar_inicio(ciclo);
                }
            }
        } else if v & TWSTA != 0 {
            self.agendar_inicio(ciclo);
        } else {
            let twdr = self.dados[TWDR];
            match status {
                0x08 | 0x10 => self.agendar_byte(ciclo, twdr, true),
                0x18 | 0x20 | 0x28 | 0x30 => self.agendar_byte(ciclo, twdr, false),
                0x40 | 0x50 => self.agendar_leitura(ciclo, v & TWEA != 0),
                _ => {}
            }
        }
    }

    /// Escrita em TWDR: só vale com TWINT ligado; senão marca colisão (TWWC).
    pub(crate) fn escrever_twdr(&mut self, v: u8) {
        if self.dados[TWCR] & TWINT != 0 {
            self.dados[TWDR] = v;
            self.dados[TWCR] &= !TWWC;
        } else {
            self.dados[TWCR] |= TWWC;
        }
    }

    /// Executa os passos do barramento que já venceram.
    pub(crate) fn twi_passos(&mut self, agora: u64) {
        while let Some(&(t, passo)) = self.twi.passos.front() {
            if t > agora {
                break;
            }
            self.twi.passos.pop_front();
            match passo {
                Passo::Scl(solta) => self.twi_linha(true, solta, t),
                Passo::Sda(solta) => self.twi_linha(false, solta, t),
                Passo::AmostrarAck => {
                    let sda = self.modelo.twi[1];
                    let mut ack = !self.ler_pino(sda);
                    match self.twi.op {
                        Operacao::Endereco(b) => {
                            let end = b >> 1;
                            let leitura = b & 1 != 0;
                            self.twi_parar_alvo();
                            if let Some(i) =
                                self.twi.escravos.iter().position(|e| e.endereco() == end)
                            {
                                self.twi.escravos[i].iniciar(leitura);
                                self.twi.alvo = Some(i);
                                ack = true;
                            }
                        }
                        Operacao::Escrita(b) => {
                            if let Some(i) = self.twi.alvo {
                                ack |= self.twi.escravos[i].escrever(b);
                            }
                        }
                        _ => {}
                    }
                    self.twi.ack = ack;
                }
                Passo::AmostrarBit(i) => {
                    let sda = self.modelo.twi[1];
                    let mut bit = self.ler_pino(sda);
                    if let Some(b) = self.twi.byte_interno {
                        bit &= (b >> (7 - i)) & 1 != 0;
                    }
                    self.twi.lido = (self.twi.lido << 1) | bit as u8;
                }
                Passo::FimInicio(repetido) => {
                    if repetido {
                        self.twi_parar_alvo();
                    }
                    self.twi.barramento_nosso = true;
                    self.twi.op = Operacao::Nenhuma;
                    let tipo = if repetido {
                        TipoEventoI2c::Reinicio
                    } else {
                        TipoEventoI2c::Inicio
                    };
                    self.twi_log(t, tipo);
                    self.twi_status(if repetido { 0x10 } else { 0x08 });
                }
                Passo::FimByte => {
                    let ack = self.twi.ack;
                    let (status, tipo) = match self.twi.op {
                        Operacao::Endereco(b) => {
                            let leitura = b & 1 != 0;
                            let s = match (leitura, ack) {
                                (false, true) => 0x18,
                                (false, false) => 0x20,
                                (true, true) => 0x40,
                                (true, false) => 0x48,
                            };
                            if !ack {
                                self.twi_parar_alvo();
                            }
                            let tipo = TipoEventoI2c::Endereco {
                                endereco: b >> 1,
                                leitura,
                                ack,
                            };
                            (s, tipo)
                        }
                        Operacao::Escrita(b) => (
                            if ack { 0x28 } else { 0x30 },
                            TipoEventoI2c::Escrita { byte: b, ack },
                        ),
                        Operacao::Leitura(ack_mestre) => {
                            let byte = self.twi.lido;
                            self.dados[TWDR] = byte;
                            self.twi.byte_interno = None;
                            (
                                if ack_mestre { 0x50 } else { 0x58 },
                                TipoEventoI2c::Leitura {
                                    byte,
                                    ack: ack_mestre,
                                },
                            )
                        }
                        Operacao::Nenhuma => continue,
                    };
                    self.twi_log(t, tipo);
                    self.twi_status(status);
                }
                Passo::FimParada(depois_inicio) => {
                    self.twi_parar_alvo();
                    self.twi.barramento_nosso = false;
                    self.twi.op = Operacao::Nenhuma;
                    self.dados[TWCR] &= !TWSTO;
                    self.dados[TWSR] = (self.dados[TWSR] & 3) | 0xF8;
                    self.twi_log(t, TipoEventoI2c::Parada);
                    if depois_inicio {
                        let h = periodo(&self.dados) / 2;
                        self.agendar_inicio(t + h);
                    }
                }
            }
        }
    }
}
