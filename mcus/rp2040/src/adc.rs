//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/adc.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! ADC de 12 bits, 5 canais: 0 a 3 nos GPIO 26 a 29, 4 no sensor de temperatura. A tensão de
//! cada canal vem de fora (o circuito) em milivolts; a referência é 3,3 V. Cada conversão leva
//! 2 µs (96 ciclos de 48 MHz), como no rp2040js.
//!
//! Diferenças: o rp2040js grava o canal do round-robin com a máscara errada
//! (`channel & CS_AINSEL_SHIFT`); aqui usa a máscara do campo. A conversão termina por instante
//! do simulador (não por alarme).

use std::collections::VecDeque;

const CS_EN: u32 = 1;
const CS_TS_EN: u32 = 1 << 1;
const CS_START_ONE: u32 = 1 << 2;
const CS_START_MANY: u32 = 1 << 3;
const CS_READY: u32 = 1 << 8;
const CS_ERR: u32 = 1 << 9;
const CS_ERR_STICKY: u32 = 1 << 10;
const CS_ESCRITA: u32 = (0x1f << 16) | (7 << 12) | CS_START_MANY | CS_START_ONE | CS_TS_EN | CS_EN;

const FCS_EN: u32 = 1;
const FCS_SHIFT: u32 = 1 << 1;
const FCS_ERR: u32 = 1 << 2;
const FCS_DREQ_EN: u32 = 1 << 3;
const FCS_EMPTY: u32 = 1 << 8;
const FCS_FULL: u32 = 1 << 9;
const FCS_UNDER: u32 = 1 << 10;
const FCS_OVER: u32 = 1 << 11;
const FCS_ESCRITA: u32 = (0xf << 24) | FCS_DREQ_EN | FCS_ERR | FCS_SHIFT | FCS_EN;

/// Duração de uma conversão.
pub const PS_POR_AMOSTRA: u64 = 2_000_000;
/// Tensão de referência (ADC_VREF) em mV.
pub const VREF_MV: u32 = 3300;

#[derive(Debug, Clone)]
pub struct Adc {
    cs: u32,
    fcs: u32,
    div: u32,
    inte: u32,
    intf: u32,
    resultado: u32,
    fifo: VecDeque<u16>,
    /// Tensão de cada canal, em mV. O canal 4 começa em 706 mV (27 °C).
    pub canais_mv: [u32; 5],
    /// Conversão em curso: termina em `fim_ps`.
    fim_ps: Option<u64>,
    canal_atual: usize,
    /// Próxima conversão do modo contínuo (START_MANY).
    proxima_ps: Option<u64>,
}

impl Default for Adc {
    fn default() -> Self {
        Self::novo()
    }
}

impl Adc {
    pub fn novo() -> Self {
        Adc {
            cs: 0,
            fcs: 0,
            div: 0,
            inte: 0,
            intf: 0,
            resultado: 0,
            fifo: VecDeque::new(),
            canais_mv: [0, 0, 0, 0, 706],
            fim_ps: None,
            canal_atual: 0,
            proxima_ps: None,
        }
    }

    /// Reset do bloco: as tensões de fora continuam (são do circuito, não do chip).
    pub fn reiniciar_mantendo_tensoes(&mut self) {
        let mv = self.canais_mv;
        *self = Adc::novo();
        self.canais_mv = mv;
    }

    fn canal_ativo(&self) -> usize {
        ((self.cs >> 12) & 7) as usize
    }

    /// Código de 12 bits para a tensão do canal.
    pub fn codigo(&self, canal: usize) -> u32 {
        let mv = self.canais_mv.get(canal).copied().unwrap_or(0).min(VREF_MV);
        (mv * 4095 + VREF_MV / 2) / VREF_MV
    }

    fn limiar(&self) -> usize {
        ((self.fcs >> 24) & 0xf) as usize
    }

    pub fn irq(&self) -> bool {
        let raw = u32::from(self.fifo.len() >= self.limiar().max(1) && self.fcs & FCS_EN != 0);
        (raw & self.inte) | self.intf != 0
    }

    /// Há amostra para o DMA (DREQ_ADC)?
    pub fn dreq(&self) -> bool {
        self.fcs & FCS_DREQ_EN != 0 && self.fifo.len() >= self.limiar().max(1)
    }

    fn iniciar(&mut self, agora: u64) {
        self.canal_atual = self.canal_ativo();
        self.fim_ps = Some(agora + PS_POR_AMOSTRA);
    }

    pub fn proximo_ps(&self) -> Option<u64> {
        match (self.fim_ps, self.proxima_ps) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Termina conversões cujo instante chegou. Devolve `true` se algo mudou (IRQ/DREQ).
    pub fn avancar(&mut self, agora: u64) -> bool {
        let mut mudou = false;
        loop {
            if let Some(p) = self.proxima_ps {
                if p <= agora && self.fim_ps.is_none() {
                    self.proxima_ps = None;
                    if self.cs & CS_START_MANY != 0 {
                        self.iniciar(p);
                    }
                }
            }
            match self.fim_ps {
                Some(f) if f <= agora => {
                    self.fim_ps = None;
                    self.concluir(f);
                    mudou = true;
                }
                _ => break,
            }
        }
        mudou
    }

    fn concluir(&mut self, quando: u64) {
        let canal = self.canal_atual;
        let erro = canal > 4;
        let valor = if erro { 0 } else { self.codigo(canal) };
        self.resultado = valor;
        if erro {
            self.cs |= CS_ERR_STICKY | CS_ERR;
        } else {
            self.cs &= !CS_ERR;
        }
        if self.fcs & FCS_EN != 0 {
            if self.fifo.len() >= 4 {
                self.fcs |= FCS_OVER;
            } else {
                let mut v = valor & 0xfff;
                if self.fcs & FCS_SHIFT != 0 {
                    v >>= 4;
                }
                if erro && self.fcs & FCS_ERR != 0 {
                    v |= 1 << 15;
                }
                self.fifo.push_back(v as u16);
            }
        }
        let rodizio = (self.cs >> 16) & 0x1f;
        if rodizio != 0 {
            let mut c = (self.canal_ativo() + 1) % 5;
            while rodizio & (1 << c) == 0 {
                c = (c + 1) % 5;
            }
            self.cs = (self.cs & !(7 << 12)) | ((c as u32) << 12);
        }
        if self.cs & CS_START_MANY != 0 {
            // DIV: período em ciclos de 48 MHz (INT + FRAC/256 + 1); a conversão já gastou 96
            let ciclos =
                1.0 + f64::from((self.div >> 8) & 0xffff) + f64::from(self.div & 0xff) / 256.0;
            let resto_ps = ((ciclos - 96.0).max(0.0) * 1e12 / 48e6) as u64;
            self.proxima_ps = Some(quando + resto_ps);
        }
    }

    pub fn ler(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.cs | if self.fim_ps.is_none() { CS_READY } else { 0 },
            0x04 => self.resultado,
            0x08 => {
                let n = self.fifo.len() as u32;
                self.fcs
                    | (n << 16)
                    | if n >= 4 { FCS_FULL } else { 0 }
                    | if n == 0 { FCS_EMPTY } else { 0 }
            }
            0x0c => match self.fifo.pop_front() {
                Some(v) => u32::from(v),
                None => {
                    self.fcs |= FCS_UNDER;
                    0
                }
            },
            0x10 => self.div,
            0x14 => u32::from(self.fifo.len() >= self.limiar().max(1)),
            0x18 => self.inte,
            0x1c => self.intf,
            0x20 => (u32::from(self.irq())) & 1,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, v: u32, agora: u64) {
        match off {
            0x00 => {
                self.cs &= !(v & CS_ERR_STICKY);
                self.cs = (self.cs & !CS_ESCRITA) | (v & CS_ESCRITA);
                // START_ONE se limpa sozinho
                self.cs &= !CS_START_ONE;
                if v & CS_EN != 0
                    && self.fim_ps.is_none()
                    && v & (CS_START_ONE | CS_START_MANY) != 0
                {
                    self.iniciar(agora);
                }
                if v & CS_START_MANY == 0 {
                    self.proxima_ps = None;
                }
            }
            0x08 => {
                self.fcs &= !(v & (FCS_OVER | FCS_UNDER));
                self.fcs = (self.fcs & !FCS_ESCRITA) | (v & FCS_ESCRITA);
            }
            0x10 => self.div = v & 0xff_ffff,
            0x18 => self.inte = v & 1,
            0x1c => self.intf = v & 1,
            _ => {}
        }
    }
}
