//! SPI como mestre: SCK e MOSI saem nos pinos com tempo exato; MISO é lido do pino (ou de um
//! dispositivo ligado por byte).
//!
//! Registradores e regras (SPIE, SPE, DORD, MSTR, CPOL, CPHA, divisor com SPI2X, WCOL, SPIF
//! limpa ao ler SPSR e depois acessar SPDR) seguem o modelo `AVRSPI` do avr8js (MIT, Uri Shaked;
//! ver THIRD_PARTY_LICENSES). Código nosso: a forma de onda bit a bit nos pinos, nos quatro
//! modos, e a amostragem do MISO no pino. Modo escravo não está modelado.

use crate::mcu::McuAvr;
use crate::regs::*;

const SPE: u8 = 0x40;
const DORD: u8 = 0x20;
const MSTR: u8 = 0x10;
const CPOL: u8 = 0x08;
const CPHA: u8 = 0x04;
const SPIF: u8 = 0x80;
const WCOL: u8 = 0x40;
const SPI2X: u8 = 0x01;

/// Uma transferência SPI feita pelo mestre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransferenciaSpi {
    /// Ciclo em que o byte entrou em SPDR.
    pub inicio: u64,
    /// Ciclo em que SPIF subiu.
    pub fim: u64,
    /// Byte que saiu no MOSI.
    pub enviado: u8,
    /// Byte que entrou pelo MISO.
    pub recebido: u8,
}

pub(crate) struct Spi {
    ativo: bool,
    inicio: u64,
    /// Ciclos por bit (divisor do clock).
    div: u64,
    /// Meio passo atual (0..=16).
    passo: u64,
    proximo: u64,
    enviado: u8,
    recebido: u8,
    /// Resposta já conhecida (dispositivo por byte).
    resposta: Option<u8>,
    /// SPSR foi lido com SPIF ligado: o próximo acesso a SPDR limpa SPIF e WCOL.
    spif_lido: bool,
    pub dispositivo: Option<Box<dyn FnMut(u8) -> u8 + Send>>,
    pub log: Vec<TransferenciaSpi>,
}

impl Spi {
    pub fn novo() -> Self {
        Spi {
            ativo: false,
            inicio: 0,
            div: 4,
            passo: 0,
            proximo: u64::MAX,
            enviado: 0,
            recebido: 0,
            resposta: None,
            spif_lido: false,
            dispositivo: None,
            log: Vec::new(),
        }
    }

    pub fn reiniciar(&mut self) {
        self.ativo = false;
        self.proximo = u64::MAX;
        self.spif_lido = false;
        self.resposta = None;
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.proximo
    }
}

/// Ciclos de CPU por bit: fosc/4, /16, /64, /128 (metade com SPI2X).
fn divisor(spcr: u8, spsr: u8) -> u64 {
    let base: u64 = match spcr & 3 {
        0 => 4,
        1 => 16,
        2 => 64,
        _ => 128,
    };
    if spsr & SPI2X != 0 {
        base / 2
    } else {
        base
    }
}

impl McuAvr {
    fn spi_mestre(&self) -> bool {
        self.dados[SPCR] & (SPE | MSTR) == SPE | MSTR
    }

    /// Escrita em SPCR: liga/desliga o controle de SCK e MOSI pelo SPI.
    pub(crate) fn escrever_spcr(&mut self, v: u8, ciclo: u64) {
        self.dados[SPCR] = v;
        let [_, sck, mosi, _] = self.modelo.spi;
        if self.spi_mestre() {
            self.periferico_valor(sck, Some(v & CPOL != 0), ciclo);
            // MOSI fica no nível em que estava, para não criar borda à toa.
            let atual = self.ler_pino(mosi);
            self.periferico_valor(mosi, Some(atual), ciclo);
        } else {
            self.spi.ativo = false;
            self.spi.proximo = u64::MAX;
            self.periferico_valor(sck, None, ciclo);
            self.periferico_valor(mosi, None, ciclo);
        }
        self.irq_suja = true;
        self.proximo_sujo = true;
    }

    pub(crate) fn ler_spsr(&mut self) -> u8 {
        let v = self.dados[SPSR];
        if v & SPIF != 0 {
            self.spi.spif_lido = true;
        }
        v
    }

    fn limpar_spif_se_lido(&mut self) {
        if self.spi.spif_lido {
            self.spi.spif_lido = false;
            self.dados[SPSR] &= !(SPIF | WCOL);
            self.irq_suja = true;
        }
    }

    pub(crate) fn ler_spdr(&mut self) -> u8 {
        self.limpar_spif_se_lido();
        self.dados[SPDR]
    }

    /// Escrita em SPDR: começa uma transferência (mestre) ou marca colisão (WCOL).
    pub(crate) fn escrever_spdr(&mut self, v: u8, ciclo: u64) {
        self.limpar_spif_se_lido();
        if self.dados[SPCR] & SPE == 0 {
            self.dados[SPDR] = v;
            return;
        }
        if self.spi.ativo {
            self.dados[SPSR] |= WCOL;
            return;
        }
        if !self.spi_mestre() {
            // Escravo: o byte fica esperando um mestre de fora (não modelado).
            self.dados[SPDR] = v;
            return;
        }
        let s = &mut self.spi;
        s.ativo = true;
        s.inicio = ciclo;
        s.div = divisor(self.dados[SPCR], self.dados[SPSR]);
        s.passo = 0;
        s.proximo = ciclo;
        s.enviado = v;
        s.recebido = 0;
        s.resposta = s.dispositivo.as_mut().map(|d| d(v));
        self.proximo_sujo = true;
    }

    /// Executa os meio-passos de SCK que já venceram.
    pub(crate) fn spi_passos(&mut self, agora: u64) {
        let [_, sck, mosi, miso] = self.modelo.spi;
        while self.spi.ativo && self.spi.proximo <= agora {
            let t = self.spi.proximo;
            let k = self.spi.passo;
            let spcr = self.dados[SPCR];
            let cpol = spcr & CPOL != 0;
            let cpha = spcr & CPHA != 0;
            let lsb = spcr & DORD != 0;
            let i = (k / 2) as u8;
            let bit_de = |b: u8| {
                if lsb {
                    (b >> i) & 1 != 0
                } else {
                    (b >> (7 - i)) & 1 != 0
                }
            };
            if k == 16 {
                // Fim: SCK volta ao repouso, SPIF sobe e SPDR traz o byte recebido.
                self.periferico_valor(sck, Some(cpol), t);
                let s = &mut self.spi;
                s.ativo = false;
                s.proximo = u64::MAX;
                let recebido = s.resposta.unwrap_or(s.recebido);
                s.log.push(TransferenciaSpi {
                    inicio: s.inicio,
                    fim: t,
                    enviado: s.enviado,
                    recebido,
                });
                self.dados[SPDR] = recebido;
                self.dados[SPSR] |= SPIF;
                self.irq_suja = true;
                break;
            }
            // CPHA = 0: dado sai no início do bit, amostra na borda do meio.
            // CPHA = 1: dado sai na primeira borda (início), amostra na segunda (meio).
            let inicio_bit = k.is_multiple_of(2);
            if inicio_bit {
                let sck_nivel = if cpha { !cpol } else { cpol };
                self.periferico_valor(sck, Some(sck_nivel), t);
                let b = bit_de(self.spi.enviado);
                self.periferico_valor(mosi, Some(b), t);
            } else {
                let sck_nivel = if cpha { cpol } else { !cpol };
                self.periferico_valor(sck, Some(sck_nivel), t);
                let entrada = self.ler_pino(miso);
                let pos = if lsb { i } else { 7 - i };
                if entrada {
                    self.spi.recebido |= 1 << pos;
                }
            }
            self.spi.passo += 1;
            self.spi.proximo = self.spi.inicio + self.spi.passo * self.spi.div / 2;
        }
    }
}
