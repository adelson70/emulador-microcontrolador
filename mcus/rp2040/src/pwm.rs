//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/pwm.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! PWM: 8 fatias, cada uma com contador de 16 bits, divisor fracionário (8.4), saídas A e B,
//! modo de fase correta e os modos de entrada pelo pino B (porta, borda de subida, de descida).
//!
//! Diferença em relação ao rp2040js: lá o contador é um `Timer32` com alarmes do relógio do
//! simulador; aqui a posição do contador é calculada pelos ciclos de `clk_sys` (sem estado por
//! ciclo) e cada borda das saídas sai com o ciclo exato em que acontece.

pub const CSR_EN: u32 = 1;
pub const CSR_PH_CORRECT: u32 = 1 << 1;
pub const CSR_A_INV: u32 = 1 << 2;
pub const CSR_B_INV: u32 = 1 << 3;
const CSR_PH_RET: u32 = 1 << 6;
const CSR_PH_ADV: u32 = 1 << 7;

/// Fonte do contador (CSR.DIVMODE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModoDiv {
    Livre,
    PortaB,
    SubidaB,
    DescidaB,
}

/// Uma fatia (slice) do PWM.
#[derive(Debug, Clone)]
pub struct Fatia {
    pub csr: u32,
    pub div: u32,
    cc: u32,
    top: u32,
    /// Valores em uso (CC e TOP têm buffer duplo: valem a partir do próximo fim de período).
    cc_ativo: u32,
    top_ativo: u32,
    /// Posição no período (em tiques do contador) no ciclo `ciclo_ref`.
    q_ref: u64,
    ciclo_ref: u64,
    /// Sobra de ciclos (em dezesseis avos) ainda não convertida em tique.
    resto16: u64,
    /// Contador de bordas no pino B, em dezesseis avos de tique (modos de borda).
    bordas16: u64,
    ultimo_b: bool,
    pub saida_a: bool,
    pub saida_b: bool,
    /// Fins de período ainda não atendidos pelo DMA (DREQ_PWM_WRAPn).
    pub dreq_pendente: u32,
}

impl Fatia {
    fn nova() -> Self {
        Fatia {
            csr: 0,
            div: 1 << 4,
            cc: 0,
            top: 0xffff,
            cc_ativo: 0,
            top_ativo: 0xffff,
            q_ref: 0,
            ciclo_ref: 0,
            resto16: 0,
            bordas16: 0,
            ultimo_b: false,
            saida_a: false,
            saida_b: false,
            dreq_pendente: 0,
        }
    }

    fn modo(&self) -> ModoDiv {
        match (self.csr >> 4) & 3 {
            0 => ModoDiv::Livre,
            1 => ModoDiv::PortaB,
            2 => ModoDiv::SubidaB,
            _ => ModoDiv::DescidaB,
        }
    }

    fn fase_correta(&self) -> bool {
        self.csr & CSR_PH_CORRECT != 0
    }

    /// Divisor em dezesseis avos (INT 0 vale 256).
    fn div16(&self) -> u64 {
        let int = u64::from((self.div >> 4) & 0xff);
        let int = if int == 0 { 256 } else { int };
        int * 16 + u64::from(self.div & 0xf)
    }

    /// Tamanho do período em tiques.
    fn periodo(&self) -> u64 {
        let t = u64::from(self.top_ativo) + 1;
        if self.fase_correta() {
            2 * t
        } else {
            t
        }
    }

    /// O contador corre sozinho (com o tempo)?
    fn corre_com_tempo(&self, b: bool) -> bool {
        self.csr & CSR_EN != 0
            && match self.modo() {
                ModoDiv::Livre => true,
                ModoDiv::PortaB => b,
                _ => false,
            }
    }

    /// Valor do contador para a posição `q` do período.
    fn contador_em(&self, q: u64) -> u32 {
        let t = u64::from(self.top_ativo) + 1;
        if self.fase_correta() && q >= t {
            (2 * t - 1 - q) as u32
        } else {
            q as u32
        }
    }

    /// Níveis de A e B (antes da inversão) na posição `q`.
    fn niveis_em(&self, q: u64) -> (bool, bool) {
        let c = self.contador_em(q);
        let a = c < (self.cc_ativo & 0xffff);
        let b = c < (self.cc_ativo >> 16);
        (a, b)
    }

    fn aplicar_niveis(&mut self, q: u64) -> bool {
        let (a, b) = self.niveis_em(q);
        let a = a ^ (self.csr & CSR_A_INV != 0);
        let b = b ^ (self.csr & CSR_B_INV != 0);
        let mudou = a != self.saida_a || b != self.saida_b;
        self.saida_a = a;
        self.saida_b = b;
        mudou
    }

    /// Próxima posição (> q, ≤ período) em que alguma saída pode mudar; o período = fim.
    fn proximo_marco(&self, q: u64) -> u64 {
        let l = self.periodo();
        let mut m = l;
        let ccs = [
            u64::from(self.cc_ativo & 0xffff),
            u64::from(self.cc_ativo >> 16),
        ];
        for cc in ccs {
            let candidatos = if self.fase_correta() {
                [cc, l.saturating_sub(cc)]
            } else {
                [cc, cc]
            };
            for c in candidatos {
                if c > q && c < m {
                    m = c;
                }
            }
        }
        m
    }

    fn atualizar_buffers(&mut self) {
        self.cc_ativo = self.cc;
        self.top_ativo = self.top;
    }

    /// Leva a referência até o ciclo `agora` sem passar de marcos (uso interno: o chamador já
    /// processou os marcos até ali).
    fn sincronizar(&mut self, agora: u64, b: bool) {
        if agora <= self.ciclo_ref {
            return;
        }
        if self.corre_com_tempo(b) {
            let d16 = self.div16();
            let total = (agora - self.ciclo_ref) * 16 + self.resto16;
            let tiques = total / d16;
            self.resto16 = total % d16;
            let l = self.periodo();
            self.q_ref = (self.q_ref + tiques) % l;
        }
        self.ciclo_ref = agora;
    }

    /// Avança até o ciclo `ate`. Chama `mudou(ciclo, a, b)` a cada mudança de saída e devolve
    /// quantos fins de período (interrupções) houve.
    fn avancar(&mut self, ate: u64, b: bool, mut mudou: impl FnMut(u64, bool, bool)) -> u32 {
        if !self.corre_com_tempo(b) {
            self.ciclo_ref = self.ciclo_ref.max(ate);
            return 0;
        }
        let mut wraps = 0;
        let d16 = self.div16();
        loop {
            let alvo = self.proximo_marco(self.q_ref);
            let dt = alvo - self.q_ref;
            let precisa16 = (dt * d16).saturating_sub(self.resto16);
            let ciclo = self.ciclo_ref + precisa16.div_ceil(16);
            if ciclo > ate {
                break;
            }
            self.resto16 = (ciclo - self.ciclo_ref) * 16 + self.resto16 - dt * d16;
            self.ciclo_ref = ciclo;
            let l = self.periodo();
            if alvo >= l {
                self.q_ref = 0;
                wraps += 1;
                self.atualizar_buffers();
            } else {
                self.q_ref = alvo;
            }
            if self.aplicar_niveis(self.q_ref) {
                mudou(ciclo, self.saida_a, self.saida_b);
            }
        }
        self.sincronizar(ate, b);
        wraps
    }

    /// Ciclo do próximo fim de período, se o contador corre com o tempo.
    fn proximo_wrap(&self, b: bool) -> Option<u64> {
        if !self.corre_com_tempo(b) {
            return None;
        }
        let dt = self.periodo() - self.q_ref;
        let precisa16 = (dt * self.div16()).saturating_sub(self.resto16);
        Some(self.ciclo_ref + precisa16.div_ceil(16))
    }

    /// Avança `n` tiques de uma vez (PH_ADV, bordas no pino B).
    fn tiques(&mut self, n: u64, mut mudou: impl FnMut()) -> u32 {
        let mut wraps = 0;
        for _ in 0..n {
            self.q_ref += 1;
            if self.q_ref >= self.periodo() {
                self.q_ref = 0;
                wraps += 1;
                self.atualizar_buffers();
            }
            if self.aplicar_niveis(self.q_ref) {
                mudou();
            }
        }
        wraps
    }
}

/// O bloco PWM inteiro.
#[derive(Debug, Clone)]
pub struct Pwm {
    pub fatias: [Fatia; 8],
    pub intr: u32,
    pub inte: u32,
    pub intf: u32,
    /// Alguma fatia ligada? (atalho do caminho quente)
    ativo: bool,
}

impl Default for Pwm {
    fn default() -> Self {
        Self::novo()
    }
}

/// Pinos ligados às saídas A e B da fatia `f` (tabela 525 do datasheet).
pub fn pinos_da_fatia(f: usize) -> (u32, u32) {
    let mut a = 1u32 << (2 * f);
    let mut b = 1u32 << (2 * f + 1);
    if f < 7 {
        a |= 1 << (16 + 2 * f);
        b |= 1 << (17 + 2 * f);
    }
    (a, b)
}

impl Pwm {
    pub fn novo() -> Self {
        Pwm {
            fatias: std::array::from_fn(|_| Fatia::nova()),
            intr: 0,
            inte: 0,
            intf: 0,
            ativo: false,
        }
    }

    pub fn irq(&self) -> bool {
        (self.intr & self.inte) | self.intf != 0
    }

    /// Máscaras (nível, OE) da função PWM nos 30 pinos.
    pub fn saidas(&self) -> (u32, u32) {
        let mut nivel = 0;
        let mut oe = 0;
        for (f, s) in self.fatias.iter().enumerate() {
            let (a, b) = pinos_da_fatia(f);
            oe |= a;
            if s.saida_a {
                nivel |= a;
            }
            if s.modo() == ModoDiv::Livre {
                oe |= b;
                if s.saida_b {
                    nivel |= b;
                }
            }
        }
        (nivel & 0x3fff_ffff, oe & 0x3fff_ffff)
    }

    fn entrada_b(f: usize, entradas: u32) -> bool {
        let (_, b) = pinos_da_fatia(f);
        entradas & b != 0
    }

    /// Avança até o ciclo `ate`. `mudou(ciclo, fatia, a, b)` é chamado a cada borda de saída.
    pub fn avancar(
        &mut self,
        ate: u64,
        entradas: u32,
        mut mudou: impl FnMut(u64, usize, bool, bool),
    ) {
        if !self.ativo {
            return;
        }
        for f in 0..8 {
            let b = Self::entrada_b(f, entradas);
            let w = self.fatias[f].avancar(ate, b, |c, a, bb| mudou(c, f, a, bb));
            if w > 0 {
                self.intr |= 1 << f;
                self.fatias[f].dreq_pendente = self.fatias[f].dreq_pendente.saturating_add(w);
            }
        }
    }

    /// Ciclo do próximo fim de período com interrupção habilitada (para acordar o `WFI`).
    pub fn proximo_ciclo_irq(&self, entradas: u32) -> Option<u64> {
        if !self.ativo || self.inte == 0 {
            return None;
        }
        (0..8)
            .filter(|f| self.inte & (1 << f) != 0)
            .filter_map(|f| self.fatias[f].proximo_wrap(Self::entrada_b(f, entradas)))
            .min()
    }

    /// O circuito mudou as entradas: conta bordas no pino B (modos de borda) e liga/desliga
    /// a porta. Devolve `true` se alguma saída mudou.
    pub fn entradas_mudaram(&mut self, agora: u64, antes: u32, depois: u32) -> bool {
        let mut mudou = false;
        for f in 0..8 {
            let (b_ant, b) = (Self::entrada_b(f, antes), Self::entrada_b(f, depois));
            if b_ant == b {
                continue;
            }
            let s = &mut self.fatias[f];
            s.sincronizar(agora, b_ant);
            s.ultimo_b = b;
            if s.csr & CSR_EN == 0 {
                continue;
            }
            let conta = match s.modo() {
                ModoDiv::SubidaB => b,
                ModoDiv::DescidaB => !b,
                _ => false,
            };
            if conta {
                s.bordas16 += 16;
                let d16 = s.div16();
                let n = s.bordas16 / d16;
                s.bordas16 %= d16;
                let w = s.tiques(n, || mudou = true);
                if w > 0 {
                    self.intr |= 1 << f;
                }
            }
        }
        mudou
    }

    pub fn ler(&self, off: u32, agora: u64, entradas: u32) -> u32 {
        if off < 0xa0 {
            let f = (off / 0x14) as usize;
            let s = &self.fatias[f];
            return match off % 0x14 {
                0x00 => s.csr,
                0x04 => s.div,
                0x08 => {
                    let mut c = s.clone();
                    c.sincronizar(agora, Self::entrada_b(f, entradas));
                    c.contador_em(c.q_ref)
                }
                0x0c => s.cc,
                _ => s.top,
            };
        }
        match off {
            0xa0 => self
                .fatias
                .iter()
                .enumerate()
                .fold(0, |m, (i, s)| m | ((s.csr & CSR_EN) << i)),
            0xa4 => self.intr,
            0xa8 => self.inte,
            0xac => self.intf,
            0xb0 => (self.intr & self.inte) | self.intf,
            _ => 0,
        }
    }

    /// Escrita. Devolve `true` se alguma saída mudou na hora.
    pub fn escrever(&mut self, off: u32, v: u32, agora: u64, entradas: u32) -> bool {
        let mut mudou = false;
        if off < 0xa0 {
            let f = (off / 0x14) as usize;
            let b = Self::entrada_b(f, entradas);
            let s = &mut self.fatias[f];
            s.sincronizar(agora, b);
            match off % 0x14 {
                0x00 => {
                    let ligou = v & CSR_EN != 0 && s.csr & CSR_EN == 0;
                    if ligou {
                        s.atualizar_buffers();
                        s.resto16 = 0;
                    }
                    s.csr = v & !(CSR_PH_ADV | CSR_PH_RET) & 0xff;
                    s.ultimo_b = b;
                    if v & CSR_EN != 0 && v & CSR_PH_ADV != 0 {
                        s.tiques(1, || {});
                    }
                    if v & CSR_EN != 0 && v & CSR_PH_RET != 0 {
                        let l = s.periodo();
                        s.q_ref = (s.q_ref + l - 1) % l;
                    }
                }
                0x04 => s.div = v & 0xfff,
                0x08 => {
                    s.q_ref = u64::from(v & 0xffff) % s.periodo();
                    s.resto16 = 0;
                }
                0x0c => {
                    s.cc = v;
                    if s.csr & CSR_EN == 0 {
                        s.cc_ativo = v;
                    }
                }
                _ => {
                    s.top = v & 0xffff;
                    if s.csr & CSR_EN == 0 {
                        s.top_ativo = s.top;
                        s.q_ref %= s.periodo();
                    }
                }
            }
            mudou = s.aplicar_niveis(s.q_ref);
        } else {
            match off {
                0xa0 => {
                    for f in 0..8 {
                        let b = Self::entrada_b(f, entradas);
                        let s = &mut self.fatias[f];
                        s.sincronizar(agora, b);
                        let quer = v & (1 << f) != 0;
                        if quer && s.csr & CSR_EN == 0 {
                            s.atualizar_buffers();
                            s.resto16 = 0;
                        }
                        s.csr = (s.csr & !CSR_EN) | u32::from(quer);
                        mudou |= s.aplicar_niveis(s.q_ref);
                    }
                }
                0xa4 => self.intr &= !(v & 0xff),
                0xa8 => self.inte = v & 0xff,
                0xac => self.intf = v & 0xff,
                _ => {}
            }
        }
        self.ativo = self.fatias.iter().any(|s| s.csr & CSR_EN != 0);
        mudou
    }

    /// Consome um pedido de DMA da fatia `f` (DREQ_PWM_WRAPf).
    pub fn tomar_dreq(&mut self, f: usize) -> bool {
        let s = &mut self.fatias[f];
        if s.dreq_pendente > 0 {
            s.dreq_pendente -= 1;
            true
        } else {
            false
        }
    }
}
