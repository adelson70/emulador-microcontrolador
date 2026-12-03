//! Adaptador da família AVR (crate `mcu-avr`) para o trait `Microcontrolador`.
//!
//! Duas placas: Arduino Uno (ATmega328P; D0–D13 = 0–13, A0–A5 = 14–19) e Arduino Mega 2560
//! (ATmega2560; D0–D53 = 0–53, A0–A15 = 54–69). O número do pino (`PinoId`) é o do Arduino.

use crate::mcu::{rodando, so_saidas, EventoModo, McuLigado, ModoMcu};
use mcu_avr::{
    numero_arduino_mega, pino_arduino, pino_arduino_mega, EstadoPino, McuAvr, Porta, ATMEGA2560,
    ATMEGA328P,
};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, PlacaInfo, Relogio,
};

const FREQUENCIA: u32 = 16_000_000;

/// Placa AVR emulada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacaAvr {
    /// Arduino Uno (ATmega328P).
    Uno,
    /// Arduino Mega 2560 (ATmega2560).
    Mega,
}

/// Arduino Uno ou Mega 2560 a 16 MHz.
pub struct Avr {
    placa: PlacaAvr,
    mcu: McuAvr,
    relogio: Relogio,
    /// O AVR zera o contador de ciclos ao reiniciar; o relógio emulado não volta atrás.
    base: Instante,
    pendentes: Vec<EventoModo>,
    /// Último (valor, ddr) de cada porta (índice = letra, A = 0), para achar quais bits mudaram.
    ultimo: [(u8, u8); 11],
}

impl Default for Avr {
    fn default() -> Self {
        Self::novo()
    }
}

/// Número do pino do Arduino Uno para (porta, bit); `None` para os bits sem pino na placa.
pub fn numero_do_pino(porta: Porta, bit: u8) -> Option<u16> {
    match (porta, bit) {
        (Porta::D, 0..=7) => Some(u16::from(bit)),
        (Porta::B, 0..=5) => Some(8 + u16::from(bit)),
        (Porta::C, 0..=5) => Some(14 + u16::from(bit)),
        _ => None,
    }
}

impl Avr {
    /// Arduino Uno (ATmega328P a 16 MHz).
    pub fn novo() -> Self {
        Self::com_placa(PlacaAvr::Uno)
    }

    /// Arduino Mega 2560 (ATmega2560 a 16 MHz).
    pub fn mega() -> Self {
        Self::com_placa(PlacaAvr::Mega)
    }

    pub fn com_placa(placa: PlacaAvr) -> Self {
        let modelo = match placa {
            PlacaAvr::Uno => &ATMEGA328P,
            PlacaAvr::Mega => &ATMEGA2560,
        };
        Avr {
            placa,
            mcu: McuAvr::com_modelo(modelo, FREQUENCIA),
            relogio: Relogio::novo(u64::from(FREQUENCIA)),
            base: Instante::ZERO,
            pendentes: Vec::new(),
            ultimo: [(0, 0); 11],
        }
    }

    pub fn placa(&self) -> PlacaAvr {
        self.placa
    }

    /// O chip por baixo, para quem precisa de algo que o trait não tem.
    pub fn chip(&self) -> &McuAvr {
        &self.mcu
    }

    /// O chip por baixo, mutável (ligar escravo I2C, dispositivo SPI, comparador…).
    pub fn chip_mut(&mut self) -> &mut McuAvr {
        &mut self.mcu
    }

    /// Número do pino da placa para (porta, bit).
    fn numero(&self, porta: Porta, bit: u8) -> Option<u16> {
        match self.placa {
            PlacaAvr::Uno => numero_do_pino(porta, bit),
            PlacaAvr::Mega => numero_arduino_mega(porta, bit).map(u16::from),
        }
    }

    fn porta_e_bit(&self, pino: PinoId) -> Option<(Porta, u8)> {
        let n = u8::try_from(pino.0).ok()?;
        match self.placa {
            PlacaAvr::Uno => pino_arduino(n),
            PlacaAvr::Mega => pino_arduino_mega(n),
        }
    }

    /// Primeiro pino analógico (A0) e quantos há.
    fn analogicos(&self) -> (u16, u16) {
        match self.placa {
            PlacaAvr::Uno => (14, 6),
            PlacaAvr::Mega => (54, 16),
        }
    }

    fn coletar(&mut self) {
        for e in self.mcu.eventos_gpio() {
            let (valor_ant, ddr_ant) = self.ultimo[e.porta.indice()];
            let t = self.base + self.relogio.instante(e.ciclo).desde_inicio();
            for bit in 0..8u8 {
                let m = 1u8 << bit;
                if (e.valor ^ valor_ant) & m == 0 && (e.ddr ^ ddr_ant) & m == 0 {
                    continue;
                }
                let Some(n) = self.numero(e.porta, bit) else {
                    continue;
                };
                let modo = if e.ddr & m != 0 {
                    ModoMcu::Saida(e.valor & m != 0)
                } else if e.valor & m != 0 {
                    ModoMcu::EntradaPullUp
                } else {
                    ModoMcu::Entrada
                };
                self.pendentes.push(EventoModo {
                    t,
                    pino: PinoId(n),
                    modo,
                });
            }
            self.ultimo[e.porta.indice()] = (e.valor, e.ddr);
        }
    }
}

impl Microcontrolador for Avr {
    fn info(&self) -> InfoMcu {
        let (chip, id, nome, flash) = match self.placa {
            PlacaAvr::Uno => (
                "atmega328p",
                "arduino-uno",
                "Arduino Uno (ATmega328P, 32 KB de flash, 2 KB de RAM)",
                32 * 1024,
            ),
            PlacaAvr::Mega => (
                "atmega2560",
                "arduino-mega",
                "Arduino Mega 2560 (ATmega2560, 256 KB de flash, 8 KB de RAM)",
                256 * 1024,
            ),
        };
        InfoMcu {
            familia: "avr",
            chip,
            placa: PlacaInfo {
                id,
                nome,
                flash_bytes: flash,
                psram_bytes: 0,
            },
            frequencia_hz: u64::from(FREQUENCIA),
            nucleos: 1,
            uarts: self.mcu.quantas_usarts() as u8,
        }
    }

    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        let Firmware::Arquivo(dados) = firmware else {
            return Err(Erro::Firmware(
                "o AVR carrega um arquivo só (.hex ou .bin)".into(),
            ));
        };
        if nucleo::firmware::eh_elf(dados) {
            return Err(Erro::Firmware(
                "ELF de AVR ainda não é lido: use o .hex que o arduino-cli gera".into(),
            ));
        }
        let texto = dados
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace())
            .is_some_and(|b| b == b':');
        if texto {
            let hex = std::str::from_utf8(dados)
                .map_err(|_| Erro::Firmware("o .hex não é texto".into()))?;
            self.mcu
                .carregar_hex(hex)
                .map_err(|e| Erro::Firmware(e.to_string()))?;
        } else {
            self.mcu
                .carregar_binario(dados)
                .map_err(|e| Erro::Firmware(e.to_string()))?;
        }
        self.pendentes.clear();
        self.ultimo = [(0, 0); 11];
        Ok(FormatoFirmware::App)
    }

    fn reset(&mut self) {
        self.base = self.agora();
        self.mcu.reiniciar();
        self.pendentes.clear();
        self.ultimo = [(0, 0); 11];
    }

    fn agora(&self) -> Instante {
        self.base + self.relogio.instante(self.mcu.ciclos()).desde_inicio()
    }

    fn executar_ate(&mut self, ate: Instante) -> Estado {
        if ate > self.base {
            let alvo = self.relogio.ciclos(Instante(ate.ns() - self.base.ns()));
            self.mcu.executar_ate(alvo);
        }
        self.coletar();
        rodando()
    }

    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        if usize::from(porta) < self.mcu.quantas_usarts() {
            Ok(self.mcu.serial_texto_de(usize::from(porta)))
        } else {
            Err(Erro::PortaInexistente(porta))
        }
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        if usize::from(porta) < self.mcu.quantas_usarts() {
            self.mcu.serial_receber_em(usize::from(porta), dados);
            Ok(())
        } else {
            Err(Erro::PortaInexistente(porta))
        }
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        let (porta, bit) = self.porta_e_bit(pino)?;
        Some(Nivel::from(self.mcu.nivel_pino(porta, bit)))
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        let (porta, bit) = self.porta_e_bit(pino).ok_or(Erro::PinoInexistente(pino))?;
        self.mcu
            .definir_pino(porta, bit, Some(nivel == Nivel::Alto));
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        let (porta, bit) = self.porta_e_bit(pino).ok_or(Erro::PinoInexistente(pino))?;
        self.mcu.definir_pino(porta, bit, None);
        Ok(())
    }

    fn observar_pinos(&mut self, _ligado: bool) {
        // Os eventos de GPIO do AVR são sempre gerados.
    }

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        self.coletar();
        so_saidas(std::mem::take(&mut self.pendentes))
    }

    /// Tensão num pino analógico (A0…) ou numa entrada do comparador (AIN0/AIN1: D6/D7 no Uno,
    /// D5 = AIN1 no Mega).
    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro> {
        let volts = milivolts as f32 / 1000.0;
        let (a0, n) = self.analogicos();
        let mut usado = false;
        if (a0..a0 + n).contains(&pino.0) {
            self.mcu.adc_definir_canal(usize::from(pino.0 - a0), volts);
            usado = true;
        }
        if let Some(pb) = self.porta_e_bit(pino) {
            for (i, ain) in self.mcu.pinos_comparador().into_iter().enumerate() {
                if ain == pb {
                    self.mcu.comparador_definir(i, volts);
                    usado = true;
                }
            }
        }
        if usado {
            Ok(())
        } else {
            Err(Erro::PinoInexistente(pino))
        }
    }

    fn analogico_ler(&self, _pino: PinoId) -> Option<u16> {
        None
    }
}

impl McuLigado for Avr {
    fn eventos_modo(&mut self) -> Vec<EventoModo> {
        self.coletar();
        std::mem::take(&mut self.pendentes)
    }

    fn modo_atual(&self, pino: PinoId) -> ModoMcu {
        match self
            .porta_e_bit(pino)
            .map(|(p, b)| self.mcu.estado_pino(p, b))
        {
            Some(EstadoPino::Alto) => ModoMcu::Saida(true),
            Some(EstadoPino::Baixo) => ModoMcu::Saida(false),
            Some(EstadoPino::EntradaPullUp) => ModoMcu::EntradaPullUp,
            _ => ModoMcu::Entrada,
        }
    }

    fn vdd(&self) -> f64 {
        5.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mega_mapeia_d13_e_a15() {
        let a = Avr::mega();
        assert_eq!(a.porta_e_bit(PinoId(13)), Some((Porta::B, 7)));
        assert_eq!(a.porta_e_bit(PinoId(69)), Some((Porta::K, 7)));
        assert_eq!(a.numero(Porta::B, 7), Some(13));
        assert_eq!(a.info().placa.id, "arduino-mega");
        assert_eq!(a.info().uarts, 4);
    }

    #[test]
    fn uno_continua_igual() {
        let a = Avr::novo();
        assert_eq!(a.porta_e_bit(PinoId(13)), Some((Porta::B, 5)));
        assert_eq!(a.numero(Porta::C, 0), Some(14));
        assert_eq!(a.info().uarts, 1);
    }

    #[test]
    fn analogico_no_mega_vai_ate_a15() {
        let mut a = Avr::mega();
        assert!(a.analogico_definir(PinoId(69), 1000).is_ok());
        assert!(a.analogico_definir(PinoId(13), 1000).is_err());
        let mut u = Avr::novo();
        assert!(u.analogico_definir(PinoId(6), 1000).is_ok(), "D6 = AIN0");
    }
}
