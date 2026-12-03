//! Watchdog: oscilador de 128 kHz, modo interrupção, modo reset e os dois juntos.
//!
//! Baseado no modelo `AVRWatchdog` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES): mesmo
//! período (2048 << WDP ciclos do oscilador de 128 kHz, 16 ms a 8 s), mesma janela de 4 ciclos do
//! WDCE e mesma regra do modo "interrupção e reset" (o primeiro estouro gera a interrupção e
//! desliga WDIE; o seguinte reinicia o chip). Diferenças: WDE pode ser ligado sem a sequência
//! (só desligar e mudar o prescaler a exigem, como no datasheet), WDRF em MCUSR força WDE e, depois
//! de um reset pelo watchdog, ele continua ligado com 16 ms.

use crate::regs::*;

const WDIF: u8 = 0x80;
const WDIE: u8 = 0x40;
const WDP3: u8 = 0x20;
const WDCE: u8 = 0x10;
const WDE: u8 = 0x08;
const WDP210: u8 = 0x07;
const PROTEGIDOS: u8 = WDP3 | WDP210;
/// Bit de MCUSR: o último reset foi do watchdog.
pub(crate) const WDRF: u8 = 0x08;

/// Frequência do oscilador do watchdog.
const OSCILADOR_HZ: u64 = 128_000;

pub(crate) struct Watchdog {
    freq: u32,
    /// Até quando vale a janela aberta pelo WDCE.
    wdce_fim: u64,
    /// Ciclo do próximo estouro (`u64::MAX` = desligado).
    prazo: u64,
}

impl Watchdog {
    pub fn novo(freq: u32) -> Self {
        Watchdog {
            freq,
            wdce_fim: u64::MAX,
            prazo: u64::MAX,
        }
    }

    pub fn reiniciar(&mut self) {
        self.wdce_fim = u64::MAX;
        self.prazo = u64::MAX;
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.prazo.min(self.wdce_fim)
    }

    /// Ciclos de CPU de um período do watchdog com o prescaler atual.
    fn periodo(&self, wdtcsr: u8) -> u64 {
        let wdp = ((wdtcsr & WDP3) >> 2) | (wdtcsr & WDP210);
        let ticks = 2048u64 << wdp.min(9);
        (self.freq as u64 * ticks / OSCILADOR_HZ).max(1)
    }

    fn ligado(wdtcsr: u8) -> bool {
        wdtcsr & (WDE | WDIE) != 0
    }

    fn rearmar(&mut self, ciclo: u64, wdtcsr: u8) {
        self.prazo = if Self::ligado(wdtcsr) {
            ciclo + self.periodo(wdtcsr)
        } else {
            u64::MAX
        };
    }

    /// Instrução WDR: recomeça a contagem.
    pub fn wdr(&mut self, ciclo: u64, dados: &[u8; TAM_DADOS]) {
        if self.prazo != u64::MAX {
            self.rearmar(ciclo, dados[WDTCSR]);
        }
    }

    /// WDRF ligado em MCUSR mantém WDE ligado.
    pub fn ajustar_wde(&mut self, dados: &mut [u8; TAM_DADOS]) {
        if dados[MCUSR] & WDRF != 0 {
            dados[WDTCSR] |= WDE;
        }
    }

    /// Escrita em WDTCSR.
    pub fn escrever(&mut self, v: u8, ciclo: u64, dados: &mut [u8; TAM_DADOS]) {
        let antigo = dados[WDTCSR];
        let janela = ciclo <= self.wdce_fim && antigo & WDCE != 0;
        let mut novo = antigo & !(WDIF | WDIE | WDCE);
        // WDIF: escrever 1 limpa; se não, fica como estava.
        if v & WDIF == 0 {
            novo |= antigo & WDIF;
        }
        novo |= v & WDIE;
        if v & WDCE != 0 && v & WDE != 0 {
            // Abre a janela de 4 ciclos; WDE e o prescaler não mudam nesta escrita.
            self.wdce_fim = ciclo + 4;
            novo |= WDCE;
        } else if janela {
            novo = (novo & !(PROTEGIDOS | WDE)) | (v & (PROTEGIDOS | WDE));
            self.wdce_fim = u64::MAX;
        } else {
            // Fora da janela só dá para ligar WDE.
            novo |= v & WDE;
        }
        dados[WDTCSR] = novo;
        self.ajustar_wde(dados);
        self.rearmar(ciclo, dados[WDTCSR]);
    }

    /// Depois de um reset pelo watchdog: WDE ligado, prescaler zerado (16 ms).
    pub fn forcar_apos_reset(&mut self, ciclo: u64, dados: &mut [u8; TAM_DADOS]) {
        dados[WDTCSR] = WDE;
        self.rearmar(ciclo, WDE);
    }

    /// Trata o estouro. Devolve `true` se o chip deve ser reiniciado.
    pub fn processar(&mut self, agora: u64, dados: &mut [u8; TAM_DADOS]) -> bool {
        if self.wdce_fim <= agora {
            self.wdce_fim = u64::MAX;
            dados[WDTCSR] &= !WDCE;
        }
        if self.prazo > agora {
            return false;
        }
        let w = dados[WDTCSR];
        if !Self::ligado(w) {
            self.prazo = u64::MAX;
            return false;
        }
        if w & WDIE != 0 {
            dados[WDTCSR] |= WDIF;
            if w & WDE != 0 {
                // Interrupção e reset: a próxima vez reinicia.
                dados[WDTCSR] &= !WDIE;
            }
        } else if w & WDE != 0 {
            self.prazo = u64::MAX;
            return true;
        }
        let prazo = self.prazo;
        self.rearmar(prazo, dados[WDTCSR]);
        false
    }
}
