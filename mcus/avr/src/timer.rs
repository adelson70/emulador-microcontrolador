//! Timer/Counter do AVR: 8 bits (Timer0/Timer2) e 16 bits (Timer1, e Timer3/4/5 no ATmega2560).
//!
//! Portado do modelo `AVRTimer` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES): mesmas
//! tabelas de modo (WGM), mesmos valores de TOP, de atualização de OCR e de TOV, mesma regra de
//! saída de comparação (OCnA/OCnB/OCnC). A mecânica de contagem é nossa: em vez de avançar de tick em
//! tick, o timer salta de "marco" em "marco" (próximo casamento de comparação, TOP ou BOTTOM), e
//! cada efeito sai datado com o ciclo exato do tick em que aconteceu.
//!
//! Convenção (igual à do avr8js): a flag de comparação sobe no tick em que TCNT *chega* ao valor
//! de OCR. No hardware real ela sobe um tick depois; o período de cada modo é o mesmo.
//!
//! Também aqui (código nosso): canal C dos timers de 16 bits do ATmega2560, captura de entrada
//! (ICRn/ICFn) e o relógio parado nos modos de sono profundo.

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
    /// TCCRnC (0 nos timers de 8 bits, que têm FOC em TCCRnB).
    pub tccrc: usize,
    pub tcnt: usize,
    /// OCRnA, OCRnB, OCRnC (0 = canal inexistente).
    pub ocr: [usize; 3],
    /// Quantos canais de comparação (2 ou 3).
    pub canais: usize,
    pub icr: usize,
    pub tifr: usize,
    pub timsk: usize,
    /// (índice da porta no modelo, pino) de OCnA, OCnB e OCnC.
    pub pinos: [(u8, u8); 3],
    pub divisores: [u32; 8],
    /// Tem entrada de clock externo (Tn): CS = 6 e 7 contam bordas do pino.
    pub externo: bool,
}

pub(crate) const DIV01: [u32; 8] = [0, 1, 8, 64, 256, 1024, 0, 0];
pub(crate) const DIV2: [u32; 8] = [0, 1, 8, 32, 64, 128, 256, 1024];

/// Timer de 16 bits com TCCRnA em `base` e flags em `tifr`/`timsk`.
pub(crate) const fn timer16(
    base: usize,
    tifr: usize,
    timsk: usize,
    canais: usize,
    pinos: [(u8, u8); 3],
) -> CfgTimer {
    CfgTimer {
        bits16: true,
        tccra: base,
        tccrb: base + 1,
        tccrc: base + 2,
        tcnt: base + 4,
        ocr: [base + 8, base + 10, if canais == 3 { base + 12 } else { 0 }],
        canais,
        icr: base + 6,
        tifr,
        timsk,
        pinos,
        divisores: DIV01,
        externo: true,
    }
}

/// Timer de 8 bits (Timer0 ou Timer2) com TCCRnA em `base`.
pub(crate) const fn timer8(
    base: usize,
    tifr: usize,
    timsk: usize,
    pinos: [(u8, u8); 2],
    divisores: [u32; 8],
    externo: bool,
) -> CfgTimer {
    CfgTimer {
        bits16: false,
        tccra: base,
        tccrb: base + 1,
        tccrc: 0,
        tcnt: base + 2,
        ocr: [base + 3, base + 4, 0],
        canais: 2,
        icr: 0,
        tifr,
        timsk,
        pinos: [pinos[0], pinos[1], (0, 0)],
        divisores,
        externo,
    }
}

/// Bits de TIFR.
pub(crate) const TOV: u8 = 1 << 0;
pub(crate) const OCFA: u8 = 1 << 1;
pub(crate) const OCFB: u8 = 1 << 2;
pub(crate) const OCFC: u8 = 1 << 3;
pub(crate) const ICF: u8 = 1 << 5;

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
    /// OCRnA/B/C em uso e o valor escrito esperando a atualização (buffer duplo dos PWM).
    ocr: [u16; 3],
    buf: [u16; 3],
    icr: u16,
    /// Registrador temporário do byte alto (leitura/escrita de 16 bits).
    temp: u8,
    modo: Modo,
    topo: Topo,
    atualiza: Atualiza,
    tov: QuandoTov,
    com: [u8; 3],
    /// Relógio parado pelo modo de sono (o `ultimo` anda junto com o tempo parado).
    pub parado: bool,
}

const MASCARA_OCF: [u8; 3] = [OCFA, OCFB, OCFC];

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
            ocr: [0; 3],
            buf: [0; 3],
            icr: 0,
            temp: 0,
            modo: Normal,
            topo: Topo::Fixo(if cfg.bits16 { 0xFFFF } else { 0xFF }),
            atualiza: Imediato,
            tov: NoMax,
            com: [0; 3],
            parado: false,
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
            Topo::OcrA => self.ocr[0],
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
        let canais = &self.ocr[..self.cfg.canais];
        if self.fase() {
            if top == 0 {
                return u32::MAX;
            }
            if self.subindo {
                if t >= top {
                    return 1;
                }
                let mut d = top - t;
                for &q in canais {
                    let q = q as u32;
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
                for &q in canais {
                    let q = q as u32;
                    if q < t && t - q < d {
                        d = t - q;
                    }
                }
                d
            }
        } else {
            let w = if t <= top { top } else { self.max as u32 };
            let mut d = w - t + 1;
            for &q in canais {
                let q = q as u32;
                if q > t && q <= w && q - t < d {
                    d = q - t;
                }
            }
            d
        }
    }

    /// Ciclo do próximo evento deste timer, ou `u64::MAX` se parado.
    pub fn proximo_ciclo(&self) -> u64 {
        if self.div == 0 || self.parado {
            return u64::MAX;
        }
        let m = self.marco();
        if m == u32::MAX {
            return u64::MAX;
        }
        self.ultimo + m as u64 * self.div as u64
    }

    /// Para o relógio do timer (sono profundo) ou volta a ligá-lo. `agora` é o ciclo da mudança.
    pub fn parar_relogio(
        &mut self,
        parar: bool,
        agora: u64,
        dados: &mut [u8; TAM_DADOS],
        ef: &mut Vec<EfeitoPino>,
    ) {
        if parar == self.parado {
            return;
        }
        if parar {
            self.sincronizar(agora, dados, ef);
            self.parado = true;
            // Guarda quanto faltava do tick em curso, relativo a `agora`.
            self.ultimo = agora - self.ultimo;
        } else {
            self.parado = false;
            self.ultimo = agora - self.ultimo;
        }
    }

    /// Coloca o timer em dia até o ciclo `ate`.
    pub fn sincronizar(&mut self, ate: u64, dados: &mut [u8; TAM_DADOS], ef: &mut Vec<EfeitoPino>) {
        if self.div == 0 || self.parado || ate <= self.ultimo {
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
            self.chegada_fase(k, dados);
        } else {
            self.chegada_subida(k, ciclo, dados, ef);
        }
        self.comparar(ciclo, dados, ef);
    }

    fn atualizar_ocr(&mut self) {
        self.ocr = self.buf;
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
                self.atualizar_ocr();
            }
            if self.modo == PwmRapido {
                for c in 0..self.cfg.canais {
                    if self.com[c] != 0 {
                        self.efeito_comparacao(c, true, ciclo, ef);
                    }
                }
            }
        } else {
            self.tcnt = (t + k) as u16;
        }
    }

    fn chegada_fase(&mut self, k: u32, dados: &mut [u8; TAM_DADOS]) {
        let top = self.top();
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
                        self.atualizar_ocr();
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
                    self.atualizar_ocr();
                }
            }
        }
    }

    fn comparar(&mut self, ciclo: u64, dados: &mut [u8; TAM_DADOS], ef: &mut Vec<EfeitoPino>) {
        for (c, &mascara) in MASCARA_OCF.iter().enumerate().take(self.cfg.canais) {
            if self.tcnt == self.ocr[c] {
                dados[self.cfg.tifr] |= mascara;
                if self.com[c] != 0 {
                    self.efeito_comparacao(c, false, ciclo, ef);
                }
            }
        }
    }

    /// Regra de saída de comparação (tabelas "Compare Output Mode" do datasheet).
    fn efeito_comparacao(
        &mut self,
        canal: usize,
        fundo: bool,
        ciclo: u64,
        ef: &mut Vec<EfeitoPino>,
    ) {
        let com = self.com[canal];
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

    fn empurrar(&self, canal: usize, modo: Override, ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        let (porta, pino) = self.cfg.pinos[canal];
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
        for c in 0..self.cfg.canais {
            let antes = self.com[c];
            let mut com = (a >> (6 - 2 * c)) & 3;
            // COM = 1 em PWM só alterna OCnA (e só nos modos com TOP = OCRnA).
            if com == 1 && pwm && (c != 0 || !toggle_ok) {
                com = 0;
            }
            self.com[c] = com;
            if (antes != 0) != (com != 0) {
                let m = if com != 0 {
                    Override::Habilitar
                } else {
                    Override::Nenhum
                };
                self.empurrar(c, m, ciclo, ef);
            }
        }
    }

    /// FOCnA/FOCnB/FOCnC: força a comparação (só fora dos modos PWM).
    fn forcar(&mut self, valor: u8, ciclo: u64, ef: &mut Vec<EfeitoPino>) {
        if self.pwm() {
            return;
        }
        for c in 0..self.cfg.canais {
            if valor & (0x80 >> c) != 0 && self.com[c] != 0 {
                self.efeito_comparacao(c, false, ciclo, ef);
            }
        }
    }

    /// Captura de entrada (ICPn ou comparador analógico): copia TCNT para ICRn e sobe ICFn.
    /// Nos modos em que ICRn é o TOP a captura não acontece.
    pub fn capturar(&mut self, ciclo: u64, dados: &mut [u8; TAM_DADOS], ef: &mut Vec<EfeitoPino>) {
        if !self.cfg.bits16 || self.topo == Topo::Icr {
            return;
        }
        self.sincronizar(ciclo, dados, ef);
        self.icr = self.tcnt;
        dados[self.cfg.icr] = self.icr as u8;
        dados[self.cfg.icr + 1] = (self.icr >> 8) as u8;
        dados[self.cfg.tifr] |= ICF;
    }

    /// Borda que conta para a captura de entrada (ICESn: 1 = subida).
    pub fn borda_captura(&self, dados: &[u8; TAM_DADOS], nivel: bool) -> bool {
        self.cfg.bits16 && (dados[self.cfg.tccrb] & 0x40 != 0) == nivel
    }

    /// Leitura de um registrador do timer (TCNT, ICR ou TIFR). Devolve `None` se o endereço não
    /// é um dos que precisam de tratamento (o chamador lê de `dados`).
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
        } else if c.bits16 && (addr == c.tcnt + 1 || addr == c.icr + 1) {
            Some(self.temp)
        } else if c.bits16 && addr == c.icr {
            self.temp = (self.icr >> 8) as u8;
            Some(self.icr as u8)
        } else if addr == c.tifr {
            self.sincronizar(ciclo, dados, ef);
            Some(dados[addr])
        } else {
            None
        }
    }

    /// Escrita num registrador do timer.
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
            if !self.parado {
                self.ultimo = ciclo;
            }
            self.externo = match cs {
                6 if c.divisores[6] == 0 && c.externo => Externo::Descida,
                7 if c.divisores[7] == 0 && c.externo => Externo::Subida,
                _ => Externo::Nenhum,
            };
        } else if c.tccrc != 0 && addr == c.tccrc {
            self.forcar(v, ciclo, ef);
            dados[addr] = v & !0xE0;
        } else if addr == c.tcnt {
            self.tcnt = if c.bits16 {
                ((self.temp as u16) << 8) | v as u16
            } else {
                v as u16
            };
            self.subindo = true;
            dados[addr] = v;
        } else if c.bits16 && addr == c.tcnt + 1 {
            self.temp = v;
            dados[addr] = v;
        } else if let Some(canal) = c.ocr[..c.canais].iter().position(|&o| o == addr) {
            let mascara = self.mascara_ocr();
            let valor = if c.bits16 {
                (((self.temp as u16) << 8) | v as u16) & mascara
            } else {
                v as u16
            };
            dados[addr] = v;
            self.buf[canal] = valor;
            if self.atualiza == Imediato {
                self.ocr[canal] = valor;
            }
        } else if c.bits16 && c.ocr[..c.canais].iter().any(|&o| o + 1 == addr) {
            self.temp = v & (self.mascara_ocr() >> 8) as u8;
            dados[addr] = self.temp;
        } else if c.bits16 && addr == c.icr {
            // O datasheet diz que ICRn só é gravável quando é o TOP, mas muito código grava
            // ICRn antes de escolher o modo; aceitamos sempre (como o avr8js).
            self.icr = ((self.temp as u16) << 8) | v as u16;
            dados[addr] = v;
            dados[addr + 1] = self.temp;
        } else if c.bits16 && addr == c.icr + 1 {
            self.temp = v;
        } else {
            dados[addr] = v;
        }
    }

    /// Borda no pino Tn (clock externo).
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
        if conta && !self.parado {
            let m = self.marco();
            self.aplicar(1, m, ciclo, dados, ef);
        }
    }
}
