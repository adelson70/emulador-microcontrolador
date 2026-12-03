//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): mapa de memória e despacho de periféricos de
//! `src/rp2040.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! Barramento: memória (bootrom, flash XIP, SRAM) e periféricos. Também guarda a hora do
//! simulador, que avança com os ciclos do núcleo.
//!
//! Dois núcleos: `nvic` é sempre o do núcleo que está executando (`nucleo`); o do outro fica em
//! `nvic_outro` e os dois trocam de lugar quando o `Rp2040` passa a vez (código nosso, o
//! rp2040js tem um núcleo só). As saídas dos periféricos chegam aos pinos por [`Saidas`]; as
//! que acontecem no meio de uma instrução (PWM, PIO) ou no futuro (forma de onda de SPI e I2C)
//! saem com o instante certo.

use crate::adc::Adc;
use crate::dma::{Dma, TREQ_PERMANENTE};
use crate::gpio::{
    EventoPino, Gpio, Saidas, FUNCAO_I2C, FUNCAO_PIO0, FUNCAO_PWM, FUNCAO_SIO, FUNCAO_SPI,
    FUNCAO_UART,
};
use crate::i2c::{self, DispositivoI2c, I2c, Pedido};
use crate::nvic::{irq, Nvic};
use crate::pio::Pio;
use crate::pwm::{pinos_da_fatia, Pwm};
use crate::relogios::{Clocks, Pll, Xosc};
use crate::rtc::Rtc;
use crate::sio::Sio;
use crate::sistema::{bit_reset, ler_rosc, MotivoReset, Psm, Resets, Ssi, Watchdog};
use crate::spi::{self, DispositivoSpi, Spi};
use crate::timer::Timer;
use crate::uart::Uart;
use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

/// Peça ligada direto a um periférico, compartilhada com quem a criou.
pub struct Ligado<T: ?Sized>(pub Arc<Mutex<T>>);

impl<T: ?Sized> Clone for Ligado<T> {
    fn clone(&self) -> Self {
        Ligado(Arc::clone(&self.0))
    }
}

impl<T: ?Sized> std::fmt::Debug for Ligado<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ligado(..)")
    }
}

/// Mudança nas saídas de uma função, num instante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mudanca {
    /// Os pinos de `mascara` vão a `nivel` (e `oe`, se vier).
    Bits {
        tempo_ps: u64,
        funcao: u32,
        mascara: u32,
        nivel: bool,
        oe: Option<bool>,
    },
    /// Nível e OE da função inteira.
    Tudo {
        tempo_ps: u64,
        funcao: u32,
        nivel: u32,
        oe: u32,
    },
}

impl Mudanca {
    fn tempo(&self) -> u64 {
        match self {
            Mudanca::Bits { tempo_ps, .. } | Mudanca::Tudo { tempo_ps, .. } => *tempo_ps,
        }
    }
}

/// Pinos TX das UARTs (`p % 4 == 0`): ficam em nível alto (repouso) quando a função é UART.
const PINOS_UART_TX: u32 = 0x1111_1111 & 0x3fff_ffff;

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
    /// NVIC do núcleo que não está executando agora.
    pub nvic_outro: Nvic,
    /// Núcleo que está executando (0 ou 1).
    pub nucleo: usize,
    pub sio: Sio,
    pub gpio: Gpio,
    pub saidas: Saidas,
    pub uart: [Uart; 2],
    pub pwm: Pwm,
    pub adc: Adc,
    pub pio: [Pio; 2],
    pub dma: Dma,
    pub spi: [Spi; 2],
    pub i2c: [I2c; 2],
    pub rtc: Rtc,
    /// Mudanças de pino de SPI/I2C que ainda vão acontecer, em ordem de tempo.
    agenda: VecDeque<Mudanca>,
    /// Peças I2C ligadas direto: (barramento 0 ou 1, peça).
    pub dispositivos_i2c: Vec<(usize, Ligado<dyn DispositivoI2c>)>,
    i2c_alvo: [Option<usize>; 2],
    pub dispositivos_spi: [Option<Ligado<dyn DispositivoSpi>>; 2],
    /// Um núcleo executou `SEV`: o outro acorda.
    pub sev: bool,
    /// O PSM desligou (`Some(false)`) ou religou (`Some(true)`) o núcleo 1.
    pub pedido_nucleo1: Option<bool>,
    entradas_antes: u32,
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
            nvic_outro: Nvic::novo(),
            nucleo: 0,
            sio: Sio::novo(),
            gpio: Gpio::novo(),
            saidas: Self::saidas_iniciais(),
            uart: [Uart::nova(), Uart::nova()],
            pwm: Pwm::novo(),
            adc: Adc::novo(),
            pio: [Pio::novo(), Pio::novo()],
            dma: Dma::novo(),
            spi: [Spi::novo(), Spi::novo()],
            i2c: [I2c::novo(), I2c::novo()],
            rtc: Rtc::novo(),
            agenda: VecDeque::new(),
            dispositivos_i2c: Vec::new(),
            i2c_alvo: [None; 2],
            dispositivos_spi: [None, None],
            sev: false,
            pedido_nucleo1: None,
            entradas_antes: 0,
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

    /// Saídas fixas: TX das UARTs em repouso (alto); CSn do SPI alto, SCK/TX baixos.
    fn saidas_iniciais() -> Saidas {
        let mut s = Saidas::default();
        s.nivel[FUNCAO_UART as usize] = PINOS_UART_TX;
        s.oe[FUNCAO_UART as usize] = PINOS_UART_TX;
        let mut cs = 0;
        let mut ativos = 0;
        for n in 0..2 {
            cs |= spi::pinos(n, spi::PAPEL_CS);
            ativos |= spi::pinos(n, spi::PAPEL_CS)
                | spi::pinos(n, spi::PAPEL_SCK)
                | spi::pinos(n, spi::PAPEL_TX);
        }
        s.nivel[FUNCAO_SPI as usize] = cs;
        s.oe[FUNCAO_SPI as usize] = ativos;
        let (n, o) = Pwm::novo().saidas();
        s.nivel[FUNCAO_PWM as usize] = n;
        s.oe[FUNCAO_PWM as usize] = o;
        s
    }

    /// Volta periféricos e hora ao estado de reset. Memória (flash, SRAM) e scratch do
    /// watchdog ficam como estão se `preservar_ram` (reset por watchdog).
    pub fn reiniciar_perifericos(&mut self, preservar_scratch: bool) {
        let scratch = self.watchdog.scratch;
        let motivo = self.watchdog.motivo;
        self.nvic = Nvic::novo();
        self.nvic_outro = Nvic::novo();
        self.nucleo = 0;
        self.sio = Sio::novo();
        self.gpio = Gpio::novo();
        self.saidas = Self::saidas_iniciais();
        self.uart = [Uart::nova(), Uart::nova()];
        self.pwm = Pwm::novo();
        self.adc.reiniciar_mantendo_tensoes();
        self.pio = [Pio::novo(), Pio::novo()];
        self.dma = Dma::novo();
        self.spi = [Spi::novo(), Spi::novo()];
        let presumir = [self.i2c[0].presumir_ack, self.i2c[1].presumir_ack];
        self.i2c = [I2c::novo(), I2c::novo()];
        self.i2c[0].presumir_ack = presumir[0];
        self.i2c[1].presumir_ack = presumir[1];
        self.rtc = Rtc::novo();
        self.agenda.clear();
        self.i2c_alvo = [None; 2];
        self.sev = false;
        self.pedido_nucleo1 = None;
        self.entradas_antes = 0;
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
        self.nvic_outro.avancar_systick(ciclos, delta_ps);
        let antes = self.timer.status_int();
        self.timer.avancar(self.tempo_ps);
        if self.timer.status_int() != antes {
            self.atualizar_irqs();
        }
        if let Some(m) = self.watchdog.avancar(self.tempo_ps) {
            self.pedido_reset = Some(m);
        }
        self.avancar_perifericos(ciclos);
    }

    /// Converte um ciclo de `clk_sys` (já passado) no instante em ps.
    fn ciclo_para_ps(&self, ciclo: u64) -> u64 {
        let atras = self.ciclos_total.saturating_sub(ciclo);
        self.tempo_ps.saturating_sub(atras * self.ps_por_ciclo())
    }

    /// PWM, PIO, ADC, SPI, I2C, agenda de pinos e DMA até a hora atual.
    fn avancar_perifericos(&mut self, ciclos: u64) {
        let agora = self.ciclos_total;
        let entradas = self.gpio.valores_entrada();
        let mut mudancas: Vec<Mudanca> = Vec::new();
        let mut irq = false;
        if self.pwm.fatias.iter().any(|f| f.csr & 1 != 0) {
            let intr = self.pwm.intr;
            let mut eventos: Vec<(u64, usize, bool, bool)> = Vec::new();
            self.pwm
                .avancar(agora, entradas, |c, f, a, b| eventos.push((c, f, a, b)));
            for (c, f, a, b) in eventos {
                let (pa, pb) = pinos_da_fatia(f);
                let t = self.ciclo_para_ps(c);
                for (m, n) in [(pa, a), (pb, b)] {
                    mudancas.push(Mudanca::Bits {
                        tempo_ps: t,
                        funcao: FUNCAO_PWM,
                        mascara: m,
                        nivel: n,
                        oe: None,
                    });
                }
            }
            irq |= self.pwm.intr != intr;
        }
        for k in 0..2 {
            if self.pio[k].ativo() {
                let mut eventos: Vec<(u64, u32, u32)> = Vec::new();
                self.pio[k].avancar(agora, entradas, |c, p, d| eventos.push((c, p, d)));
                for (c, p, d) in eventos {
                    mudancas.push(Mudanca::Tudo {
                        tempo_ps: self.ciclo_para_ps(c),
                        funcao: FUNCAO_PIO0 + k as u32,
                        nivel: p,
                        oe: d,
                    });
                }
                irq = true;
            }
        }
        let t = self.tempo_ps;
        if self.adc.proximo_ps().is_some_and(|p| p <= t) {
            irq |= self.adc.avancar(t);
        }
        for n in 0..2 {
            if self.spi[n].proximo_ps().is_some_and(|p| p <= t) {
                irq |= self.avancar_spi(n);
            }
            if self.i2c[n].proximo_ps().is_some_and(|p| p <= t) {
                irq |= self.avancar_i2c(n);
            }
        }
        if !mudancas.is_empty() {
            mudancas.sort_by_key(Mudanca::tempo);
            for m in mudancas {
                self.aplicar(m);
            }
        }
        if self.agenda.front().is_some_and(|m| m.tempo() <= t) {
            while let Some(m) = self.agenda.front().copied() {
                if m.tempo() > t {
                    break;
                }
                self.agenda.pop_front();
                self.aplicar(m);
            }
        }
        if self.dma.algum_ocupado() {
            self.servir_dma(ciclos.max(1));
            irq = true;
        }
        if irq {
            self.atualizar_irqs();
        }
    }

    /// Próximo instante (ps) em que algo acontece sozinho: alarme, SysTick, watchdog, fim de
    /// conversão do ADC, quadro de SPI/I2C, fim de período do PWM com interrupção.
    pub fn proximo_evento_ps(&self) -> Option<u64> {
        let pwm = self
            .pwm
            .proximo_ciclo_irq(self.gpio.valores_entrada())
            .map(|c| {
                let falta = c.saturating_sub(self.ciclos_total);
                self.tempo_ps + falta * self.ps_por_ciclo()
            });
        let candidatos = [
            self.timer.proximo_ps(),
            self.nvic
                .ps_ate_systick(self.ps_por_ciclo())
                .map(|d| self.tempo_ps + d),
            self.nvic_outro
                .ps_ate_systick(self.ps_por_ciclo())
                .map(|d| self.tempo_ps + d),
            self.watchdog.proximo_ps(),
            self.adc.proximo_ps(),
            self.spi[0].proximo_ps(),
            self.spi[1].proximo_ps(),
            self.i2c[0].proximo_ps(),
            self.i2c[1].proximo_ps(),
            self.agenda.front().map(Mudanca::tempo),
            pwm,
            if self.dma.algum_ocupado() {
                Some(self.tempo_ps + self.ps_por_ciclo())
            } else {
                None
            },
        ];
        candidatos.into_iter().flatten().min()
    }

    // ------------------------------------------------------------ saídas nos pinos

    fn aplicar(&mut self, m: Mudanca) {
        let (funcao, tempo) = match m {
            Mudanca::Bits {
                tempo_ps,
                funcao,
                mascara,
                nivel,
                oe,
            } => {
                let f = funcao as usize;
                if nivel {
                    self.saidas.nivel[f] |= mascara;
                } else {
                    self.saidas.nivel[f] &= !mascara;
                }
                match oe {
                    Some(true) => self.saidas.oe[f] |= mascara,
                    Some(false) => self.saidas.oe[f] &= !mascara,
                    None => {}
                }
                (funcao, tempo_ps)
            }
            Mudanca::Tudo {
                tempo_ps,
                funcao,
                nivel,
                oe,
            } => {
                self.saidas.nivel[funcao as usize] = nivel;
                self.saidas.oe[funcao as usize] = oe;
                (funcao, tempo_ps)
            }
        };
        let mut mascara = 0;
        for (i, p) in self.gpio.pinos.iter().enumerate() {
            if p.funcao() == funcao {
                mascara |= 1 << i;
            }
        }
        if mascara != 0 {
            self.verificar_pinos_em(mascara, tempo);
        }
    }

    /// Põe na agenda (ordenada) mudanças futuras.
    fn agendar(&mut self, m: Mudanca) {
        let t = m.tempo();
        let pos = self.agenda.partition_point(|x| x.tempo() <= t);
        self.agenda.insert(pos, m);
    }

    fn agendar_spi(&mut self, n: usize, linhas: Vec<spi::Linha>) {
        for l in linhas {
            self.agendar(Mudanca::Bits {
                tempo_ps: l.tempo_ps,
                funcao: FUNCAO_SPI,
                mascara: spi::pinos(n, l.papel),
                nivel: l.nivel,
                oe: Some(true),
            });
        }
    }

    fn agendar_i2c(&mut self, n: usize, linhas: Vec<i2c::Linha>) {
        for l in linhas {
            // dreno aberto: baixo = dirige; alto = solta
            self.agendar(Mudanca::Bits {
                tempo_ps: l.tempo_ps,
                funcao: FUNCAO_I2C,
                mascara: i2c::pinos(n, l.papel),
                nivel: false,
                oe: Some(!l.nivel),
            });
        }
    }

    fn avancar_spi(&mut self, n: usize) -> bool {
        let mut linhas = Vec::new();
        let (t, clk) = (self.tempo_ps, self.clk_peri);
        let mut trocar = Self::trocador_spi(self.dispositivos_spi[n].clone(), self.miso_alto(n));
        let mudou = self.spi[n].avancar(t, clk, &mut trocar, &mut linhas);
        self.agendar_spi(n, linhas);
        mudou
    }

    fn miso_alto(&self, n: usize) -> bool {
        let rx = spi::pinos(n, spi::PAPEL_RX);
        self.gpio
            .pinos
            .iter()
            .enumerate()
            .any(|(i, p)| rx & (1 << i) != 0 && p.funcao() == FUNCAO_SPI && p.nivel_entrada_bruto())
    }

    fn trocador_spi(
        disp: Option<Ligado<dyn DispositivoSpi>>,
        miso_alto: bool,
    ) -> impl FnMut(u16) -> u16 {
        move |v| match &disp {
            Some(d) => d.0.lock().map_or(0, |mut d| d.transferir(v)),
            None => {
                if miso_alto {
                    0xffff
                } else {
                    0
                }
            }
        }
    }

    fn avancar_i2c(&mut self, n: usize) -> bool {
        let mut linhas = Vec::new();
        let (t, clk) = (self.tempo_ps, self.clk_sys);
        let mut i2c = std::mem::take(&mut self.i2c[n]);
        let mudou = {
            let mut disp = |p| self.pedido_i2c(n, p);
            i2c.avancar(t, clk, &mut disp, &mut linhas)
        };
        self.i2c[n] = i2c;
        self.agendar_i2c(n, linhas);
        mudou
    }

    /// Atende um pedido do controlador I2C `n` com as peças ligadas direto.
    fn pedido_i2c(&mut self, n: usize, p: Pedido) -> Option<u8> {
        match p {
            Pedido::Iniciar { endereco, leitura } => {
                let achado = self.dispositivos_i2c.iter().position(|(b, d)| {
                    *b == n && d.0.lock().is_ok_and(|d| d.endereco() == endereco)
                });
                self.i2c_alvo[n] = achado;
                let d = &self.dispositivos_i2c[achado?].1;
                let ack = d.0.lock().is_ok_and(|mut d| d.iniciar(leitura));
                Some(u8::from(ack))
            }
            Pedido::Escrever(b) => {
                let d = &self.dispositivos_i2c[self.i2c_alvo[n]?].1;
                Some(u8::from(d.0.lock().is_ok_and(|mut d| d.escrever(b))))
            }
            Pedido::Ler => {
                let d = &self.dispositivos_i2c[self.i2c_alvo[n]?].1;
                d.0.lock().ok().map(|mut d| d.ler())
            }
            Pedido::Parar => {
                if let Some(i) = self.i2c_alvo[n].take() {
                    if let Ok(mut d) = self.dispositivos_i2c[i].1 .0.lock() {
                        d.parar();
                    }
                }
                None
            }
        }
    }

    // ------------------------------------------------------------------- DMA

    /// O DREQ `n` pede transferência agora?
    fn dreq_pronto(&mut self, n: u32) -> bool {
        match n {
            0..=15 => {
                let k = (n / 8) as usize;
                let sm = (n % 4) as usize;
                let rx = n % 8 >= 4;
                self.pio[k].dreq(sm, rx)
            }
            16..=19 => self.spi[((n - 16) / 2) as usize].dreq(n % 2 == 1),
            20..=23 => self.uart[((n - 20) / 2) as usize].dreq(n % 2 == 1),
            24..=31 => self.pwm.tomar_dreq((n - 24) as usize),
            32..=35 => self.i2c[((n - 32) / 2) as usize].dreq(n % 2 == 1),
            36 => self.adc.dreq(),
            // timers de ritmo e permanente: sem espera
            0x3b..=TREQ_PERMANENTE => true,
            _ => false,
        }
    }

    /// Faz até `orcamento` rodadas de transferências (uma por canal pronto por rodada).
    fn servir_dma(&mut self, orcamento: u64) {
        for _ in 0..orcamento.min(1 << 20) {
            let mut fez = false;
            for i in 0..12 {
                let c = &self.dma.canais[i];
                if !c.ocupado() {
                    continue;
                }
                let treq = c.treq();
                if !self.dreq_pronto(treq) {
                    continue;
                }
                let c = self.dma.canais[i].clone();
                let v = match c.tamanho() {
                    1 => self.ler8(c.leitura),
                    2 => {
                        let v = self.ler16(c.leitura);
                        if c.bswap() {
                            ((v & 0xff) << 8) | (v >> 8)
                        } else {
                            v
                        }
                    }
                    _ => {
                        let v = self.ler32(c.leitura);
                        if c.bswap() {
                            v.swap_bytes()
                        } else {
                            v
                        }
                    }
                };
                match c.tamanho() {
                    1 => self.escrever8(c.escrita, v),
                    2 => self.escrever16(c.escrita, v),
                    _ => self.escrever32(c.escrita, v),
                }
                let c = &mut self.dma.canais[i];
                c.avancar_enderecos();
                c.contagem = c.contagem.saturating_sub(1);
                if c.contagem == 0 {
                    self.dma.terminar(i);
                }
                fez = true;
            }
            if !fez {
                break;
            }
        }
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

    /// (NVIC do núcleo 0, NVIC do núcleo 1).
    fn nvics(&mut self) -> (&mut Nvic, &mut Nvic) {
        if self.nucleo == 0 {
            (&mut self.nvic, &mut self.nvic_outro)
        } else {
            (&mut self.nvic_outro, &mut self.nvic)
        }
    }

    pub fn atualizar_irqs(&mut self) {
        let mut linhas = 0u32;
        for i in 0..4 {
            if self.timer.irq(i) {
                linhas |= 1 << (irq::TIMER_0 + i as u8);
            }
        }
        let (p00, p01) = self.pio[0].irqs();
        let (p10, p11) = self.pio[1].irqs();
        let (d0, d1) = self.dma.irqs();
        for (l, v) in [
            (irq::UART0, self.uart[0].irq()),
            (irq::UART1, self.uart[1].irq()),
            (irq::PWM_WRAP, self.pwm.irq()),
            (irq::PIO0_IRQ0, p00),
            (irq::PIO0_IRQ1, p01),
            (irq::PIO1_IRQ0, p10),
            (irq::PIO1_IRQ1, p11),
            (irq::DMA_IRQ0, d0),
            (irq::DMA_IRQ1, d1),
            (irq::SPI0, self.spi[0].irq()),
            (irq::SPI1, self.spi[1].irq()),
            (irq::ADC_FIFO, self.adc.irq()),
            (irq::I2C0, self.i2c[0].irq()),
            (irq::I2C1, self.i2c[1].irq()),
            (irq::RTC, self.rtc.irq()),
        ] {
            if v {
                linhas |= 1 << l;
            }
        }
        let io0 = self.gpio.irq_io_nucleo(0);
        let io1 = self.gpio.irq_io_nucleo(1);
        let sio0 = self.sio.irq_fifo(0);
        let sio1 = self.sio.irq_fifo(1);
        let (n0, n1) = self.nvics();
        for l in 0..=irq::MAX_HARDWARE {
            if matches!(l, irq::IO_BANK0 | irq::SIO_PROC0 | irq::SIO_PROC1) {
                continue;
            }
            let v = linhas & (1 << l) != 0;
            n0.definir_linha(l, v);
            n1.definir_linha(l, v);
        }
        n0.definir_linha(irq::IO_BANK0, io0);
        n1.definir_linha(irq::IO_BANK0, io1);
        n0.definir_linha(irq::SIO_PROC0, sio0);
        n1.definir_linha(irq::SIO_PROC1, sio1);
    }

    // ------------------------------------------------------------------ pinos

    fn verificar_pinos(&mut self, mascara: u32) {
        self.verificar_pinos_em(mascara, self.tempo_ps);
    }

    fn verificar_pinos_em(&mut self, mascara: u32, tempo_ps: u64) {
        for i in 0..30usize {
            if mascara & (1 << i) != 0 {
                if let Some(estado) = self.gpio.pinos[i].mudou(&self.saidas) {
                    self.eventos_pino.push(EventoPino {
                        pino: i as u8,
                        estado,
                        tempo_ps,
                    });
                }
            }
        }
    }

    /// O SIO mudou a saída/OE: copia para a função SIO dos pinos.
    fn sincronizar_sio(&mut self, mascara: u32) {
        self.saidas.nivel[FUNCAO_SIO as usize] = self.sio.gpio_saida;
        self.saidas.oe[FUNCAO_SIO as usize] = self.sio.gpio_oe;
        self.verificar_pinos(mascara);
    }

    /// O circuito aplica um nível lógico no pino `pino` (0 a 29).
    pub fn definir_entrada_gpio(&mut self, pino: usize, valor: bool) {
        if let Some(p) = self.gpio.pinos.get_mut(pino) {
            p.definir_entrada(valor);
            let depois = self.gpio.valores_entrada();
            let antes = std::mem::replace(&mut self.entradas_antes, depois);
            if antes != depois {
                if self.pwm.entradas_mudaram(self.ciclos_total, antes, depois) {
                    let (n, o) = self.pwm.saidas();
                    self.aplicar(Mudanca::Tudo {
                        tempo_ps: self.tempo_ps,
                        funcao: FUNCAO_PWM,
                        nivel: n,
                        oe: o,
                    });
                }
                let agora256 = self.ciclos_total * 256;
                self.pio[0].acordar(agora256);
                self.pio[1].acordar(agora256);
            }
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
                    self.ler_ahb(a)
                }
            }
            0xd => {
                let g = self.gpio.valores_entrada();
                let q = self.gpio.valores_entrada_qspi();
                let n = self.nucleo;
                let v = self.sio.ler(a & 0xfff, n, g, q);
                self.cobrar_extra();
                if a & 0xfff == 0x058 {
                    self.atualizar_irqs();
                }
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

    /// DMA (0x5000_0000) e PIO0/1 (0x5020_0000, 0x5030_0000), com os apelidos atômicos.
    fn ler_ahb(&mut self, a: u32) -> u32 {
        let off = a & 0xfff;
        match a & 0xfff0_0000 {
            0x5000_0000 if a & 0x000f_c000 == 0 => self.dma.ler(a & 0xfff),
            0x5020_0000 | 0x5030_0000 => {
                let k = ((a >> 20) & 1) as usize;
                let v = self.pio[k].ler(off);
                if (0x20..=0x2c).contains(&off) {
                    self.pio[k].depois_de_ler_rx(self.ciclos_total);
                    self.atualizar_irqs();
                }
                v
            }
            _ => self.ignorado(a),
        }
    }

    fn escrever_ahb(&mut self, a: u32, v: u32) {
        let off = a & 0xfff;
        let tipo = (a >> 12) & 3;
        match a & 0xfff0_0000 {
            0x5000_0000 if a & 0x000f_c000 == 0 => {
                let valor = self.atomico(self.dma.ler(off), v, tipo);
                self.dma.escrever(off, valor, v);
                if self.dma.algum_ocupado() {
                    // canais permanentes começam já
                    self.servir_dma(1);
                }
                self.atualizar_irqs();
            }
            0x5020_0000 | 0x5030_0000 => {
                let k = ((a >> 20) & 1) as usize;
                let atual = if tipo == 0 { 0 } else { self.pio[k].ler(off) };
                let valor = self.atomico(atual, v, tipo);
                let e = self.gpio.valores_entrada();
                let c = self.ciclos_total;
                self.pio[k].escrever(off, valor, v, c, e);
                let f = FUNCAO_PIO0 as usize + k;
                let (n, o) = (self.pio[k].pinos, self.pio[k].direcoes);
                if n != self.saidas.nivel[f] || o != self.saidas.oe[f] {
                    self.aplicar(Mudanca::Tudo {
                        tempo_ps: self.tempo_ps,
                        funcao: f as u32,
                        nivel: n,
                        oe: o,
                    });
                }
                self.atualizar_irqs();
            }
            _ => {
                self.ignorado(a);
            }
        }
    }

    fn atomico(&self, atual: u32, v: u32, tipo: u32) -> u32 {
        match tipo {
            1 => atual ^ v,
            2 => atual | v,
            3 => atual & !v,
            _ => v,
        }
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
            0x05 => self.gpio.ler_io(off, &self.saidas),
            0x06 => {
                // IO_QSPI: CTRL guardado; STATUS não modelado
                if off <= 0x2c && off & 4 != 0 {
                    self.gpio
                        .qspi
                        .get((off >> 3) as usize)
                        .map_or(0, |p| p.ctrl)
                } else {
                    0
                }
            }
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
            0x0f | 0x10 => {
                let v = self.spi[(bloco - 0x0f) as usize].ler(off);
                self.atualizar_irqs();
                v
            }
            0x11 | 0x12 => {
                let n = (bloco - 0x11) as usize;
                let v = self.i2c[n].ler(off);
                // ler o RX libera espaço: pode destravar a próxima leitura
                let mut linhas = Vec::new();
                let clk = self.clk_sys;
                let mut i2c = std::mem::take(&mut self.i2c[n]);
                {
                    let mut disp = |p| self.pedido_i2c(n, p);
                    i2c.avancar(t, clk, &mut disp, &mut linhas);
                }
                self.i2c[n] = i2c;
                self.agendar_i2c(n, linhas);
                self.atualizar_irqs();
                v
            }
            0x13 => {
                let v = self.adc.ler(off);
                self.atualizar_irqs();
                v
            }
            0x14 => {
                let e = self.gpio.valores_entrada();
                let c = self.ciclos_total;
                self.pwm.ler(off, c, e)
            }
            0x15 => self.timer.ler(off, t),
            0x16 => self.watchdog.ler(off, t),
            0x17 => self.rtc.ler(off, t),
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
                    self.ssi.escrever(a & 0xfff, v, &self.flash);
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
                    self.escrever_ahb(a, v);
                }
            }
            0xd => {
                let n = self.nucleo;
                let mascara = self.sio.escrever(a & 0xfff, n, v);
                self.cobrar_extra();
                if mascara != 0 {
                    self.sincronizar_sio(mascara);
                }
                if matches!(a & 0xfff, 0x050 | 0x054) {
                    self.atualizar_irqs();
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
            0x04 => {
                let antes = self.psm.ler(4) & (1 << 16);
                self.psm.escrever(off, valor);
                let depois = self.psm.ler(4) & (1 << 16);
                if antes != depois {
                    self.pedido_nucleo1 = Some(depois == 0);
                }
            }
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
            0x0f | 0x10 => {
                let n = (bloco - 0x0f) as usize;
                let mut linhas = Vec::new();
                let clk = self.clk_peri;
                let mut trocar =
                    Self::trocador_spi(self.dispositivos_spi[n].clone(), self.miso_alto(n));
                self.spi[n].escrever(off, valor, t, clk, &mut trocar, &mut linhas);
                self.agendar_spi(n, linhas);
                self.atualizar_irqs();
            }
            0x11 | 0x12 => {
                let n = (bloco - 0x11) as usize;
                let mut linhas = Vec::new();
                let clk = self.clk_sys;
                let mut i2c = std::mem::take(&mut self.i2c[n]);
                {
                    let mut disp = |p| self.pedido_i2c(n, p);
                    i2c.escrever(off, valor, t, clk, &mut disp, &mut linhas);
                }
                self.i2c[n] = i2c;
                self.agendar_i2c(n, linhas);
                self.atualizar_irqs();
            }
            0x13 => {
                self.adc.escrever(off, valor, t);
                self.atualizar_irqs();
            }
            0x14 => {
                let e = self.gpio.valores_entrada();
                let c = self.ciclos_total;
                if self.pwm.escrever(off, valor, c, e) {
                    let (n, o) = self.pwm.saidas();
                    self.aplicar(Mudanca::Tudo {
                        tempo_ps: t,
                        funcao: FUNCAO_PWM,
                        nivel: n,
                        oe: o,
                    });
                } else {
                    // o OE do pino B muda com o modo (entrada nos modos de borda/porta)
                    let (n, o) = self.pwm.saidas();
                    if o != self.saidas.oe[FUNCAO_PWM as usize] {
                        self.aplicar(Mudanca::Tudo {
                            tempo_ps: t,
                            funcao: FUNCAO_PWM,
                            nivel: n,
                            oe: o,
                        });
                    }
                }
                self.atualizar_irqs();
            }
            0x15 => {
                self.timer.escrever(off, valor, bruto, t);
                self.atualizar_irqs();
            }
            0x17 => {
                self.rtc.escrever(off, valor, t);
                self.atualizar_irqs();
            }
            0x16 => {
                if let Some(m) = self.watchdog.escrever(off, valor, t) {
                    self.pedido_reset = Some(m);
                }
            }
            0x06 => {
                // IO_QSPI: guarda o CTRL; mexer no CS (SS_CTRL) começa outro comando no flash
                if off <= 0x2c && off & 4 != 0 {
                    if let Some(p) = self.gpio.qspi.get_mut((off >> 3) as usize) {
                        p.ctrl = valor;
                    }
                    if off == 0x0c {
                        self.ssi.cs_mudou();
                    }
                }
            }
            // ROSC, VREG, TBMAN e BUSCTRL: escrita aceita e descartada
            0x00 | 0x0c | 0x18 | 0x19 | 0x1b => {}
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
        if bits & bit_reset::ADC != 0 {
            self.adc.reiniciar_mantendo_tensoes();
        }
        if bits & bit_reset::DMA != 0 {
            self.dma = Dma::novo();
        }
        for n in 0..2 {
            if bits & (bit_reset::I2C0 << n) != 0 {
                let p = self.i2c[n].presumir_ack;
                self.i2c[n] = I2c::novo();
                self.i2c[n].presumir_ack = p;
            }
            if bits & (bit_reset::SPI0 << n) != 0 {
                self.spi[n] = Spi::novo();
            }
            if bits & (bit_reset::PIO0 << n) != 0 {
                self.pio[n] = Pio::novo();
                let f = FUNCAO_PIO0 as usize + n;
                self.aplicar(Mudanca::Tudo {
                    tempo_ps: self.tempo_ps,
                    funcao: f as u32,
                    nivel: 0,
                    oe: 0,
                });
            }
        }
        if bits & bit_reset::PWM != 0 {
            self.pwm = Pwm::novo();
            let (n, o) = self.pwm.saidas();
            self.aplicar(Mudanca::Tudo {
                tempo_ps: self.tempo_ps,
                funcao: FUNCAO_PWM,
                nivel: n,
                oe: o,
            });
        }
        if bits & bit_reset::RTC != 0 {
            self.rtc = Rtc::novo();
        }
        self.atualizar_irqs();
    }
}
