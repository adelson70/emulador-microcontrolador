//! Conversor analógico-digital (10 bits) com conversão única e modo de rodar livre.
//!
//! Baseado no modelo `AVRADC` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES): mesmo tempo
//! de conversão (25 ciclos do ADC na primeira depois de ligar, 13 nas outras) e mesma conta de
//! tensão para valor. As tensões dos canais vêm de fora (`definir_canal`).

use crate::regs::*;

const ADPS: u8 = 0x07;
const ADIF: u8 = 0x10;
const ADATE: u8 = 0x20;
const ADSC: u8 = 0x40;
const ADEN: u8 = 0x80;
const ADLAR: u8 = 0x20;

pub(crate) struct Adc {
    /// Tensão (V) de ADC0..ADC7.
    pub canais: [f32; 8],
    pub avcc: f32,
    pub aref: f32,
    fim: u64,
    resultado: u16,
    primeira: bool,
}

impl Adc {
    pub fn novo() -> Self {
        Adc {
            canais: [0.0; 8],
            avcc: 5.0,
            aref: 5.0,
            fim: u64::MAX,
            resultado: 0,
            primeira: true,
        }
    }

    pub fn reiniciar(&mut self) {
        let canais = self.canais;
        let (avcc, aref) = (self.avcc, self.aref);
        *self = Adc::novo();
        self.canais = canais;
        self.avcc = avcc;
        self.aref = aref;
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.fim
    }

    fn prescaler(dados: &[u8; TAM_DADOS]) -> u64 {
        match dados[ADCSRA] & ADPS {
            0 | 1 => 2,
            2 => 4,
            3 => 8,
            4 => 16,
            5 => 32,
            6 => 64,
            _ => 128,
        }
    }

    fn tensao_referencia(&self, dados: &[u8; TAM_DADOS]) -> f32 {
        match dados[ADMUX] >> 6 {
            0 => self.aref,
            3 => 1.1,
            _ => self.avcc,
        }
    }

    fn amostrar(&self, dados: &[u8; TAM_DADOS]) -> u16 {
        let v = match dados[ADMUX] & 0x0F {
            c @ 0..=7 => self.canais[c as usize],
            8 => 0.378125, // sensor de temperatura a 25 °C
            14 => 1.1,
            _ => 0.0,
        };
        let bruto = (v / self.tensao_referencia(dados) * 1024.0).floor();
        bruto.clamp(0.0, 1023.0) as u16
    }

    fn iniciar(&mut self, ciclo: u64, dados: &mut [u8; TAM_DADOS]) {
        self.resultado = self.amostrar(dados);
        let ciclos_adc = if self.primeira { 25 } else { 13 };
        self.primeira = false;
        self.fim = ciclo + ciclos_adc * Self::prescaler(dados);
        dados[ADCSRA] |= ADSC;
    }

    pub fn escrever_adcsra(&mut self, v: u8, ciclo: u64, dados: &mut [u8; TAM_DADOS]) {
        let antigo = dados[ADCSRA];
        // ADIF se limpa escrevendo 1; ADSC só o hardware zera.
        let mut novo = (v & !(ADIF | ADSC)) | (antigo & ADIF & !v) | (antigo & ADSC);
        if v & ADIF != 0 {
            novo &= !ADIF;
        }
        if v & ADEN != 0 && antigo & ADEN == 0 {
            self.primeira = true;
        }
        if v & ADEN == 0 {
            // ADC desligado aborta a conversão.
            self.fim = u64::MAX;
            novo &= !ADSC;
        }
        dados[ADCSRA] = novo;
        if v & ADSC != 0 && v & ADEN != 0 && self.fim == u64::MAX {
            self.iniciar(ciclo, dados);
        }
    }

    pub fn processar(&mut self, agora: u64, dados: &mut [u8; TAM_DADOS]) {
        if self.fim > agora {
            return;
        }
        let fim = self.fim;
        self.fim = u64::MAX;
        let r = self.resultado;
        if dados[ADMUX] & ADLAR != 0 {
            dados[ADCL] = ((r << 6) & 0xFF) as u8;
            dados[ADCH] = (r >> 2) as u8;
        } else {
            dados[ADCL] = (r & 0xFF) as u8;
            dados[ADCH] = ((r >> 8) & 3) as u8;
        }
        dados[ADCSRA] &= !ADSC;
        dados[ADCSRA] |= ADIF;
        // Rodar livre: ADATE ligado e fonte de disparo 0 (ADTS = 000).
        if dados[ADCSRA] & ADATE != 0 && dados[ADCSRB] & 0x07 == 0 && dados[ADCSRA] & ADEN != 0 {
            self.iniciar(fim, dados);
        }
    }
}
