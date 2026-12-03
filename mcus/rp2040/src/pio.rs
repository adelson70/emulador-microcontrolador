//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/pio.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! PIO: dois blocos, cada um com 32 instruções e 4 máquinas de estado. As 9 instruções (JMP,
//! WAIT, IN, OUT, PUSH, PULL, MOV, IRQ, SET), FIFOs de 4 (ou 8 juntando), autopush/autopull,
//! side-set (com e sem bit de habilitação, em pinos ou direções), atraso, EXEC por OUT/MOV e
//! pelo registrador SMx_INSTR, wrap, IRQs e DREQ.
//!
//! Diferenças em relação ao rp2040js: lá as máquinas rodam soltas (1000 passos por `setTimeout`,
//! sem relação com o tempo); aqui cada máquina anda no próprio relógio (`clk_sys` / CLKDIV, com a
//! parte fracionária) e o atraso `[n]` conta ciclos de verdade, então a forma de onda nos pinos
//! sai com o tempo certo (o WS2812 depende disso). Máquina parada esperando FIFO, IRQ ou pino
//! dorme até algo mudar. Os pinos de `count` bits dão a volta no 31 como no hardware. O EXEC
//! por OUT/MOV roda no ciclo seguinte (o rp2040js roda na hora).

use std::collections::VecDeque;

const SHIFTCTRL_AUTOPUSH: u32 = 1 << 16;
const SHIFTCTRL_AUTOPULL: u32 = 1 << 17;
const SHIFTCTRL_IN_DIREITA: u32 = 1 << 18;
const SHIFTCTRL_OUT_DIREITA: u32 = 1 << 19;
const SHIFTCTRL_FJOIN_TX: u32 = 1 << 30;
const SHIFTCTRL_FJOIN_RX: u32 = 1 << 31;
const EXECCTRL_STATUS_SEL: u32 = 1 << 4;
const EXECCTRL_SIDE_PINDIR: u32 = 1 << 29;
const EXECCTRL_SIDE_EN: u32 = 1 << 30;
const EXECCTRL_EXEC_STALLED: u32 = 1 << 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Espera {
    Pino {
        indice: u32,
        polaridade: bool,
    },
    Irq {
        indice: u32,
        polaridade: bool,
    },
    /// PUSH bloqueante (ou autopush) com o RX cheio: guarda o valor.
    RxCheio(u32),
    /// PULL bloqueante com o TX vazio.
    TxVazio,
    /// OUT com autopull e TX vazio: refaz o OUT quando chegar dado.
    Out(u32),
}

#[derive(Debug, Clone)]
pub struct Maquina {
    pub habilitada: bool,
    pub x: u32,
    pub y: u32,
    pub pc: u32,
    isr: u32,
    isr_cont: u32,
    osr: u32,
    osr_cont: u32,
    pub clkdiv: u32,
    pub execctrl: u32,
    pub shiftctrl: u32,
    pub pinctrl: u32,
    pub rx: VecDeque<u32>,
    pub tx: VecDeque<u32>,
    espera: Option<Espera>,
    espera_de_exec: bool,
    atraso_pendente: u32,
    exec_pendente: Option<u32>,
    /// Próximo ciclo da máquina, em ciclos de `clk_sys` × 256.
    prox256: u64,
    /// Esperando algo de fora (FIFO, IRQ, pino): não roda até ser acordada.
    parada: bool,
}

impl Maquina {
    fn nova() -> Self {
        Maquina {
            habilitada: false,
            x: 0,
            y: 0,
            pc: 0,
            isr: 0,
            isr_cont: 0,
            osr: 0,
            osr_cont: 32,
            clkdiv: 1 << 16,
            execctrl: 0x1f << 12,
            shiftctrl: 0b11 << 18,
            pinctrl: 5 << 26,
            rx: VecDeque::new(),
            tx: VecDeque::new(),
            espera: None,
            espera_de_exec: false,
            atraso_pendente: 0,
            exec_pendente: None,
            prox256: 0,
            parada: false,
        }
    }

    /// Divisor em 256 avos (INT 0 vale 65536).
    fn div256(&self) -> u64 {
        let int = u64::from(self.clkdiv >> 16);
        let int = if int == 0 { 65536 } else { int };
        int * 256 + u64::from((self.clkdiv >> 8) & 0xff)
    }
    fn cap_tx(&self) -> usize {
        if self.shiftctrl & SHIFTCTRL_FJOIN_TX != 0 {
            8
        } else if self.shiftctrl & SHIFTCTRL_FJOIN_RX != 0 {
            0
        } else {
            4
        }
    }
    fn cap_rx(&self) -> usize {
        if self.shiftctrl & SHIFTCTRL_FJOIN_RX != 0 {
            8
        } else if self.shiftctrl & SHIFTCTRL_FJOIN_TX != 0 {
            0
        } else {
            4
        }
    }
    pub fn tx_cheio(&self) -> bool {
        self.tx.len() >= self.cap_tx()
    }
    pub fn rx_cheio(&self) -> bool {
        self.rx.len() >= self.cap_rx()
    }
    fn limiar_push(&self) -> u32 {
        match (self.shiftctrl >> 20) & 0x1f {
            0 => 32,
            v => v,
        }
    }
    fn limiar_pull(&self) -> u32 {
        match (self.shiftctrl >> 25) & 0x1f {
            0 => 32,
            v => v,
        }
    }
    fn n_sideset(&self) -> u32 {
        (self.pinctrl >> 29) & 7
    }
    fn n_set(&self) -> u32 {
        (self.pinctrl >> 26) & 7
    }
    fn n_out(&self) -> u32 {
        (self.pinctrl >> 20) & 0x3f
    }
    fn base_in(&self) -> u32 {
        (self.pinctrl >> 15) & 0x1f
    }
    fn base_sideset(&self) -> u32 {
        (self.pinctrl >> 10) & 0x1f
    }
    fn base_set(&self) -> u32 {
        (self.pinctrl >> 5) & 0x1f
    }
    fn base_out(&self) -> u32 {
        self.pinctrl & 0x1f
    }
    fn pino_jmp(&self) -> u32 {
        (self.execctrl >> 24) & 0x1f
    }
    fn wrap_topo(&self) -> u32 {
        (self.execctrl >> 12) & 0x1f
    }
    fn wrap_base(&self) -> u32 {
        (self.execctrl >> 7) & 0x1f
    }
    fn status(&self) -> u32 {
        let n = (self.execctrl & 0xf) as usize;
        let menor = if self.execctrl & EXECCTRL_STATUS_SEL != 0 {
            self.rx.len() < n
        } else {
            self.tx.len() < n
        };
        if menor {
            0xffff_ffff
        } else {
            0
        }
    }
    fn proximo_pc(&mut self) {
        if self.pc == self.wrap_topo() {
            self.pc = self.wrap_base();
        } else {
            self.pc = (self.pc + 1) & 0x1f;
        }
    }
    fn reiniciar(&mut self) {
        self.isr_cont = 0;
        self.osr_cont = 32;
        self.isr = 0;
        self.espera = None;
        self.exec_pendente = None;
        self.parada = false;
        self.execctrl &= !EXECCTRL_EXEC_STALLED;
    }
}

fn indice_irq(irq: u32, sm: usize) -> u32 {
    if irq & 0x10 != 0 {
        (irq & 4) | (((irq & 3) + sm as u32) & 3)
    } else {
        irq & 7
    }
}

/// Resultado de uma instrução.
#[derive(Default)]
struct Efeito {
    pulou: bool,
}

/// Um bloco PIO.
#[derive(Debug, Clone)]
pub struct Pio {
    pub instrucoes: [u32; 32],
    pub maquinas: [Maquina; 4],
    pub irq: u32,
    fdebug: u32,
    input_sync_bypass: u32,
    pub irq0_inte: u32,
    pub irq0_intf: u32,
    pub irq1_inte: u32,
    pub irq1_intf: u32,
    /// Nível e direção que o PIO põe nos 30 pinos (vale onde o FUNCSEL é deste PIO).
    pub pinos: u32,
    pub direcoes: u32,
}

impl Default for Pio {
    fn default() -> Self {
        Self::novo()
    }
}

impl Pio {
    pub fn novo() -> Self {
        Pio {
            instrucoes: [0; 32],
            maquinas: std::array::from_fn(|_| Maquina::nova()),
            irq: 0,
            fdebug: 0,
            input_sync_bypass: 0,
            irq0_inte: 0,
            irq0_intf: 0,
            irq1_inte: 0,
            irq1_intf: 0,
            pinos: 0,
            direcoes: 0,
        }
    }

    pub fn int_raw(&self) -> u32 {
        let mut r = (self.irq & 0xf) << 8;
        for (i, m) in self.maquinas.iter().enumerate() {
            if !m.tx_cheio() {
                r |= 0x10 << i;
            }
            if !m.rx.is_empty() {
                r |= 1 << i;
            }
        }
        r
    }

    /// Linhas IRQ0 e IRQ1 do bloco.
    pub fn irqs(&self) -> (bool, bool) {
        let raw = self.int_raw();
        (
            (raw & self.irq0_inte) | self.irq0_intf != 0,
            (raw & self.irq1_inte) | self.irq1_intf != 0,
        )
    }

    /// DREQ do TX (`rx = false`) ou do RX da máquina `sm`.
    pub fn dreq(&self, sm: usize, rx: bool) -> bool {
        let m = &self.maquinas[sm];
        if rx {
            !m.rx.is_empty()
        } else {
            !m.tx_cheio()
        }
    }

    pub fn ativo(&self) -> bool {
        self.maquinas.iter().any(|m| m.habilitada)
    }

    fn mudar_pinos(&mut self, valor: u32, base: u32, n: u32) {
        for i in 0..n.min(32) {
            let p = (base + i) & 31;
            if p < 30 {
                let b = 1 << p;
                if valor & (1 << i) != 0 {
                    self.pinos |= b;
                } else {
                    self.pinos &= !b;
                }
            }
        }
    }

    fn mudar_direcoes(&mut self, valor: u32, base: u32, n: u32) {
        for i in 0..n.min(32) {
            let p = (base + i) & 31;
            if p < 30 {
                let b = 1 << p;
                if valor & (1 << i) != 0 {
                    self.direcoes |= b;
                } else {
                    self.direcoes &= !b;
                }
            }
        }
    }

    /// Acorda as máquinas paradas (algo mudou: FIFO, IRQ, pinos). `agora256` em ciclos × 256.
    pub fn acordar(&mut self, agora256: u64) {
        for m in &mut self.maquinas {
            if m.parada {
                m.parada = false;
                m.prox256 = m.prox256.max(agora256);
            }
        }
    }

    fn valor_entrada(m: &Maquina, fonte: u32, entradas: u32) -> u32 {
        match fonte {
            0 => entradas.rotate_right(m.base_in()),
            1 => m.x,
            2 => m.y,
            5 => m.status(),
            6 => m.isr,
            7 => m.osr,
            _ => 0,
        }
    }

    fn escrever_out(&mut self, sm: usize, destino: u32, valor: u32, bits: u32, ef: &mut Efeito) {
        let m = &mut self.maquinas[sm];
        match destino {
            0 => {
                let (b, n) = (m.base_out(), m.n_out());
                self.mudar_pinos(valor, b, n);
            }
            1 => m.x = valor,
            2 => m.y = valor,
            4 => {
                let (b, n) = (m.base_out(), m.n_out());
                self.mudar_direcoes(valor, b, n);
            }
            5 => {
                m.pc = valor & 0x1f;
                ef.pulou = true;
            }
            6 => {
                m.isr = valor;
                m.isr_cont = bits;
            }
            7 => m.exec_pendente = Some(valor & 0xffff),
            _ => {}
        }
    }

    fn instrucao_out(&mut self, sm: usize, arg: u32, ef: &mut Efeito) {
        let bits = arg & 0x1f;
        let destino = arg >> 5;
        let m = &mut self.maquinas[sm];
        if bits == 0 {
            let v = m.osr;
            m.osr_cont = 32;
            self.escrever_out(sm, destino, v, 32, ef);
        } else {
            let v = if m.shiftctrl & SHIFTCTRL_OUT_DIREITA != 0 {
                let v = m.osr & ((1u32 << bits) - 1);
                m.osr = m.osr.checked_shr(bits).unwrap_or(0);
                v
            } else {
                let v = m.osr >> (32 - bits);
                m.osr = m.osr.checked_shl(bits).unwrap_or(0);
                v
            };
            m.osr_cont = (m.osr_cont + bits).min(32);
            self.escrever_out(sm, destino, v, bits, ef);
        }
    }

    fn esperar(&mut self, sm: usize, e: Espera) {
        self.maquinas[sm].espera = Some(e);
    }

    /// Executa `op` na máquina `sm`. Devolve o efeito (pulo).
    fn executar(&mut self, sm: usize, op: u32, entradas: u32) -> Efeito {
        let mut ef = Efeito::default();
        let arg = op & 0xff;
        match op >> 13 {
            // JMP
            0 => {
                let m = &mut self.maquinas[sm];
                let cond = match arg >> 5 {
                    0 => true,
                    1 => m.x == 0,
                    2 => {
                        let a = m.x;
                        m.x = m.x.wrapping_sub(1);
                        a != 0
                    }
                    3 => m.y == 0,
                    4 => {
                        let a = m.y;
                        m.y = m.y.wrapping_sub(1);
                        a != 0
                    }
                    5 => m.x != m.y,
                    6 => entradas & (1 << m.pino_jmp()) != 0,
                    _ => m.osr_cont < m.limiar_pull(),
                };
                if cond {
                    m.pc = arg & 0x1f;
                    ef.pulou = true;
                }
            }
            // WAIT
            1 => {
                let polaridade = arg & 0x80 != 0;
                let indice = arg & 0x1f;
                let base_in = self.maquinas[sm].base_in();
                match (arg >> 5) & 3 {
                    0 => self.esperar(sm, Espera::Pino { indice, polaridade }),
                    1 => self.esperar(
                        sm,
                        Espera::Pino {
                            indice: (indice + base_in) & 31,
                            polaridade,
                        },
                    ),
                    2 => self.esperar(
                        sm,
                        Espera::Irq {
                            indice: indice_irq(indice, sm),
                            polaridade,
                        },
                    ),
                    _ => {}
                }
            }
            // IN
            2 => {
                let bits = arg & 0x1f;
                let m = &mut self.maquinas[sm];
                let mut v = Self::valor_entrada(m, arg >> 5, entradas);
                if bits == 0 {
                    m.isr = v;
                    m.isr_cont = 32;
                } else {
                    v &= (1u32 << bits) - 1;
                    if m.shiftctrl & SHIFTCTRL_IN_DIREITA != 0 {
                        m.isr = m.isr.checked_shr(bits).unwrap_or(0) | (v << (32 - bits));
                    } else {
                        m.isr = m.isr.checked_shl(bits).unwrap_or(0) | v;
                    }
                    m.isr_cont = (m.isr_cont + bits).min(32);
                }
                if m.shiftctrl & SHIFTCTRL_AUTOPUSH != 0 && m.isr_cont >= m.limiar_push() {
                    let v = m.isr;
                    m.isr = 0;
                    m.isr_cont = 0;
                    if !m.rx_cheio() {
                        m.rx.push_back(v);
                    } else {
                        self.fdebug |= 1 << sm; // RXSTALL
                        self.esperar(sm, Espera::RxCheio(v));
                    }
                }
            }
            // OUT
            3 => {
                let m = &mut self.maquinas[sm];
                if m.shiftctrl & SHIFTCTRL_AUTOPULL != 0 && m.osr_cont >= m.limiar_pull() {
                    if let Some(v) = m.tx.pop_front() {
                        m.osr = v;
                        m.osr_cont = 0;
                    } else {
                        self.fdebug |= 1 << (24 + sm); // TXSTALL
                        self.esperar(sm, Espera::Out(arg));
                        return ef;
                    }
                }
                self.instrucao_out(sm, arg, &mut ef);
            }
            // PUSH / PULL
            4 => {
                if arg & 0x1f != 0 {
                    return ef;
                }
                let bloqueia = arg & 0x20 != 0;
                let se_cheio_vazio = arg & 0x40 != 0;
                let m = &mut self.maquinas[sm];
                if arg & 0x80 != 0 {
                    // PULL
                    if se_cheio_vazio && m.osr_cont < m.limiar_pull() {
                        return ef;
                    }
                    if let Some(v) = m.tx.pop_front() {
                        m.osr = v;
                        m.osr_cont = 0;
                    } else {
                        self.fdebug |= 1 << (24 + sm);
                        if bloqueia {
                            self.esperar(sm, Espera::TxVazio);
                        } else {
                            m.osr = m.x;
                            m.osr_cont = 0;
                        }
                    }
                } else {
                    // PUSH
                    if se_cheio_vazio && m.isr_cont < m.limiar_push() {
                        return ef;
                    }
                    let v = m.isr;
                    m.isr = 0;
                    m.isr_cont = 0;
                    if !m.rx_cheio() {
                        m.rx.push_back(v);
                    } else {
                        self.fdebug |= 1 << sm;
                        if bloqueia {
                            self.esperar(sm, Espera::RxCheio(v));
                        }
                    }
                }
            }
            // MOV
            5 => {
                let m = &mut self.maquinas[sm];
                let v = Self::valor_entrada(m, arg & 7, entradas);
                let v = match (arg >> 3) & 3 {
                    1 => !v,
                    2 => v.reverse_bits(),
                    _ => v,
                };
                match (arg >> 5) & 7 {
                    0 => {
                        let (b, n) = (m.base_out(), m.n_out());
                        self.mudar_pinos(v, b, n);
                    }
                    1 => m.x = v,
                    2 => m.y = v,
                    4 => m.exec_pendente = Some(v & 0xffff),
                    5 => {
                        m.pc = v & 0x1f;
                        ef.pulou = true;
                    }
                    6 => {
                        m.isr = v;
                        m.isr_cont = 0;
                    }
                    7 => {
                        m.osr = v;
                        m.osr_cont = 0;
                    }
                    _ => {}
                }
            }
            // IRQ
            6 => {
                if arg & 0x80 != 0 {
                    return ef;
                }
                let i = indice_irq(arg & 0x1f, sm);
                if arg & 0x40 != 0 {
                    self.irq &= !(1 << i);
                } else {
                    self.irq |= 1 << i;
                    if arg & 0x20 != 0 {
                        self.esperar(
                            sm,
                            Espera::Irq {
                                indice: i,
                                polaridade: false,
                            },
                        );
                    }
                }
            }
            // SET
            _ => {
                let dado = arg & 0x1f;
                let m = &mut self.maquinas[sm];
                match arg >> 5 {
                    0 => {
                        let (b, n) = (m.base_set(), m.n_set());
                        self.mudar_pinos(dado, b, n);
                    }
                    1 => m.x = dado,
                    2 => m.y = dado,
                    4 => {
                        let (b, n) = (m.base_set(), m.n_set());
                        self.mudar_direcoes(dado, b, n);
                    }
                    _ => {}
                }
            }
        }
        ef
    }

    /// Aplica o side-set de `op` e devolve o atraso.
    fn sideset_e_atraso(&mut self, sm: usize, op: u32) -> u32 {
        let m = &self.maquinas[sm];
        let n = m.n_sideset();
        let campo = (op >> 8) & 0x1f;
        let atraso = campo & ((1 << (5 - n)) - 1);
        let com_en = m.execctrl & EXECCTRL_SIDE_EN != 0;
        if n > 0 && (!com_en || campo & 0x10 != 0) {
            let valor = campo >> (5 - n);
            let bits = if com_en { n - 1 } else { n };
            let base = m.base_sideset();
            if m.execctrl & EXECCTRL_SIDE_PINDIR != 0 {
                self.mudar_direcoes(valor, base, bits);
            } else {
                self.mudar_pinos(valor, base, bits);
            }
        }
        atraso
    }

    /// Confere se a espera acabou. Devolve `true` se acabou (e faz o que faltava).
    fn resolver_espera(&mut self, sm: usize, entradas: u32) -> bool {
        let Some(e) = self.maquinas[sm].espera else {
            return true;
        };
        let pronto = match e {
            Espera::Irq { indice, polaridade } => {
                let v = self.irq & (1 << indice) != 0;
                if v == polaridade {
                    if v {
                        self.irq &= !(1 << indice);
                    }
                    true
                } else {
                    false
                }
            }
            Espera::Pino { indice, polaridade } => (entradas & (1 << indice) != 0) == polaridade,
            Espera::RxCheio(v) => {
                let m = &mut self.maquinas[sm];
                if !m.rx_cheio() {
                    m.rx.push_back(v);
                    true
                } else {
                    false
                }
            }
            Espera::TxVazio => {
                let m = &mut self.maquinas[sm];
                if let Some(v) = m.tx.pop_front() {
                    m.osr = v;
                    m.osr_cont = 0;
                    true
                } else {
                    false
                }
            }
            Espera::Out(arg) => {
                let m = &mut self.maquinas[sm];
                if let Some(v) = m.tx.pop_front() {
                    m.osr = v;
                    m.osr_cont = 0;
                    let mut ef = Efeito::default();
                    self.instrucao_out(sm, arg, &mut ef);
                    if ef.pulou {
                        self.maquinas[sm].espera = None;
                        self.maquinas[sm].execctrl &= !EXECCTRL_EXEC_STALLED;
                        // o OUT PC já mudou o pc: não avança
                        self.maquinas[sm].espera_de_exec = true;
                    }
                    true
                } else {
                    false
                }
            }
        };
        if pronto {
            let m = &mut self.maquinas[sm];
            m.espera = None;
            m.execctrl &= !EXECCTRL_EXEC_STALLED;
            if !std::mem::take(&mut m.espera_de_exec) {
                m.proximo_pc();
            }
        }
        pronto
    }

    /// Um passo da máquina `sm`. Devolve os ciclos da máquina gastos.
    fn passo(&mut self, sm: usize, entradas: u32) -> u64 {
        if self.maquinas[sm].espera.is_some() {
            if self.resolver_espera(sm, entradas) {
                let a = std::mem::take(&mut self.maquinas[sm].atraso_pendente);
                return 1 + u64::from(a);
            }
            self.maquinas[sm].parada = true;
            return 1;
        }
        let (op, de_exec) = match self.maquinas[sm].exec_pendente.take() {
            Some(o) => (o, true),
            None => (self.instrucoes[self.maquinas[sm].pc as usize], false),
        };
        let ef = self.executar(sm, op, entradas);
        let atraso = self.sideset_e_atraso(sm, op);
        let m = &mut self.maquinas[sm];
        if m.espera.is_some() {
            m.atraso_pendente = atraso;
            m.espera_de_exec = de_exec || ef.pulou;
            return 1;
        }
        if !ef.pulou && !de_exec {
            m.proximo_pc();
        }
        if m.exec_pendente.is_some() {
            // o atraso de um OUT/MOV EXEC é ignorado
            return 1;
        }
        1 + u64::from(atraso)
    }

    /// Roda as máquinas até o ciclo `ate` de `clk_sys`. `mudou(ciclo)` é chamado quando os
    /// pinos (nível ou direção) mudam.
    pub fn avancar(&mut self, ate: u64, entradas: u32, mut mudou: impl FnMut(u64, u32, u32)) {
        let ate256 = ate.saturating_mul(256);
        loop {
            let mut escolhida = None;
            let mut menor = u64::MAX;
            for (i, m) in self.maquinas.iter().enumerate() {
                if m.habilitada && !m.parada && m.prox256 <= ate256 && m.prox256 < menor {
                    menor = m.prox256;
                    escolhida = Some(i);
                }
            }
            let Some(i) = escolhida else { break };
            let (p0, d0, irq0) = (self.pinos, self.direcoes, self.irq);
            let ciclos = self.passo(i, entradas);
            let div = self.maquinas[i].div256();
            self.maquinas[i].prox256 = menor + ciclos * div;
            if self.irq != irq0 {
                self.acordar(menor);
            }
            if self.pinos != p0 || self.direcoes != d0 {
                mudou(menor / 256, self.pinos, self.direcoes);
            }
        }
        // máquinas desligadas ou paradas não ficam para trás
        for m in &mut self.maquinas {
            if !m.habilitada || m.parada {
                m.prox256 = m.prox256.max(ate256);
            }
        }
    }

    pub fn ler(&mut self, off: u32) -> u32 {
        if (0xc8..=0x124).contains(&off) {
            let sm = ((off - 0xc8) / 0x18) as usize;
            let m = &self.maquinas[sm];
            return match (off - 0xc8) % 0x18 {
                0x00 => m.clkdiv,
                0x04 => m.execctrl,
                0x08 => m.shiftctrl,
                0x0c => m.pc,
                0x10 => self.instrucoes[m.pc as usize],
                _ => m.pinctrl,
            };
        }
        match off {
            0x000 => self
                .maquinas
                .iter()
                .enumerate()
                .fold(0, |r, (i, m)| r | (u32::from(m.habilitada) << i)),
            0x004 => {
                let mut r = 0;
                for (i, m) in self.maquinas.iter().enumerate() {
                    r |= u32::from(m.tx.is_empty()) << (24 + i);
                    r |= u32::from(m.tx_cheio()) << (16 + i);
                    r |= u32::from(m.rx.is_empty()) << (8 + i);
                    r |= u32::from(m.rx_cheio()) << i;
                }
                r
            }
            0x008 => self.fdebug,
            0x00c => self.maquinas.iter().enumerate().fold(0, |r, (i, m)| {
                r | ((m.tx.len() as u32 & 0xf) << (8 * i))
                    | ((m.rx.len() as u32 & 0xf) << (8 * i + 4))
            }),
            0x020..=0x02c => {
                let sm = ((off - 0x20) / 4) as usize;
                match self.maquinas[sm].rx.pop_front() {
                    Some(v) => v,
                    None => {
                        self.fdebug |= 1 << (8 + sm); // RXUNDER
                        0
                    }
                }
            }
            0x030 => self.irq,
            0x038 => self.input_sync_bypass,
            0x03c => self.pinos,
            0x040 => self.direcoes,
            0x044 => 0x0020_0404, // 32 instruções, 4 máquinas, FIFO de 4
            0x128 => self.int_raw(),
            0x12c => self.irq0_inte,
            0x130 => self.irq0_intf,
            0x134 => (self.int_raw() & self.irq0_inte) | self.irq0_intf,
            0x138 => self.irq1_inte,
            0x13c => self.irq1_intf,
            0x140 => (self.int_raw() & self.irq1_inte) | self.irq1_intf,
            _ => 0,
        }
    }

    /// Escrita. `bruto` é o valor antes do apelido atômico (para os bits W1C).
    pub fn escrever(&mut self, off: u32, v: u32, bruto: u32, agora: u64, entradas: u32) {
        let agora256 = agora * 256;
        if (0x48..=0xc4).contains(&off) {
            self.instrucoes[((off - 0x48) >> 2) as usize] = v & 0xffff;
            return;
        }
        if (0xc8..=0x124).contains(&off) {
            let sm = ((off - 0xc8) / 0x18) as usize;
            match (off - 0xc8) % 0x18 {
                0x00 => self.maquinas[sm].clkdiv = v & 0xffff_ff00,
                0x04 => {
                    let m = &mut self.maquinas[sm];
                    m.execctrl = (v & 0x7fff_ffff) | (m.execctrl & EXECCTRL_EXEC_STALLED);
                }
                0x08 => self.maquinas[sm].shiftctrl = v,
                0x0c => {}
                0x10 => {
                    // executa já, fora do fluxo do programa
                    let op = v & 0xffff;
                    let ef = self.executar(sm, op, entradas);
                    self.sideset_e_atraso(sm, op);
                    let m = &mut self.maquinas[sm];
                    if m.espera.is_some() {
                        m.execctrl |= EXECCTRL_EXEC_STALLED;
                        m.espera_de_exec = true;
                        m.parada = false;
                        m.prox256 = m.prox256.max(agora256);
                    }
                    let _ = ef;
                }
                _ => self.maquinas[sm].pinctrl = v,
            }
            return;
        }
        match off {
            0x000 => {
                for i in 0..4 {
                    let m = &mut self.maquinas[i];
                    let liga = v & (1 << i) != 0;
                    if liga && !m.habilitada {
                        m.prox256 = agora256;
                        m.parada = false;
                    }
                    m.habilitada = liga;
                    if v & (1 << (4 + i)) != 0 {
                        m.reiniciar();
                    }
                    if v & (1 << (8 + i)) != 0 {
                        m.prox256 = agora256;
                    }
                }
            }
            0x008 => self.fdebug &= !bruto,
            0x010..=0x01c => {
                let sm = ((off - 0x10) / 4) as usize;
                let m = &mut self.maquinas[sm];
                if m.tx_cheio() {
                    self.fdebug |= 1 << (16 + sm); // TXOVER
                } else {
                    m.tx.push_back(v);
                }
                self.acordar(agora256);
            }
            0x030 => {
                self.irq &= !(bruto & 0xff);
                self.acordar(agora256);
            }
            0x034 => {
                self.irq |= v & 0xff;
                self.acordar(agora256);
            }
            0x038 => self.input_sync_bypass = v,
            0x12c => self.irq0_inte = v & 0xfff,
            0x130 => self.irq0_intf = v & 0xfff,
            0x138 => self.irq1_inte = v & 0xfff,
            0x13c => self.irq1_intf = v & 0xfff,
            _ => {}
        }
    }

    /// Leitura do RX pelo DMA ou pela CPU já acorda quem esperava espaço.
    pub fn depois_de_ler_rx(&mut self, agora: u64) {
        self.acordar(agora * 256);
    }
}
