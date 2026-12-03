//! Timer/Counter 0, 1 e 2 do ATmega328P.
//!
//! Portado do modelo `AVRTimer` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES): mesmas
//! tabelas de modo (WGM), mesmos valores de TOP, de atualização de OCR e de TOV, mesma regra de
//! saída de comparação (OCnA/OCnB). A mecânica de contagem é nossa: em vez de avançar de tick em
//! tick, o timer salta de "marco" em "marco" (próximo casamento de comparação, TOP ou BOTTOM), e
//! cada efeito sai datado com o ciclo exato do tick em que aconteceu.
//!
//! Convenção (igual à do avr8js): a flag de comparação sobe no tick em que TCNT *chega* ao valor
//! de OCR. No hardware real ela sobe um tick depois; o período de cada modo é o mesmo.

use crate::gpio::Override;
use crate::regs::TAM_DADOS;

/// Efeito de um timer sobre um pino de comparação (aplicado pelo MCU, que dono da GPIO).
#[derive(Clone, Copy, Debug)]
pub(crate) struct EfeitoPino {
    pub ciclo: u64,
    pub porta: u8,
    pub pino: u8,
    pub modo: Override,
}

/// Endereços e pinos de um timer.
pub(crate) struct CfgTimer {
    pub bits16: bool,
    pub tccra: usize,
    pub tccrb: usize,
    pub tccrc: usize,
    pub tcnt: usize,
    pub ocra: usize,
    pub ocrb: usize,
    pub icr: usize,
    pub tifr: usize,
    pub timsk: usize,
    /// (índice da porta, pino) de OCnA e OCnB.
    pub pino_a: (u8, u8),
    pub pino_b: (u8, u8),
    pub divisores: [u32; 8],
}

const DIV01: [u32; 8] = [0, 1, 8, 64, 256, 1024, 0, 0];

pub(crate) static CFG_TIMER0: CfgTimer = CfgTimer {
    bits16: false,
    tccra: 0x44,
    tccrb: 0x45,
    tccrc: 0,
    tcnt: 0x46,
    ocra: 0x47,
    ocrb: 0x48,
    icr: 0,
    tifr: 0x35,
    timsk: 0x6E,
    pino_a: (2, 6),
    pino_b: (2, 5),
    divisores: DIV01,
};

pub(crate) static CFG_TIMER1: CfgTimer = CfgTimer {
    bits16: true,
    tccra: 0x80,
    tccrb: 0x81,
    tccrc: 0x82,
    tcnt: 0x84,
    ocra: 0x88,
    ocrb: 0x8A,
    icr: 0x86,
    tifr: 0x36,
    timsk: 0x6F,
    pino_a: (0, 1),
    pino_b: (0, 2),
    divisores: DIV01,
};

pub(crate) static CFG_TIMER2: CfgTimer = CfgTimer {
    bits16: false,
    tccra: 0xB0,
    tccrb: 0xB1,
    tccrc: 0,
    tcnt: 0xB2,
    ocra: 0xB3,
    ocrb: 0xB4,
    icr: 0,
    tifr: 0x37,
    timsk: 0x70,
    pino_a: (0, 3),
    pino_b: (2, 3),
    divisores: [0, 1, 8, 32, 64, 128, 256, 1024],
};

/// Bits de TIFR.
pub(crate) const TOV: u8 = 1 << 0;
pub(crate) const OCFA: u8 = 1 << 1;
pub(crate) const OCFB: u8 = 1 << 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Modo {
    Normal,
    FasePwm,
    Ctc,
    PwmRapido,
    FaseFreqPwm,
    Reservado,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Topo {
    Fixo(u16),
    OcrA,
    Icr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Atualiza {
    Imediato,
    NoTopo,
    NoFundo,
}

#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QuandoTov {
    NoMax,
    NoTopo,
    NoFundo,
}

/// (modo, TOP, atualização de OCR, TOV, permite COM=1 em PWM)
type Wgm = (Modo, Topo, Atualiza, QuandoTov, bool);

use Atualiza::{Imediato, NoFundo, NoTopo};
use Modo::{Ctc, FaseFreqPwm, FasePwm, Normal, PwmRapido, Reservado};
use QuandoTov::{NoFundo as TovFundo, NoMax, NoTopo as TovTopo};

const WGM_8: [Wgm; 8] = [
    (Normal, Topo::Fixo(0xFF), Imediato, NoMax, false),
    (FasePwm, Topo::Fixo(0xFF), NoTopo, TovFundo, false),
    (Ctc, Topo::OcrA, Imediato, NoMax, false),
    (PwmRapido, Topo::Fixo(0xFF), NoFundo, NoMax, false),
    (Reservado, Topo::Fixo(0xFF), Imediato, NoMax, false),
    (FasePwm, Topo::OcrA, NoTopo, TovFundo, true),
    (Reservado, Topo::Fixo(0xFF), Imediato, NoMax, false),
    (PwmRapido, Topo::OcrA, NoFundo, TovTopo, true),
];

const WGM_16: [Wgm; 16] = [
    (Normal, Topo::Fixo(0xFFFF), Imediato, NoMax, false),
    (FasePwm, Topo::Fixo(0x00FF), NoTopo, TovFundo, false),
    (FasePwm, Topo::Fixo(0x01FF), NoTopo, TovFundo, false),
    (FasePwm, Topo::Fixo(0x03FF), NoTopo, TovFundo, false),
    (Ctc, Topo::OcrA, Imediato, NoMax, false),
    (PwmRapido, Topo::Fixo(0x00FF), NoFundo, TovTopo, false),
    (PwmRapido, Topo::Fixo(0x01FF), NoFundo, TovTopo, false),
    (PwmRapido, Topo::Fixo(0x03FF), NoFundo, TovTopo, false),
    (FaseFreqPwm, Topo::Icr, NoFundo, TovFundo, false),
    (FaseFreqPwm, Topo::OcrA, NoFundo, TovFundo, true),
    (FasePwm, Topo::Icr, NoTopo, TovFundo, false),
    (FasePwm, Topo::OcrA, NoTopo, TovFundo, true),
    (Ctc, Topo::Icr, Imediato, NoMax, false),
    (Reservado, Topo::Fixo(0xFFFF), Imediato, NoMax, false),
    (PwmRapido, Topo::Icr, NoFundo, TovTopo, true),
    (PwmRapido, Topo::OcrA, NoFundo, TovTopo, true),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Externo {
    Nenhum,
    Descida,
    Subida,
}

pub(crate) struct Timer {
    cfg: &'static CfgTimer,
    max: u16,
    div: u32,
    externo: Externo,
    /// Ciclo (alinhado a um tick) a que `tcnt` se refere.
    ultimo: u64,
    tcnt: u16,
    subindo: bool,
    ocr_a: u16,
    ocr_b: u16,
    buf_a: u16,
    buf_b: u16,
    icr: u16,
    /// Registrador temporário do byte alto (leitura/escrita de 16 bits).
    temp: u8,
    modo: Modo,
    topo: Topo,
    atualiza: Atualiza,
    tov: QuandoTov,
    com_a: u8,
    com_b: u8,
}

impl Timer {
    pub fn novo(cfg: &'static CfgTimer) -> Self {
        Timer {
            cfg,
            max: if cfg.bits16 { 0xFFFF } else { 0xFF },
            div: 0,
            externo: Externo::Nenhum,
            ultimo: 0,
            tcnt: 0,
            subindo: true,
            ocr_a: 0,
            ocr_b: 0,
            buf_a: 0,
            buf_b: 0,
            icr: 0,
            temp: 0,
            modo: Normal,
            topo: Topo::Fixo(if cfg.bits16 { 0xFFFF } else { 0xFF }),
            atualiza: Imediato,
            tov: NoMax,
            com_a: 0,
            com_b: 0,
        }
    }

    pub fn reiniciar(&mut self) {
        *self = Timer::novo(self.cfg);
    }

    /// Valor atual de TCNT (sem sincronizar; para testes e depuração).
    pub fn contador(&self) -> u16 {
        self.tcnt
    }

    fn fase(&self) -> bool {
        matches!(self.modo, FasePwm | FaseFreqPwm)
    }

    fn pwm(&self) -> bool {
        matches!(self.modo, FasePwm | FaseFreqPwm | PwmRapido)
    }

    fn top(&self) -> u16 {
        match self.topo {
            Topo::Fixo(v) => v,
            Topo::OcrA => self.ocr_a,
            Topo::Icr => self.icr,
        }
    }

    fn mascara_ocr(&self) -> u16 {
        match self.topo {
            Topo::Fixo(v) => v,
            _ => 0xFFFF,
        }
    }

    /// Ticks até o próximo ponto em que algo pode acontecer (>= 1).
    fn marco(&self) -> u32 {
        let t = self.tcnt as u32;
        let top = self.top() as u32;
        let a = self.ocr_a as u32;
        let b = self.ocr_b as u32;
        if self.fase() {
            if top == 0 {
                return u32::MAX;
            }
            if self.subindo {
                if t >= top {
                    return 1;
                }
                let mut d = top - t;
                for q in [a, b] {
                    if q > t && q - t < d {
                        d = q - t;
                    }
                }
                d
            } else {
                if t == 0 {
                    return 1;
                }
                let mut d = t;
                for q in [a, b] {
                    if q < t && t - q < d {
                        d = t - q;
                    }
                }
                d
            }
        } else {
            let w = if t <= top { top } else { self.max as u32 };
            let mut d = w - t + 1;
            for q in [a, b] {
                if q > t && q <= w && q - t < d {
                    d = q - t;
                }
            }
            d
        }
    }

    /// Ciclo do próximo evento deste timer, ou `u64::MAX` se parado.
    pub fn proximo_ciclo(&self) -> u64 {
        if self.div == 0 {
            return u64::MAX;
        }
        let m = self.marco();
        if m == u32::MAX {
            return u64::MAX;
        }
        self.ultimo + m as u64 * self.div as u64
    }

    /// Coloca o timer em dia até o ciclo `ate`.
    pub fn sincronizar(&mut self, ate: u64, dados: &mut [u8; TAM_DADOS], ef: &mut Vec<EfeitoPino>) {
        if self.div == 0 || ate <= self.ultimo {
            return;
        }
        let div = self.div as u64;
        let mut n = (ate - self.ultimo) / div;
        while n > 0 {
            let m = self.marco() as u64;
            let k = m.min(n);
            self.ultimo += k * div;
            let ciclo = self.ultimo;
            self.aplicar(k as u32, m.min(u32::MAX as u64) as u32, ciclo, dados, ef);
            n -= k;
            if m == u32::MAX as u64 {
                // Parado de verdade (fase com TOP = 0): nada mais muda.
                self.ultimo += n * div;
                break;
            }
        }
    }

    /// Avança `k` ticks, `k <= marco`. Se `k == marco`, trata o evento do ponto de chegada.
    fn aplicar(
        &mut self,
        k: u32,
        marco: u32,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) {
        if marco == u32::MAX {
            return;
        }
        if k < marco {
            if self.fase() && !self.subindo {
                self.tcnt -= k as u16;
            } else {
                self.tcnt += k as u16;
            }
            return;
        }
        if self.fase() {
            self.chegada_fase(k, ciclo, dados, ef);
        } else {
            self.chegada_subida(k, ciclo, dados, ef);
        }
        self.comparar(ciclo, dados, ef);
    }

    fn chegada_subida(
        &mut self,
        k: u32,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) {
        let t = self.tcnt as u32;
        let top = self.top() as u32;
        let w = if t <= top { top } else { self.max as u32 };
        if k == w - t + 1 {
            // Volta para zero (BOTTOM).
            // O contador volta a zero saindo de `w`; só é "MAX" se `w` for o valor máximo.
            let do_max = w == self.max as u32;
            self.tcnt = 0;
            let tov = match self.tov {
                QuandoTov::NoMax => do_max,
                QuandoTov::NoTopo => true,
                QuandoTov::NoFundo => false,
            };
            if tov {
                dados[self.cfg.tifr] |= TOV;
            }
            if self.atualiza == NoFundo {
                self.ocr_a = self.buf_a;
                self.ocr_b = self.buf_b;
            }
            if self.modo == PwmRapido {
                if self.com_a != 0 {
                    self.efeito_comparacao(0, true, ciclo, ef);
                }
                if self.com_b != 0 {
                    self.efeito_comparacao(1, true, ciclo, ef);
                }
            }
        } else {
            self.tcnt = (t + k) as u16;
        }
    }

    fn chegada_fase(
        &mut self,
        k: u32,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        _ef: &mut Vec<EfeitoPino>,
    ) {
        let top = self.top();
        let _ = ciclo;
        if self.subindo {
            if self.tcnt >= top {
                self.subindo = false;
                self.tcnt = self.tcnt.saturating_sub(1);
            } else {
                self.tcnt += k as u16;
                if self.tcnt >= top {
                    self.tcnt = top;
                    self.subindo = false;
                    if self.atualiza == NoTopo {
                        self.ocr_a = self.buf_a;
                        self.ocr_b = self.buf_b;
                    }
                }
            }
        } else if self.tcnt == 0 {
            self.subindo = true;
            self.tcnt = 1.min(top);
        } else {
            self.tcnt -= k as u16;
            if self.tcnt == 0 {
                self.subindo = true;
                dados[self.cfg.tifr] |= TOV;
                if self.atualiza == NoFundo {
                    self.ocr_a = self.buf_a;
                    self.ocr_b = self.buf_b;
                }
            }
        }
    }

    fn comparar(&mut self, ciclo: u64, dados: &mut [u8; TAM_DADOS], ef: &mut Vec<EfeitoPino>) {
        if self.tcnt == self.ocr_a {
            dados[self.cfg.tifr] |= OCFA;
            if self.com_a != 0 {
                self.efeito_comparacao(0, false, ciclo, ef);
            }
        }
        if self.tcnt == self.ocr_b {
            dados[self.cfg.tifr] |= OCFB;
            if self.com_b != 0 {
                self.efeito_comparacao(1, false, ciclo, ef);
            }
        }
    }

    /// Regra de saída de comparação (tabelas "Compare Output Mode" do datasheet).
    fn efeito_comparacao(&mut self, canal: u8, fundo: bool, ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        let com = if canal == 0 { self.com_a } else { self.com_b };
        let invertido = com == 3;
        let modo = match self.modo {
            Normal | Ctc => match com {
                1 => Override::Toggle,
                2 => Override::Clear,
                3 => Override::Set,
                _ => Override::Nenhum,
            },
            PwmRapido => {
                if com == 1 {
                    if fundo {
                        Override::Nenhum
                    } else {
                        Override::Toggle
                    }
                } else if invertido != fundo {
                    Override::Set
                } else {
                    Override::Clear
                }
            }
            FasePwm | FaseFreqPwm => {
                if com == 1 {
                    Override::Toggle
                } else if self.subindo == invertido {
                    Override::Set
                } else {
                    Override::Clear
                }
            }
            Reservado => Override::Nenhum,
        };
        if modo != Override::Nenhum {
            self.empurrar(canal, modo, ciclo, ef);
        }
    }

    fn empurrar(&self, canal: u8, modo: Override, ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        let (porta, pino) = if canal == 0 {
            self.cfg.pino_a
        } else {
            self.cfg.pino_b
        };
        ef.push(EfeitoPino {
            ciclo,
            porta,
            pino,
            modo,
        });
    }

    /// Relê WGM e COM dos registradores de controle.
    fn reconfigurar(&mut self, dados: &[u8; TAM_DADOS], ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        let a = dados[self.cfg.tccra];
        let b = dados[self.cfg.tccrb];
        let wgm = if self.cfg.bits16 {
            (((b >> 1) & 0x0C) | (a & 3)) as usize
        } else {
            (((b >> 1) & 0x04) | (a & 3)) as usize
        };
        let (modo, topo, atualiza, tov, toggle_ok) = if self.cfg.bits16 {
            WGM_16[wgm]
        } else {
            WGM_8[wgm]
        };
        self.modo = modo;
        self.topo = topo;
        self.atualiza = atualiza;
        self.tov = tov;
        let pwm = self.pwm();
        let ant_a = self.com_a;
        let ant_b = self.com_b;
        self.com_a = (a >> 6) & 3;
        if self.com_a == 1 && pwm && !toggle_ok {
            self.com_a = 0;
        }
        self.com_b = (a >> 4) & 3;
        if self.com_b == 1 && pwm {
            self.com_b = 0;
        }
        if (ant_a != 0) != (self.com_a != 0) {
            let m = if self.com_a != 0 {
                Override::Habilitar
            } else {
                Override::Nenhum
            };
            self.empurrar(0, m, ciclo, ef);
        }
        if (ant_b != 0) != (self.com_b != 0) {
            let m = if self.com_b != 0 {
                Override::Habilitar
            } else {
                Override::Nenhum
            };
            self.empurrar(1, m, ciclo, ef);
        }
    }

    /// FOCnA/FOCnB: força a comparação (só fora dos modos PWM).
    fn forcar(&mut self, valor: u8, ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        if self.pwm() {
            return;
        }
        if valor & 0x80 != 0 && self.com_a != 0 {
            self.efeito_comparacao(0, false, ciclo, ef);
        }
        if valor & 0x40 != 0 && self.com_b != 0 {
            self.efeito_comparacao(1, false, ciclo, ef);
        }
    }

    /// Leitura de um registrador do timer (TCNT ou TIFR). Devolve `None` se o endereço não é
    /// um dos que precisam de tratamento (o chamador lê de `dados`).
    pub fn ler(
        &mut self,
        addr: usize,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) -> Option<u8> {
        let c = self.cfg;
        if addr == c.tcnt {
            self.sincronizar(ciclo, dados, ef);
            if c.bits16 {
                self.temp = (self.tcnt >> 8) as u8;
                dados[c.tcnt + 1] = self.temp;
            }
            dados[c.tcnt] = self.tcnt as u8;
            Some(self.tcnt as u8)
        } else if c.bits16 && addr == c.tcnt + 1 {
            Some(self.temp)
        } else if addr == c.tifr {
            self.sincronizar(ciclo, dados, ef);
            Some(dados[addr])
        } else {
            None
        }
    }

    /// Escrita num registrador do timer. Devolve `true` se o `dados` já foi atualizado aqui.
    pub fn escrever(
        &mut self,
        addr: usize,
        v: u8,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) {
        let c = self.cfg;
        self.sincronizar(ciclo, dados, ef);
        if addr == c.tifr {
            dados[addr] &= !v;
        } else if addr == c.timsk {
            dados[addr] = v;
        } else if addr == c.tccra {
            dados[addr] = v;
            self.reconfigurar(dados, ciclo, ef);
        } else if addr == c.tccrb {
            let mut v = v;
            if c.tccrc == 0 {
                self.forcar(v, ciclo, ef);
                v &= !0xC0;
            }
            dados[addr] = v;
            self.reconfigurar(dados, ciclo, ef);
            let cs = (v & 7) as usize;
            self.div = c.divisores[cs];
            self.ultimo = ciclo;
            self.externo = match cs {
                6 if c.divisores[6] == 0 && self.tem_pino_externo() => Externo::Descida,
                7 if c.divisores[7] == 0 && self.tem_pino_externo() => Externo::Subida,
                _ => Externo::Nenhum,
            };
        } else if c.tccrc != 0 && addr == c.tccrc {
            self.forcar(v, ciclo, ef);
            dados[addr] = v & !0xC0;
        } else if addr == c.tcnt {
            self.tcnt = ((self.temp as u16) << 8) | v as u16;
            if !c.bits16 {
                self.tcnt = v as u16;
            }
            self.subindo = true;
            dados[addr] = v;
        } else if c.bits16 && addr == c.tcnt + 1 {
            self.temp = v;
            dados[addr] = v;
        } else if addr == c.ocra || addr == c.ocrb {
            let mascara = self.mascara_ocr();
            let valor = if c.bits16 {
                (((self.temp as u16) << 8) | v as u16) & mascara
            } else {
                v as u16
            };
            dados[addr] = v;
            if addr == c.ocra {
                self.buf_a = valor;
                if self.atualiza == Imediato {
                    self.ocr_a = valor;
                }
            } else {
                self.buf_b = valor;
                if self.atualiza == Imediato {
                    self.ocr_b = valor;
                }
            }
        } else if c.bits16 && (addr == c.ocra + 1 || addr == c.ocrb + 1) {
            self.temp = v & (self.mascara_ocr() >> 8) as u8;
            dados[addr] = self.temp;
        } else if c.bits16 && addr == c.icr {
            self.icr = ((self.temp as u16) << 8) | v as u16;
            dados[addr] = v;
        } else if c.bits16 && addr == c.icr + 1 {
            self.temp = v;
            dados[addr] = v;
        } else {
            dados[addr] = v;
        }
    }

    fn tem_pino_externo(&self) -> bool {
        // Timer 2 não tem entrada de clock externo.
        std::ptr::eq(self.cfg, &CFG_TIMER0) || std::ptr::eq(self.cfg, &CFG_TIMER1)
    }

    /// Borda no pino T0/T1 (clock externo).
    pub fn borda_externa(
        &mut self,
        nivel: bool,
        ciclo: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) {
        let conta = match self.externo {
            Externo::Nenhum => false,
            Externo::Subida => nivel,
            Externo::Descida => !nivel,
        };
        if conta {
            let m = self.marco();
            self.aplicar(1, m, ciclo, dados, ef);
        }
    }
}
