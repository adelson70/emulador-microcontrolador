//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): mapa de memória e despacho de periféricos de
//! `src/rp2040.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! Barramento: memória (bootrom, flash XIP, SRAM) e periféricos. Também guarda a hora do
//! simulador, que avança com os ciclos do núcleo.

use crate::gpio::{EventoPino, Gpio};
use crate::nvic::{irq, Nvic};
use crate::relogios::{Clocks, Pll, Xosc};
use crate::sio::Sio;
use crate::sistema::{bit_reset, ler_rosc, MotivoReset, Psm, Resets, Ssi, Watchdog};
use crate::timer::Timer;
use crate::uart::Uart;
use std::collections::BTreeSet;

pub const BOOTROM_TAMANHO: usize = 16 * 1024;
pub const FLASH_INICIO: u32 = 0x1000_0000;
pub const FLASH_TAMANHO: usize = 16 * 1024 * 1024;
pub const SRAM_INICIO: u32 = 0x2000_0000;
pub const SRAM_TAMANHO: usize = 264 * 1024;
pub const APB_INICIO: u32 = 0x4000_0000;
pub const DPRAM_INICIO: u32 = 0x5010_0000;
pub const SIO_INICIO: u32 = 0xd000_0000;

const PS_POR_SEGUNDO: u64 = 1_000_000_000_000;

/// Resultado de rodar o simulador por um tempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoParada {
    /// Instrução `BKPT #imm`.
    Breakpoint(u8),
    /// Falha dentro do tratador de HardFault (o núcleo trava).
    Lockup,
}

#[derive(Debug, Clone)]
pub struct Barramento {
    pub bootrom: Vec<u8>,
    pub bootrom_carregada: bool,
    pub flash: Vec<u8>,
    pub sram: Vec<u8>,
    dpram: Vec<u8>,

    pub nvic: Nvic,
    pub sio: Sio,
    pub gpio: Gpio,
    pub uart: [Uart; 2],
    pub timer: Timer,
    pub xosc: Xosc,
    pub pll_sys: Pll,
    pub pll_usb: Pll,
    pub clocks: Clocks,
    resets: Resets,
    psm: Psm,
    pub watchdog: Watchdog,
    ssi: Ssi,
    syscfg: [u32; 8],

    /// Hora do simulador em picossegundos.
    pub tempo_ps: u64,
    resto_ps: u64,
    pub ciclos_total: u64,
    pub clk_sys: u32,
    pub clk_peri: u32,
    ps_ciclo_exato: Option<u64>,

    pub eventos_pino: Vec<EventoPino>,
    /// Ciclos extras a cobrar da instrução em curso (divisor do SIO).
    pub ciclos_extra: u32,
    /// Acessos a endereços sem nada mapeado.
    pub acessos_invalidos: u64,
    /// Blocos de periféricos ainda não implementados que o firmware tocou (endereço base).
    pub blocos_ignorados: BTreeSet<u32>,
    pub pedido_reset: Option<MotivoReset>,
}

impl Default for Barramento {
    fn default() -> Self {
        Self::novo()
    }
}

impl Barramento {
    pub fn novo() -> Self {
        let mut b = Barramento {
            bootrom: vec![0; BOOTROM_TAMANHO],
            bootrom_carregada: false,
            flash: vec![0xff; FLASH_TAMANHO],
            sram: vec![0; SRAM_TAMANHO],
            dpram: vec![0; 4096],
            nvic: Nvic::novo(),
            sio: Sio::novo(),
            gpio: Gpio::novo(),
            uart: [Uart::nova(), Uart::nova()],
            timer: Timer::novo(),
            xosc: Xosc::default(),
            pll_sys: Pll::default(),
            pll_usb: Pll::default(),
            clocks: Clocks::default(),
            resets: Resets::default(),
            psm: Psm::default(),
            watchdog: Watchdog::default(),
            ssi: Ssi::default(),
            syscfg: [0; 8],
            tempo_ps: 0,
            resto_ps: 0,
            ciclos_total: 0,
            clk_sys: 125_000_000,
            clk_peri: 125_000_000,
            ps_ciclo_exato: None,
            eventos_pino: Vec::new(),
            ciclos_extra: 0,
            acessos_invalidos: 0,
            blocos_ignorados: BTreeSet::new(),
            pedido_reset: None,
        };
        b.recalcular_ps_ciclo();
        b
    }

    /// Volta periféricos e hora ao estado de reset. Memória (flash, SRAM) e scratch do
    /// watchdog ficam como estão se `preservar_ram` (reset por watchdog).
    pub fn reiniciar_perifericos(&mut self, preservar_scratch: bool) {
        let scratch = self.watchdog.scratch;
        let motivo = self.watchdog.motivo;
        self.nvic = Nvic::novo();
        self.sio = Sio::novo();
        self.gpio = Gpio::novo();
        self.uart = [Uart::nova(), Uart::nova()];
        self.timer = Timer::novo();
        self.xosc = Xosc::default();
        self.pll_sys = Pll::default();
        self.pll_usb = Pll::default();
        self.clocks = Clocks::default();
        self.resets = Resets::default();
        self.psm = Psm::default();
        self.watchdog = Watchdog::default();
        if preservar_scratch {
            // o motivo do reset também sobrevive: é como o firmware descobre que foi o watchdog
            self.watchdog.scratch = scratch;
            self.watchdog.motivo = motivo;
        }
        self.ssi = Ssi::default();
        self.syscfg = [0; 8];
        self.tempo_ps = 0;
        self.resto_ps = 0;
        self.ciclos_total = 0;
        self.clk_sys = 125_000_000;
        self.clk_peri = 125_000_000;
        self.recalcular_ps_ciclo();
        self.eventos_pino.clear();
        self.ciclos_extra = 0;
        self.pedido_reset = None;
    }

    // ------------------------------------------------------------------ tempo

    fn recalcular_ps_ciclo(&mut self) {
        let clk = u64::from(self.clk_sys.max(1));
        self.ps_ciclo_exato = if PS_POR_SEGUNDO.is_multiple_of(clk) {
            Some(PS_POR_SEGUNDO / clk)
        } else {
            None
        };
    }

    /// Duração de um ciclo de `clk_sys`, em ps (arredondada para baixo).
    pub fn ps_por_ciclo(&self) -> u64 {
        PS_POR_SEGUNDO / u64::from(self.clk_sys.max(1))
    }

    /// Avança a hora e os periféricos que dependem dela. Devolve os ps decorridos.
    pub fn avancar_ciclos(&mut self, ciclos: u64) -> u64 {
        let delta = match self.ps_ciclo_exato {
            Some(p) => ciclos * p,
            None => {
                let clk = u64::from(self.clk_sys.max(1));
                let num = ciclos * PS_POR_SEGUNDO + self.resto_ps;
                self.resto_ps = num % clk;
                num / clk
            }
        };
        self.ciclos_total += ciclos;
        self.tempo_ps += delta;
        self.apos_avanco(ciclos, delta);
        delta
    }

    /// Avança até o instante `ate_ps` sem executar instruções (núcleo dormindo).
    pub fn avancar_ate(&mut self, ate_ps: u64) {
        if ate_ps <= self.tempo_ps {
            return;
        }
        let delta = ate_ps - self.tempo_ps;
        let ciclos = delta / self.ps_por_ciclo().max(1);
        self.ciclos_total += ciclos;
        self.tempo_ps = ate_ps;
        self.apos_avanco(ciclos, delta);
    }

    fn apos_avanco(&mut self, ciclos: u64, delta_ps: u64) {
        self.nvic.avancar_systick(ciclos, delta_ps);
        let antes = self.timer.status_int();
        self.timer.avancar(self.tempo_ps);
        if self.timer.status_int() != antes {
            self.atualizar_irqs();
        }
        if let Some(m) = self.watchdog.avancar(self.tempo_ps) {
            self.pedido_reset = Some(m);
        }
    }

    /// Próximo instante (ps) em que algo acontece sozinho: alarme, SysTick, watchdog.
    pub fn proximo_evento_ps(&self) -> Option<u64> {
        let candidatos = [
            self.timer.proximo_ps(),
            self.nvic
                .ps_ate_systick(self.ps_por_ciclo())
                .map(|d| self.tempo_ps + d),
            self.watchdog.proximo_ps(),
        ];
        candidatos.into_iter().flatten().min()
    }

    fn atualizar_relogios(&mut self) {
        let sys = self.clocks.freq_sys(&self.pll_sys, &self.pll_usb);
        // 0 = fonte não modelada: mantém o último valor
        if sys >= 1.0 && sys as u32 != self.clk_sys {
            self.clk_sys = sys as u32;
            self.resto_ps = 0;
            self.recalcular_ps_ciclo();
        }
        let peri = self.clocks.freq_peri(&self.pll_sys, &self.pll_usb);
        if peri >= 1.0 {
            self.clk_peri = peri as u32;
        }
    }

    // ------------------------------------------------------------ interrupções

    pub fn atualizar_irqs(&mut self) {
        for i in 0..4 {
            let v = self.timer.irq(i);
            self.nvic.definir_linha(irq::TIMER_0 + i as u8, v);
        }
        let u0 = self.uart[0].irq();
        let u1 = self.uart[1].irq();
        self.nvic.definir_linha(irq::UART0, u0);
        self.nvic.definir_linha(irq::UART1, u1);
        let io = self.gpio.irq_io();
        self.nvic.definir_linha(irq::IO_BANK0, io);
    }

    // ------------------------------------------------------------------ pinos

    fn verificar_pinos(&mut self, mascara: u32) {
        let (saida, oe) = (self.sio.gpio_saida, self.sio.gpio_oe);
        for i in 0..30usize {
            if mascara & (1 << i) != 0 {
                if let Some(estado) = self.gpio.pinos[i].mudou(saida, oe) {
                    self.eventos_pino.push(EventoPino {
                        pino: i as u8,
                        estado,
                        tempo_ps: self.tempo_ps,
                    });
                }
            }
        }
    }

    /// O circuito aplica um nível lógico no pino `pino` (0 a 29).
    pub fn definir_entrada_gpio(&mut self, pino: usize, valor: bool) {
        if let Some(p) = self.gpio.pinos.get_mut(pino) {
            p.definir_entrada(valor);
            self.atualizar_irqs();
        }
    }

    // ----------------------------------------------------------------- leitura

    fn flash_ler32(&self, a: u32) -> u32 {
        let o = (a & 0x00ff_ffff) as usize;
        u32::from_le_bytes([
            self.flash[o],
            self.flash[o + 1],
            self.flash[o + 2],
            self.flash[o + 3],
        ])
    }

    pub fn ler32(&mut self, a: u32) -> u32 {
        match a >> 28 {
            0 => {
                if (a as usize) + 3 < BOOTROM_TAMANHO {
                    let o = a as usize;
                    u32::from_le_bytes([
                        self.bootrom[o],
                        self.bootrom[o + 1],
                        self.bootrom[o + 2],
                        self.bootrom[o + 3],
                    ])
                } else {
                    self.invalido()
                }
            }
            1 => match (a >> 24) & 0xf {
                0..=3 => self.flash_ler32(a),
                // controle do XIP e SRAM do cache: não modelados
                4 | 5 => 0,
                8 => self.ssi.ler(a & 0xfff),
                _ => self.invalido(),
            },
            2 => {
                let o = a.wrapping_sub(SRAM_INICIO) as usize;
                if o + 3 < SRAM_TAMANHO {
                    u32::from_le_bytes([
                        self.sram[o],
                        self.sram[o + 1],
                        self.sram[o + 2],
                        self.sram[o + 3],
                    ])
                } else {
                    self.invalido()
                }
            }
            4 => {
                if a < 0x4008_0000 {
                    self.ler_apb((a - APB_INICIO) >> 14, a & 0xfff)
                } else {
                    self.invalido()
                }
            }
            5 => {
                if (DPRAM_INICIO..DPRAM_INICIO + 0x1000).contains(&a) {
                    let o = (a - DPRAM_INICIO) as usize;
                    u32::from_le_bytes([
                        self.dpram[o],
                        self.dpram[o + 1],
                        self.dpram[o + 2],
                        self.dpram[o + 3],
                    ])
                } else {
                    self.ignorado(a)
                }
            }
            0xd => {
                let g = self.gpio.valores_entrada();
                let q = self.gpio.valores_entrada_qspi();
                let v = self.sio.ler(a & 0xfff, g, q);
                self.cobrar_extra();
                v
            }
            0xe => {
                if a >> 12 == 0xe000e {
                    let ipsr = self.nvic.ipsr;
                    self.nvic.ler(a & 0xfff, ipsr)
                } else {
                    self.invalido()
                }
            }
            _ => self.invalido(),
        }
    }

    pub fn ler16(&mut self, a: u32) -> u32 {
        if (FLASH_INICIO..FLASH_INICIO + 0x0400_0000).contains(&a) {
            let o = (a & 0x00ff_ffff) as usize;
            return u32::from(u16::from_le_bytes([self.flash[o], self.flash[o + 1]]));
        }
        let so = a.wrapping_sub(SRAM_INICIO) as usize;
        if so + 1 < SRAM_TAMANHO {
            return u32::from(u16::from_le_bytes([self.sram[so], self.sram[so + 1]]));
        }
        let v = self.ler32(a & !3);
        if a & 2 != 0 {
            v >> 16
        } else {
            v & 0xffff
        }
    }

    pub fn ler8(&mut self, a: u32) -> u32 {
        if (FLASH_INICIO..FLASH_INICIO + 0x0400_0000).contains(&a) {
            return u32::from(self.flash[(a & 0x00ff_ffff) as usize]);
        }
        let so = a.wrapping_sub(SRAM_INICIO) as usize;
        if so < SRAM_TAMANHO {
            return u32::from(self.sram[so]);
        }
        (self.ler32(a & !3) >> ((a & 3) * 8)) & 0xff
    }

    fn invalido(&mut self) -> u32 {
        self.acessos_invalidos += 1;
        0xffff_ffff
    }

    fn ignorado(&mut self, a: u32) -> u32 {
        self.blocos_ignorados.insert(a & !0x3fff);
        0
    }

    fn cobrar_extra(&mut self) {
        self.ciclos_extra += self.sio.ciclos_extra;
        self.sio.ciclos_extra = 0;
    }

    fn ler_apb(&mut self, bloco: u32, off: u32) -> u32 {
        let t = self.tempo_ps;
        match bloco {
            0x00 => match off {
                0 => 0x1000_2927,
                4 => 2,
                0x40 => 0xe0c9_12e8,
                _ => 0,
            },
            0x01 => {
                if off < 0x20 {
                    self.syscfg[(off >> 2) as usize]
                } else {
                    0
                }
            }
            0x02 => self.clocks.ler(off),
            0x03 => self.resets.ler(off),
            0x04 => self.psm.ler(off),
            0x05 => self.gpio.ler_io(off, self.sio.gpio_saida, self.sio.gpio_oe),
            0x06 => 0,
            0x07 => self.gpio.ler_pads(off, false),
            0x08 => self.gpio.ler_pads(off, true),
            0x09 => self.xosc.ler(off),
            0x0a => self.pll_sys.ler(off),
            0x0b => self.pll_usb.ler(off),
            0x0c => {
                // BUS_PRIORITY_ACK sempre pronto
                if off == 4 {
                    1
                } else {
                    0
                }
            }
            0x0d => {
                let v = self.uart[0].ler(off);
                self.atualizar_irqs();
                v
            }
            0x0e => {
                let v = self.uart[1].ler(off);
                self.atualizar_irqs();
                v
            }
            0x15 => self.timer.ler(off, t),
            0x16 => self.watchdog.ler(off, t),
            0x18 => ler_rosc(off),
            0x19 | 0x1b => {
                // TBMAN.PLATFORM: ASIC
                if bloco == 0x1b && off == 0 {
                    1
                } else {
                    0
                }
            }
            _ => self.ignorado(APB_INICIO + (bloco << 14)),
        }
    }

    // ---------------------------------------------------------------- escrita

    pub fn escrever32(&mut self, a: u32, v: u32) {
        match a >> 28 {
            1 => {
                if (a >> 24) & 0xf == 8 {
                    self.ssi.escrever(a & 0xfff, v);
                }
                // escrita no flash XIP é ignorada
            }
            2 => {
                let o = a.wrapping_sub(SRAM_INICIO) as usize;
                if o + 3 < SRAM_TAMANHO {
                    self.sram[o..o + 4].copy_from_slice(&v.to_le_bytes());
                } else {
                    self.acessos_invalidos += 1;
                }
            }
            4 => {
                if a < 0x4008_0000 {
                    let tipo = (a >> 12) & 3;
                    self.escrever_apb((a - APB_INICIO) >> 14, a & 0xfff, v, tipo);
                } else {
                    self.acessos_invalidos += 1;
                }
            }
            5 => {
                if (DPRAM_INICIO..DPRAM_INICIO + 0x1000).contains(&a) {
                    let o = (a - DPRAM_INICIO) as usize;
                    self.dpram[o..o + 4].copy_from_slice(&v.to_le_bytes());
                } else {
                    self.ignorado(a);
                }
            }
            0xd => {
                let mascara = self.sio.escrever(a & 0xfff, v);
                self.cobrar_extra();
                if mascara != 0 {
                    self.verificar_pinos(mascara);
                }
            }
            0xe => {
                if a >> 12 == 0xe000e {
                    self.nvic.escrever(a & 0xfff, v);
                } else {
                    self.acessos_invalidos += 1;
                }
            }
            _ => self.acessos_invalidos += 1,
        }
    }

    pub fn escrever16(&mut self, a: u32, v: u32) {
        let o = a.wrapping_sub(SRAM_INICIO) as usize;
        if o + 1 < SRAM_TAMANHO {
            self.sram[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
            return;
        }
        match a >> 28 {
            4 | 5 | 0xd => {
                if self.escrita_em_ram_dpram(a, &(v as u16).to_le_bytes()) {
                    return;
                }
                let rep = (v & 0xffff) | ((v & 0xffff) << 16);
                self.escrever32(a & !3, rep);
            }
            _ => self.mesclar(a, v, 2),
        }
    }

    pub fn escrever8(&mut self, a: u32, v: u32) {
        let o = a.wrapping_sub(SRAM_INICIO) as usize;
        if o < SRAM_TAMANHO {
            self.sram[o] = v as u8;
            return;
        }
        match a >> 28 {
            4 | 5 | 0xd => {
                if self.escrita_em_ram_dpram(a, &[v as u8]) {
                    return;
                }
                // o barramento APB repete o byte nas 4 faixas
                let rep = (v & 0xff) * 0x0101_0101;
                self.escrever32(a & !3, rep);
            }
            _ => self.mesclar(a, v, 1),
        }
    }

    fn escrita_em_ram_dpram(&mut self, a: u32, dados: &[u8]) -> bool {
        if (DPRAM_INICIO..DPRAM_INICIO + 0x1000).contains(&a) {
            let o = (a - DPRAM_INICIO) as usize;
            self.dpram[o..o + dados.len()].copy_from_slice(dados);
            true
        } else {
            false
        }
    }

    /// Escrita estreita por leitura-modifica-escrita (usada no PPB).
    fn mesclar(&mut self, a: u32, v: u32, bytes: u32) {
        let alinhado = a & !3;
        let desloc = (a & 3) * 8;
        let mascara = if bytes == 1 { 0xffu32 } else { 0xffff } << desloc;
        let atual = self.ler32(alinhado);
        self.escrever32(alinhado, (atual & !mascara) | ((v << desloc) & mascara));
    }

    fn escrever_apb(&mut self, bloco: u32, off: u32, valor: u32, tipo: u32) {
        let bruto = valor;
        let valor = if tipo == 0 {
            valor
        } else {
            let atual = self.ler_apb(bloco, off);
            match tipo {
                1 => atual ^ valor,
                2 => atual | valor,
                _ => atual & !valor,
            }
        };
        let t = self.tempo_ps;
        match bloco {
            0x01 => {
                if off < 0x20 {
                    self.syscfg[(off >> 2) as usize] = valor;
                    if off == 0 {
                        self.nvic.mascara_nmi = valor;
                    }
                }
            }
            0x02 => {
                self.clocks.escrever(off, valor);
                self.atualizar_relogios();
            }
            0x03 => {
                let subiu = self.resets.escrever(off, valor);
                if subiu != 0 {
                    self.aplicar_resets(subiu);
                }
            }
            0x04 => self.psm.escrever(off, valor),
            0x05 => {
                self.gpio.escrever_io(off, valor, bruto);
                if off <= 0xec {
                    self.verificar_pinos(1 << (off >> 3));
                }
                self.atualizar_irqs();
            }
            0x07 => {
                if let Some(i) = self.gpio.escrever_pads(off, valor, false) {
                    if i < 30 {
                        self.verificar_pinos(1 << i);
                    }
                    self.atualizar_irqs();
                }
            }
            0x08 => {
                self.gpio.escrever_pads(off, valor, true);
            }
            0x09 => self.xosc.escrever(off, valor),
            0x0a => {
                self.pll_sys.escrever(off, valor);
                self.atualizar_relogios();
            }
            0x0b => {
                self.pll_usb.escrever(off, valor);
                self.atualizar_relogios();
            }
            0x0d => {
                self.uart[0].escrever(off, valor, bruto);
                self.atualizar_irqs();
            }
            0x0e => {
                self.uart[1].escrever(off, valor, bruto);
                self.atualizar_irqs();
            }
            0x15 => {
                self.timer.escrever(off, valor, bruto, t);
                self.atualizar_irqs();
            }
            0x16 => {
                if let Some(m) = self.watchdog.escrever(off, valor, t) {
                    self.pedido_reset = Some(m);
                }
            }
            // ROSC, VREG, TBMAN, BUSCTRL e IO_QSPI: escrita aceita e descartada
            0x00 | 0x06 | 0x0c | 0x18 | 0x19 | 0x1b => {}
            _ => {
                self.ignorado(APB_INICIO + (bloco << 14));
            }
        }
    }

    /// Blocos que entraram em reset voltam ao estado inicial.
    fn aplicar_resets(&mut self, bits: u32) {
        if bits & bit_reset::IO_BANK0 != 0 {
            for p in &mut self.gpio.pinos {
                p.reiniciar_io();
            }
            self.verificar_pinos(0x3fff_ffff);
            self.atualizar_irqs();
        }
        if bits & bit_reset::PADS_BANK0 != 0 {
            for p in &mut self.gpio.pinos {
                p.reiniciar_pad();
            }
            self.verificar_pinos(0x3fff_ffff);
        }
        if bits & bit_reset::UART0 != 0 {
            let saida = std::mem::take(&mut self.uart[0].saida);
            self.uart[0] = Uart::nova();
            self.uart[0].saida = saida;
        }
        if bits & bit_reset::UART1 != 0 {
            let saida = std::mem::take(&mut self.uart[1].saida);
            self.uart[1] = Uart::nova();
            self.uart[1].saida = saida;
        }
        self.atualizar_irqs();
    }
}
