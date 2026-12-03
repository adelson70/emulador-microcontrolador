//! Comparador analógico (ACSR): AIN0 contra AIN1 (ou contra um canal do ADC com ACME), referência
//! de 1,1 V (ACBG), flag ACI por borda escolhida em ACIS e captura de entrada do Timer1 (ACIC).
//!
//! Código nosso, escrito a partir do datasheet (o avr8js não tem comparador). As tensões vêm de
//! fora (`comparador_definir`), como as do ADC.

use crate::mcu::McuAvr;
use crate::regs::*;

const ACD: u8 = 0x80;
const ACBG: u8 = 0x40;
const ACO: u8 = 0x20;
const ACI: u8 = 0x10;
const ACIC: u8 = 0x04;
const ACIS: u8 = 0x03;
/// ACME em ADCSRB: a entrada negativa vem do multiplexador do ADC.
const ACME: u8 = 0x40;
const ADEN: u8 = 0x80;

pub(crate) struct Comparador {
    /// Tensão (V) em AIN0 e AIN1.
    pub ain: [f32; 2],
}

impl Comparador {
    pub fn novo() -> Self {
        Comparador { ain: [0.0; 2] }
    }

    /// Reset: as tensões de fora ficam.
    pub fn reiniciar(&mut self) {}
}

impl McuAvr {
    /// Tensão (V) na entrada AIN0 (`0`, positiva) ou AIN1 (`1`, negativa) do comparador.
    pub fn comparador_definir(&mut self, entrada: usize, tensao: f32) {
        if let Some(v) = self.comparador.ain.get_mut(entrada) {
            *v = tensao;
            let ciclo = self.ciclos;
            self.comparador_atualizar(ciclo);
        }
    }

    /// Saída do comparador agora (bit ACO).
    pub fn comparador_saida(&self) -> bool {
        self.dados[ACSR] & ACO != 0
    }

    fn entrada_negativa(&self) -> f32 {
        let d = &self.dados;
        if d[ADCSRB] & ACME != 0 && d[ADCSRA] & ADEN == 0 {
            // MUX2:0 (e MUX5 no ATmega2560) escolhem o canal do ADC.
            let mut canal = (d[ADMUX] & 7) as usize;
            if self.adc.mega && d[ADCSRB] & 0x08 != 0 {
                canal += 8;
            }
            self.adc.canais[canal]
        } else {
            self.comparador.ain[1]
        }
    }

    /// Recalcula ACO; numa borda que ACIS pede, sobe ACI e, com ACIC, captura no Timer1.
    pub(crate) fn comparador_atualizar(&mut self, ciclo: u64) {
        let acsr = self.dados[ACSR];
        let saida = if acsr & ACD != 0 {
            false
        } else {
            let pos = if acsr & ACBG != 0 {
                1.1
            } else {
                self.comparador.ain[0]
            };
            pos > self.entrada_negativa()
        };
        let antes = acsr & ACO != 0;
        if saida == antes {
            return;
        }
        let mut novo = acsr & !ACO;
        if saida {
            novo |= ACO;
        }
        if acsr & ACD == 0 {
            let borda = match acsr & ACIS {
                0 => true,
                2 => !saida,
                3 => saida,
                _ => false,
            };
            if borda {
                novo |= ACI;
            }
        }
        self.dados[ACSR] = novo;
        self.irq_suja = true;
        if acsr & ACIC != 0 && acsr & ACD == 0 && self.modelo.timers.len() > 1 {
            // A saída do comparador entra no lugar do pino ICP1, com a mesma regra de borda.
            let icp1_sobe = self.dados[self.modelo.timers[1].tccrb] & 0x40 != 0;
            if icp1_sobe == saida {
                self.capturar(1, ciclo);
            }
        }
        self.verificar_gatilho_adc(ciclo);
    }

    /// Escrita em ACSR: ACO é só leitura, ACI se limpa escrevendo 1.
    pub(crate) fn escrever_acsr(&mut self, v: u8, ciclo: u64) {
        let antigo = self.dados[ACSR];
        let mut novo = (v & !(ACO | ACI)) | (antigo & ACO) | (antigo & ACI);
        if v & ACI != 0 {
            novo &= !ACI;
        }
        self.dados[ACSR] = novo;
        self.irq_suja = true;
        self.comparador_atualizar(ciclo);
        self.verificar_gatilho_adc(ciclo);
    }
}
