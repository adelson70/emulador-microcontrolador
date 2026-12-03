//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/ppb.ts` e a parte de
//! interrupções de `src/cortex-m0-core.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! NVIC, registradores do SCB e SysTick (o "PPB", barramento privado do núcleo).

/// Números das linhas de interrupção externas do RP2040.
pub mod irq {
    pub const TIMER_0: u8 = 0;
    pub const TIMER_1: u8 = 1;
    pub const TIMER_2: u8 = 2;
    pub const TIMER_3: u8 = 3;
    pub const PWM_WRAP: u8 = 4;
    pub const USBCTRL: u8 = 5;
    pub const XIP: u8 = 6;
    pub const PIO0_IRQ0: u8 = 7;
    pub const PIO0_IRQ1: u8 = 8;
    pub const PIO1_IRQ0: u8 = 9;
    pub const PIO1_IRQ1: u8 = 10;
    pub const DMA_IRQ0: u8 = 11;
    pub const DMA_IRQ1: u8 = 12;
    pub const IO_BANK0: u8 = 13;
    pub const IO_QSPI: u8 = 14;
    pub const SIO_PROC0: u8 = 15;
    pub const SIO_PROC1: u8 = 16;
    pub const CLOCKS: u8 = 17;
    pub const SPI0: u8 = 18;
    pub const SPI1: u8 = 19;
    pub const UART0: u8 = 20;
    pub const UART1: u8 = 21;
    pub const ADC_FIFO: u8 = 22;
    pub const I2C0: u8 = 23;
    pub const I2C1: u8 = 24;
    pub const RTC: u8 = 25;
    /// Última linha ligada a um periférico. As de cima só se levantam por software.
    pub const MAX_HARDWARE: u8 = RTC;
}

pub const EXC_RESET: u32 = 1;
pub const EXC_NMI: u32 = 2;
pub const EXC_HARDFAULT: u32 = 3;
pub const EXC_SVCALL: u32 = 11;
pub const EXC_PENDSV: u32 = 14;
pub const EXC_SYSTICK: u32 = 15;

/// Prioridade mais baixa possível (os níveis do M0+ vão de 0 a 3).
pub const PRIORIDADE_MAIS_BAIXA: i32 = 4;

pub const ICSR: u32 = 0xd04;
const CPUID: u32 = 0xd00;
const VTOR: u32 = 0xd08;
const SHPR2: u32 = 0xd1c;
const SHPR3: u32 = 0xd20;
const SYST_CSR: u32 = 0x010;
const SYST_RVR: u32 = 0x014;
const SYST_CVR: u32 = 0x018;
const SYST_CALIB: u32 = 0x01c;
const NVIC_ISER: u32 = 0x100;
const NVIC_ICER: u32 = 0x180;
const NVIC_ISPR: u32 = 0x200;
const NVIC_ICPR: u32 = 0x280;
const NVIC_IPR0: u32 = 0x400;
const NVIC_IPR7: u32 = 0x41c;

const NMIPENDSET: u32 = 1 << 31;
const PENDSVSET: u32 = 1 << 28;
const PENDSVCLR: u32 = 1 << 27;
const PENDSTSET: u32 = 1 << 26;
const PENDSTCLR: u32 = 1 << 25;
const ISRPENDING: u32 = 1 << 22;

/// SysTick de 24 bits que conta para baixo.
///
/// `CLKSOURCE = 1` conta ciclos de `clk_sys`; `CLKSOURCE = 0` conta microssegundos (o tique de
/// 1 µs do watchdog, que é a referência externa no RP2040).
#[derive(Debug, Clone, Default)]
pub struct SysTick {
    pub contador: u32,
    pub recarga: u32,
    pub habilitado: bool,
    pub interrupcao: bool,
    pub clock_processador: bool,
    pub contou_zero: bool,
    /// Resto (em ps) ainda não convertido em microssegundos, quando conta pela referência.
    resto_ps: u64,
}

impl SysTick {
    pub fn novo() -> Self {
        SysTick {
            contador: 0xff_ffff,
            recarga: 0xff_ffff,
            ..Default::default()
        }
    }

    /// Avança o contador. Devolve `true` se chegou a zero pelo menos uma vez.
    fn avancar(&mut self, ciclos: u64, delta_ps: u64) -> bool {
        if !self.habilitado {
            return false;
        }
        let mut n = if self.clock_processador {
            ciclos
        } else {
            self.resto_ps += delta_ps;
            let us = self.resto_ps / 1_000_000;
            self.resto_ps %= 1_000_000;
            us
        };
        let mut zerou = false;
        while n > 0 {
            if self.contador == 0 {
                // o tique seguinte ao zero recarrega
                self.contador = self.recarga;
                n -= 1;
                if self.recarga == 0 {
                    break;
                }
                continue;
            }
            let c = u64::from(self.contador);
            if n >= c {
                n -= c;
                self.contador = 0;
                zerou = true;
                // períodos completos seguintes: cada um leva `recarga + 1` tiques
                if n > 0 && self.recarga > 0 {
                    let periodo = u64::from(self.recarga) + 1;
                    n %= periodo;
                    if n == 0 {
                        break;
                    }
                }
            } else {
                self.contador -= n as u32;
                n = 0;
            }
        }
        zerou
    }

    /// Tempo (ps) até o próximo zero, dado quanto vale um ciclo de `clk_sys`.
    fn ps_ate_zero(&self, ps_por_ciclo: u64) -> Option<u64> {
        if !self.habilitado || !self.interrupcao {
            return None;
        }
        let tiques = if self.contador == 0 {
            u64::from(self.recarga) + 1
        } else {
            u64::from(self.contador)
        };
        if self.recarga == 0 && self.contador == 0 {
            return None;
        }
        let ps_tique = if self.clock_processador {
            ps_por_ciclo
        } else {
            1_000_000
        };
        Some(tiques * ps_tique)
    }
}

/// Estado de interrupções e exceções do núcleo (NVIC + SCB + SysTick).
#[derive(Debug, Clone)]
pub struct Nvic {
    /// Níveis das linhas de hardware (cada periférico liga/desliga a sua).
    pub linha: u32,
    /// Pendências levantadas por software (`NVIC_ISPR`).
    pub soft: u32,
    pub habilitadas: u32,
    /// Para cada prioridade 0..3, a máscara das interrupções nela.
    pub prioridades: [u32; 4],
    pub nmi_pendente: bool,
    pub pendsv: bool,
    pub svcall: bool,
    pub systick_pendente: bool,
    /// Algo mudou: o núcleo precisa reavaliar as exceções antes da próxima instrução.
    pub atualizado: bool,
    pub vtor: u32,
    pub shpr2: u32,
    pub shpr3: u32,
    /// `SYSCFG.PROC0_NMI_MASK`: linhas que viram NMI.
    pub mascara_nmi: u32,
    pub systick: SysTick,
    /// Cópia do IPSR do núcleo (para `ICSR.VECTACTIVE`).
    pub ipsr: u32,
}

impl Default for Nvic {
    fn default() -> Self {
        Self::novo()
    }
}

impl Nvic {
    pub fn novo() -> Self {
        Nvic {
            linha: 0,
            soft: 0,
            habilitadas: 0,
            prioridades: [0xffff_ffff, 0, 0, 0],
            nmi_pendente: false,
            pendsv: false,
            svcall: false,
            systick_pendente: false,
            atualizado: false,
            vtor: 0,
            shpr2: 0,
            shpr3: 0,
            mascara_nmi: 0,
            systick: SysTick::novo(),
            ipsr: 0,
        }
    }

    pub fn pendentes(&self) -> u32 {
        self.linha | self.soft
    }

    /// Um periférico muda o nível da sua linha de interrupção.
    pub fn definir_linha(&mut self, irq: u8, nivel: bool) {
        let bit = 1u32 << irq;
        if nivel {
            if self.linha & bit == 0 {
                self.linha |= bit;
                if self.mascara_nmi & bit != 0 {
                    self.nmi_pendente = true;
                }
                self.atualizado = true;
            }
        } else {
            self.linha &= !bit;
        }
    }

    pub fn prioridade_pendsv(&self) -> i32 {
        ((self.shpr3 >> 22) & 0x3) as i32
    }
    pub fn prioridade_svcall(&self) -> i32 {
        (self.shpr2 >> 30) as i32
    }
    pub fn prioridade_systick(&self) -> i32 {
        (self.shpr3 >> 30) as i32
    }

    /// Prioridade de execução da exceção `n` (valor menor = mais urgente).
    pub fn prioridade_excecao(&self, n: u32) -> i32 {
        match n {
            EXC_RESET => -3,
            EXC_NMI => -2,
            EXC_HARDFAULT => -1,
            EXC_SVCALL => self.prioridade_svcall(),
            EXC_PENDSV => self.prioridade_pendsv(),
            EXC_SYSTICK => self.prioridade_systick(),
            n if n < 16 => PRIORIDADE_MAIS_BAIXA,
            n => {
                let bit = 1u32 << (n - 16);
                (0..4)
                    .find(|&p| self.prioridades[p] & bit != 0)
                    .map(|p| p as i32)
                    .unwrap_or(PRIORIDADE_MAIS_BAIXA)
            }
        }
    }

    /// Número do vetor pendente de maior prioridade (0 se nada), como no `ICSR.VECTPENDING`.
    pub fn vetor_pendente(&self) -> u32 {
        if self.nmi_pendente {
            return EXC_NMI;
        }
        let pend = self.pendentes();
        for p in 0..4i32 {
            let nivel = pend & self.prioridades[p as usize];
            if self.svcall && p == self.prioridade_svcall() {
                return EXC_SVCALL;
            }
            if self.pendsv && p == self.prioridade_pendsv() {
                return EXC_PENDSV;
            }
            if self.systick_pendente && p == self.prioridade_systick() {
                return EXC_SYSTICK;
            }
            if nivel != 0 {
                return 16 + nivel.trailing_zeros();
            }
        }
        0
    }

    /// Escolhe a exceção a tomar, dada a prioridade de execução atual. Limpa o que for
    /// consumido (pendências de software, PendSV, SysTick, SVCall, NMI).
    pub fn escolher_excecao(&mut self, prioridade_atual: i32) -> Option<u32> {
        if self.nmi_pendente {
            self.nmi_pendente = false;
            return Some(EXC_NMI);
        }
        let conjunto = self.pendentes() & self.habilitadas;
        for p in 0..prioridade_atual.clamp(0, 4) {
            let nivel = conjunto & self.prioridades[p as usize];
            if self.svcall && p == self.prioridade_svcall() {
                self.svcall = false;
                return Some(EXC_SVCALL);
            }
            if self.pendsv && p == self.prioridade_pendsv() {
                self.pendsv = false;
                return Some(EXC_PENDSV);
            }
            if self.systick_pendente && p == self.prioridade_systick() {
                self.systick_pendente = false;
                return Some(EXC_SYSTICK);
            }
            if nivel != 0 {
                let n = nivel.trailing_zeros();
                // pendência de software se consome ao entrar; a de hardware segue o nível
                self.soft &= !(1 << n);
                return Some(16 + n);
            }
        }
        None
    }

    /// Há algo que acorda um `WFI`/`WFE`? (ignora o PRIMASK, como manda o ARM)
    pub fn acorda(&self, prioridade_ativa: i32) -> bool {
        if self.nmi_pendente {
            return true;
        }
        let conjunto = self.pendentes() & self.habilitadas;
        for p in 0..prioridade_ativa.clamp(0, 4) {
            if (self.svcall && p == self.prioridade_svcall())
                || (self.pendsv && p == self.prioridade_pendsv())
                || (self.systick_pendente && p == self.prioridade_systick())
                || conjunto & self.prioridades[p as usize] != 0
            {
                return true;
            }
        }
        false
    }

    /// Avança o SysTick. Devolve o tempo (ps) até o próximo evento do SysTick, se houver.
    pub fn avancar_systick(&mut self, ciclos: u64, delta_ps: u64) {
        if self.systick.avancar(ciclos, delta_ps) {
            self.systick.contou_zero = true;
            if self.systick.interrupcao {
                self.systick_pendente = true;
                self.atualizado = true;
            }
        }
    }

    pub fn ps_ate_systick(&self, ps_por_ciclo: u64) -> Option<u64> {
        self.systick.ps_ate_zero(ps_por_ciclo)
    }

    pub fn ler(&mut self, off: u32, ipsr: u32) -> u32 {
        match off {
            CPUID => 0x410c_c601, // conferido no hardware (rp2040js)
            ICSR => {
                let pend =
                    self.pendentes() != 0 || self.pendsv || self.systick_pendente || self.svcall;
                (if self.nmi_pendente { NMIPENDSET } else { 0 })
                    | (if self.pendsv { PENDSVSET } else { 0 })
                    | (if self.systick_pendente { PENDSTSET } else { 0 })
                    | (if pend { ISRPENDING } else { 0 })
                    | (self.vetor_pendente() << 12)
                    | (ipsr & 0x1ff)
            }
            VTOR => self.vtor,
            NVIC_ISPR | NVIC_ICPR => self.pendentes(),
            NVIC_ISER | NVIC_ICER => self.habilitadas,
            o if (NVIC_IPR0..=NVIC_IPR7).contains(&o) && o % 4 == 0 => {
                let reg = (o - NVIC_IPR0) >> 2;
                let mut r = 0;
                for byte in 0..4 {
                    let n = reg * 4 + byte;
                    for p in 0..4u32 {
                        if self.prioridades[p as usize] & (1 << n) != 0 {
                            r |= p << (8 * byte + 6);
                        }
                    }
                }
                r
            }
            SHPR2 => self.shpr2,
            SHPR3 => self.shpr3,
            SYST_CSR => {
                let r = (if self.systick.contou_zero { 1 << 16 } else { 0 })
                    | (if self.systick.clock_processador {
                        1 << 2
                    } else {
                        0
                    })
                    | (if self.systick.interrupcao { 1 << 1 } else { 0 })
                    | u32::from(self.systick.habilitado);
                self.systick.contou_zero = false;
                r
            }
            SYST_CVR => self.systick.contador,
            SYST_RVR => self.systick.recarga,
            SYST_CALIB => 0x0000_270f,
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, valor: u32) {
        match off {
            ICSR => {
                if valor & NMIPENDSET != 0 {
                    self.nmi_pendente = true;
                    self.atualizado = true;
                }
                if valor & PENDSVSET != 0 {
                    self.pendsv = true;
                    self.atualizado = true;
                }
                if valor & PENDSVCLR != 0 {
                    self.pendsv = false;
                }
                if valor & PENDSTSET != 0 {
                    self.systick_pendente = true;
                    self.atualizado = true;
                }
                if valor & PENDSTCLR != 0 {
                    self.systick_pendente = false;
                }
            }
            VTOR => self.vtor = valor,
            NVIC_ISPR => {
                self.soft |= valor;
                self.atualizado = true;
            }
            NVIC_ICPR => self.soft &= !valor,
            NVIC_ISER => {
                self.habilitadas |= valor;
                self.atualizado = true;
            }
            NVIC_ICER => self.habilitadas &= !valor,
            o if (NVIC_IPR0..=NVIC_IPR7).contains(&o) && o % 4 == 0 => {
                let reg = (o - NVIC_IPR0) >> 2;
                for byte in 0..4 {
                    let n = reg * 4 + byte;
                    let nova = ((valor >> (8 * byte + 6)) & 0x3) as usize;
                    for p in 0..4 {
                        self.prioridades[p] &= !(1 << n);
                    }
                    self.prioridades[nova] |= 1 << n;
                }
                self.atualizado = true;
            }
            SHPR2 => self.shpr2 = valor,
            SHPR3 => self.shpr3 = valor,
            SYST_CSR => {
                self.systick.clock_processador = valor & 4 != 0;
                self.systick.interrupcao = valor & 2 != 0;
                self.systick.habilitado = valor & 1 != 0;
            }
            // escrever em CVR zera o contador e o COUNTFLAG
            SYST_CVR => {
                self.systick.contador = 0;
                self.systick.contou_zero = false;
            }
            SYST_RVR => self.systick.recarga = valor & 0xff_ffff,
            _ => {}
        }
    }
}
