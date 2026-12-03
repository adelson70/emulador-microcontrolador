//! Adaptador do ATmega328P (crate `mcu-avr`) para o trait `Microcontrolador`.
//!
//! O número do pino (`PinoId`) é o do Arduino Uno: D0–D13 = 0–13 e A0–A5 = 14–19.

use crate::mcu::{rodando, so_saidas, EventoModo, McuLigado, ModoMcu};
use mcu_avr::{pino_arduino, Atmega328p, EstadoPino, Porta};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, PlacaInfo, Relogio,
};

const FREQUENCIA: u32 = 16_000_000;

/// Arduino Uno: ATmega328P a 16 MHz.
pub struct Avr {
    mcu: Atmega328p,
    relogio: Relogio,
    /// O ATmega zera o contador de ciclos ao reiniciar; o relógio emulado não volta atrás.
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

/// Número do pino do Arduino para (porta, bit); `None` para os bits sem pino na placa.
pub fn numero_do_pino(porta: Porta, bit: u8) -> Option<u16> {
    match (porta, bit) {
        (Porta::D, 0..=7) => Some(u16::from(bit)),
        (Porta::B, 0..=5) => Some(8 + u16::from(bit)),
        (Porta::C, 0..=5) => Some(14 + u16::from(bit)),
        _ => None,
    }
}

impl Avr {
    pub fn novo() -> Self {
        Avr {
            mcu: Atmega328p::com_frequencia(FREQUENCIA),
            relogio: Relogio::novo(u64::from(FREQUENCIA)),
            base: Instante::ZERO,
            pendentes: Vec::new(),
            ultimo: [(0, 0); 11],
        }
    }

    /// O chip por baixo, para quem precisa de algo que o trait não tem.
    pub fn chip(&self) -> &Atmega328p {
        &self.mcu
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
                let Some(n) = numero_do_pino(e.porta, bit) else {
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

    fn porta_e_bit(pino: PinoId) -> Option<(Porta, u8)> {
        u8::try_from(pino.0).ok().and_then(pino_arduino)
    }
}

impl Microcontrolador for Avr {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "avr",
            chip: "atmega328p",
            placa: PlacaInfo {
                id: "arduino-uno",
                nome: "Arduino Uno (ATmega328P, 32 KB de flash, 2 KB de RAM)",
                flash_bytes: 32 * 1024,
                psram_bytes: 0,
            },
            frequencia_hz: u64::from(FREQUENCIA),
            nucleos: 1,
            uarts: 1,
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
        match porta {
            0 => Ok(self.mcu.serial_texto()),
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        match porta {
            0 => {
                self.mcu.serial_receber(dados);
                Ok(())
            }
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        let (porta, bit) = Self::porta_e_bit(pino)?;
        Some(Nivel::from(self.mcu.nivel_pino(porta, bit)))
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        let (porta, bit) = Self::porta_e_bit(pino).ok_or(Erro::PinoInexistente(pino))?;
        self.mcu
            .definir_pino(porta, bit, Some(nivel == Nivel::Alto));
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        let (porta, bit) = Self::porta_e_bit(pino).ok_or(Erro::PinoInexistente(pino))?;
        self.mcu.definir_pino(porta, bit, None);
        Ok(())
    }

    fn observar_pinos(&mut self, _ligado: bool) {
        // Os eventos de GPIO do ATmega são sempre gerados.
    }

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        self.coletar();
        so_saidas(std::mem::take(&mut self.pendentes))
    }

    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro> {
        match pino.0 {
            14..=19 => {
                self.mcu
                    .adc_definir_canal(usize::from(pino.0 - 14), milivolts as f32 / 1000.0);
                Ok(())
            }
            _ => Err(Erro::PinoInexistente(pino)),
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
        match Self::porta_e_bit(pino).map(|(p, b)| self.mcu.estado_pino(p, b)) {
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
