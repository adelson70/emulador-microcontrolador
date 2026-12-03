//! Periféricos mínimos do ESP8266: UART0/UART1, GPIO0..16, pull-ups do IO_MUX, FRC1, FRC2 e
//! registradores genéricos. O SPI0 (flash) fica em `flash`/`barramento`.
//!
//! Endereços e campos vêm do mapa de registradores público do ESP8266 (arquivos
//! `uart_register.h`, `gpio_register.h`, `timer_register.h` do ESP8266_RTOS_SDK e
//! `esp8266_peri.h` do núcleo Arduino). São fatos sobre o chip; **nenhum código desses
//! arquivos foi copiado** (a licença do `eagle_soc.h` vale "só para ESP8266" e não é livre).
//! Nada aqui foi comparado com hardware real. Veja o README para os limites.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Relógio do APB e do CPU emulado: 80 MHz (o ESP8266 também roda a 160 MHz; ainda não).
pub const CICLOS_POR_SEGUNDO: u64 = 80_000_000;

/// Interrupções do LX106 (`ets_sys.h`): GPIO, UART e FRC1.
pub const INUM_GPIO: u32 = 4;
pub const INUM_UART: u32 = 5;
pub const INUM_FRC1: u32 = 9;

/// Tamanho do FIFO da UART.
const FIFO_UART: usize = 128;

const UART_INT_RXFULL: u32 = 1 << 0;
const UART_INT_TXEMPTY: u32 = 1 << 1;
const UART_INT_RXTOUT: u32 = 1 << 8;

/// Uma UART (0 ou 1). A transmissão é instantânea: o byte vai direto para `saida`.
#[derive(Default)]
pub struct Uart {
    /// Tudo o que o firmware transmitiu e o host ainda não leu.
    pub saida: Vec<u8>,
    rx: VecDeque<u8>,
    int_raw: u32,
    int_ena: u32,
    clkdiv: u32,
    autobaud: u32,
    conf0: u32,
    conf1: u32,
}

impl Uart {
    fn novo() -> Self {
        // Depois do reset o FIFO de transmissão está vazio.
        Uart {
            int_raw: UART_INT_TXEMPTY,
            clkdiv: 0x2b6,
            ..Default::default()
        }
    }

    /// Divisor de baud (`UART_CLKDIV`); o baud real é 80 MHz / divisor.
    pub fn divisor(&self) -> u32 {
        self.clkdiv & 0xf_ffff
    }

    pub fn definir_divisor(&mut self, divisor: u32) {
        self.clkdiv = divisor & 0xf_ffff;
    }

    pub fn transmitir(&mut self, byte: u8) {
        self.saida.push(byte);
        self.int_raw |= UART_INT_TXEMPTY;
    }

    /// Tira um byte do FIFO de recepção (o que a ROM faz em `uart_rx_one_char`).
    pub fn tirar(&mut self) -> Option<u8> {
        self.rx.pop_front()
    }

    pub fn receber(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if self.rx.len() < FIFO_UART {
                self.rx.push_back(b);
            }
        }
    }

    /// Interrupções cruas: TX vazio é travado (o `INT_CLR` apaga); FIFO cheio e estouro de tempo
    /// de recepção valem enquanto a condição existir (o tempo de recepção é aproximado: dispara
    /// assim que há byte e o bit 31 de CONF1 está ligado).
    fn bruto(&self) -> u32 {
        let limite = (self.conf1 & 0x7f) as usize;
        let mut r = self.int_raw;
        if !self.rx.is_empty() && self.rx.len() >= limite.max(1) {
            r |= UART_INT_RXFULL;
        }
        if !self.rx.is_empty() && self.conf1 & (1 << 31) != 0 {
            r |= UART_INT_RXTOUT;
        }
        r
    }

    fn ler(&mut self, desloc: u32) -> u32 {
        match desloc {
            0x00 => u32::from(self.rx.pop_front().unwrap_or(0)),
            0x04 => self.bruto(),
            0x08 => self.bruto() & self.int_ena,
            0x0c => self.int_ena,
            0x14 => self.clkdiv,
            0x18 => self.autobaud,
            0x1c => self.rx.len() as u32 & 0xff, // TXFIFO_CNT (bits 16..23) é sempre 0
            0x20 => self.conf0,
            0x24 => self.conf1,
            _ => 0,
        }
    }

    fn escrever(&mut self, desloc: u32, v: u32) {
        match desloc {
            0x00 => self.transmitir(v as u8),
            0x0c => self.int_ena = v & 0x1ff,
            0x10 => self.int_raw &= !v,
            0x14 => self.clkdiv = v & 0xf_ffff,
            0x18 => self.autobaud = v,
            0x20 => {
                // Bit 17 = RXFIFO_RST, bit 18 = TXFIFO_RST: ficam armados enquanto escritos.
                if v & (1 << 17) != 0 {
                    self.rx.clear();
                }
                self.conf0 = v;
            }
            0x24 => self.conf1 = v,
            _ => {}
        }
    }

    fn linha(&self) -> bool {
        self.bruto() & self.int_ena != 0
    }
}

/// Mudança de nível num pino, vista de fora do chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoGpio {
    pub pino: u8,
    pub nivel: bool,
    /// Ciclo (de 80 MHz) em que o nível mudou.
    pub ciclo: u64,
}

/// Pinos do chip: GPIO0..GPIO16 (bit 16 = GPIO16, que fica no bloco RTC).
pub const PINOS: u8 = 17;
const MASCARA_PINOS: u32 = 0x1_ffff;
const BIT16: u32 = 1 << 16;

/// Registradores do GPIO16 no bloco RTC (`esp8266_peri.h`: GP16O, GP16E, GP16I).
const RTC_GPIO16_SAIDA: u32 = 0x768;
const RTC_GPIO16_HABILITA: u32 = 0x774;
const RTC_GPIO16_ENTRADA: u32 = 0x78c;

/// Deslocamento do registrador do IO_MUX (`0x6000_0800 + d`) de cada GPIO0..15.
const IO_MUX: [u32; 16] = [
    0x34, 0x18, 0x38, 0x14, 0x3c, 0x40, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x04, 0x08, 0x0c, 0x10,
];
/// Bit de pull-up no registrador do IO_MUX.
const IO_MUX_PULLUP: u32 = 1 << 7;

/// GPIO0..GPIO16.
#[derive(Default)]
pub struct Gpio {
    saida: u32,
    habilita: u32,
    /// Nível imposto de fora (botão, sensor) nos pinos de `forcado`.
    externo: u32,
    forcado: u32,
    status: u32,
    pinos: [u32; 16],
    /// Pinos com pull-up ligado no IO_MUX.
    pullup: u32,
    anterior: u32,
    /// Registra eventos só quando ligado (sem custo de memória quando ninguém observa).
    pub observar: bool,
    pub eventos: Vec<EventoGpio>,
}

impl Gpio {
    /// Nível visto no pad: o chip dirige se o pino é saída; senão vale o nível externo; solto,
    /// vale o pull-up do IO_MUX (ou 0).
    pub fn nivel(&self) -> u32 {
        let entrada = !self.habilita;
        let pad = (self.saida & self.habilita)
            | (self.externo & self.forcado & entrada)
            | (self.pullup & !self.forcado & entrada);
        pad & MASCARA_PINOS
    }

    /// O pino é saída (o chip dirige o nível)?
    pub fn eh_saida(&self, pino: u8) -> bool {
        self.habilita & (1 << pino) != 0
    }

    fn definir_pullup(&mut self, pino: u8, ligado: bool, ciclo: u64) {
        let m = 1u32 << pino;
        if ligado {
            self.pullup |= m;
        } else {
            self.pullup &= !m;
        }
        self.reavaliar(ciclo);
    }

    pub fn definir_externo(&mut self, pino: u8, nivel: bool, ciclo: u64) {
        let m = 1u32 << pino;
        self.forcado |= m;
        if nivel {
            self.externo |= m;
        } else {
            self.externo &= !m;
        }
        self.reavaliar(ciclo);
    }

    pub fn soltar_externo(&mut self, pino: u8, ciclo: u64) {
        self.forcado &= !(1u32 << pino);
        self.reavaliar(ciclo);
    }

    /// Recalcula níveis: registra eventos e trava o status de interrupção por pino.
    fn reavaliar(&mut self, ciclo: u64) {
        let agora = self.nivel();
        let mudou = agora ^ self.anterior;
        for p in 0..PINOS {
            let m = 1u32 << p;
            // GPIO16 não tem interrupção.
            let tipo = self.pinos.get(p as usize).map_or(0, |c| (c >> 7) & 7);
            if mudou & m != 0 {
                if self.observar {
                    self.eventos.push(EventoGpio {
                        pino: p,
                        nivel: agora & m != 0,
                        ciclo,
                    });
                }
                let subiu = agora & m != 0;
                if (tipo == 1 && subiu) || (tipo == 2 && !subiu) || tipo == 3 {
                    self.status |= m;
                }
            }
            // Por nível: o status volta enquanto a condição valer.
            if (tipo == 4 && agora & m == 0) || (tipo == 5 && agora & m != 0) {
                self.status |= m;
            }
        }
        self.anterior = agora;
    }

    fn ler(&self, desloc: u32) -> u32 {
        match desloc {
            0x00 | 0x04 | 0x08 => self.saida & 0xffff,
            0x0c | 0x10 | 0x14 => self.habilita & 0xffff,
            0x18 => self.nivel() & 0xffff,
            0x1c | 0x20 | 0x24 => self.status,
            0x28..=0x64 => self.pinos[((desloc - 0x28) / 4) as usize],
            _ => 0,
        }
    }

    fn escrever(&mut self, desloc: u32, v: u32, ciclo: u64) {
        let v16 = v & 0xffff;
        match desloc {
            0x00 => self.saida = (self.saida & BIT16) | v16,
            0x04 => self.saida |= v16,
            0x08 => self.saida &= !v16,
            0x0c => self.habilita = (self.habilita & BIT16) | v16,
            0x10 => self.habilita |= v16,
            0x14 => self.habilita &= !v16,
            0x1c => self.status = v16,
            0x20 => self.status |= v16,
            0x24 => self.status &= !v16,
            0x28..=0x64 => self.pinos[((desloc - 0x28) / 4) as usize] = v,
            _ => {}
        }
        self.reavaliar(ciclo);
    }

    /// GPIO16 (bloco RTC): saída, habilitação e leitura do pad.
    fn gpio16_ler(&self, desloc: u32) -> Option<u32> {
        let bit = |v: u32| (v >> 16) & 1;
        match desloc {
            RTC_GPIO16_SAIDA => Some(bit(self.saida)),
            RTC_GPIO16_HABILITA => Some(bit(self.habilita)),
            RTC_GPIO16_ENTRADA => Some(bit(self.nivel())),
            _ => None,
        }
    }

    fn gpio16_escrever(&mut self, desloc: u32, v: u32, ciclo: u64) -> bool {
        let alvo = match desloc {
            RTC_GPIO16_SAIDA => &mut self.saida,
            RTC_GPIO16_HABILITA => &mut self.habilita,
            _ => return false,
        };
        *alvo = (*alvo & !BIT16) | ((v & 1) << 16);
        self.reavaliar(ciclo);
        true
    }

    /// Há pino com interrupção ligada e status pendente.
    fn linha(&self) -> bool {
        (0..16).any(|p| self.status & (1 << p) != 0 && (self.pinos[p] >> 7) & 7 != 0)
    }
}

/// Divisor do pré-escalonador do FRC (`ctrl` bits 3:2): 0 → 1, 1 → 16, 2 e 3 → 256.
fn prescaler(ctrl: u32) -> u64 {
    match (ctrl >> 2) & 3 {
        0 => 1,
        1 => 16,
        _ => 256,
    }
}

const CTRL_RECARGA: u32 = 1 << 6;
const CTRL_LIGA: u32 = 1 << 7;

/// FRC1: contador regressivo de 23 bits; interrompe ao chegar em zero.
#[derive(Default)]
pub struct Frc1 {
    carga: u32,
    contagem: u32,
    ctrl: u32,
    pub pendente: bool,
    resto: u64,
}

impl Frc1 {
    fn ligado(&self) -> bool {
        self.ctrl & CTRL_LIGA != 0
    }

    fn avancar(&mut self, ciclos: u64) {
        if !self.ligado() {
            return;
        }
        let div = prescaler(self.ctrl);
        let total = self.resto + ciclos;
        let mut ticks = total / div;
        self.resto = total % div;
        let contagem = u64::from(self.contagem);
        if ticks < contagem {
            self.contagem -= ticks as u32;
            return;
        }
        ticks -= contagem;
        self.pendente = true;
        if self.ctrl & CTRL_RECARGA != 0 && self.carga > 0 {
            let carga = u64::from(self.carga);
            self.contagem = (carga - ticks % carga) as u32;
            if self.contagem == 0 {
                self.contagem = self.carga;
            }
        } else {
            // Sem recarga o contador para em zero (não verificado no hardware).
            self.contagem = 0;
            self.ctrl &= !CTRL_LIGA;
        }
    }

    fn ciclos_ate_evento(&self) -> Option<u64> {
        if !self.ligado() || self.contagem == 0 {
            return None;
        }
        Some(
            (u64::from(self.contagem) * prescaler(self.ctrl))
                .saturating_sub(self.resto)
                .max(1),
        )
    }

    fn ler(&self, desloc: u32) -> u32 {
        match desloc {
            0x00 => self.carga,
            0x04 => self.contagem,
            0x08 => self.ctrl | (u32::from(self.pendente) << 8),
            _ => 0,
        }
    }

    fn escrever(&mut self, desloc: u32, v: u32) {
        match desloc {
            0x00 => {
                self.carga = v & 0x7f_ffff;
                self.contagem = self.carga;
                self.resto = 0;
            }
            0x08 => {
                self.ctrl = v & 0xff;
                self.resto = 0;
            }
            0x0c if v & 1 != 0 => self.pendente = false,
            _ => {}
        }
    }
}

/// FRC2: contador progressivo de 32 bits com alarme. A interrupção (NMI no SDK) ainda não é
/// entregue ao CPU; só o status é mantido.
#[derive(Default)]
pub struct Frc2 {
    carga: u32,
    contagem: u32,
    ctrl: u32,
    alarme: u32,
    pub pendente: bool,
    resto: u64,
}

impl Frc2 {
    fn ligado(&self) -> bool {
        self.ctrl & CTRL_LIGA != 0
    }

    fn avancar(&mut self, ciclos: u64) {
        if !self.ligado() {
            return;
        }
        let div = prescaler(self.ctrl);
        let total = self.resto + ciclos;
        let ticks = total / div;
        self.resto = total % div;
        let ate_alarme = u64::from(self.alarme.wrapping_sub(self.contagem));
        if ticks >= ate_alarme && ate_alarme > 0 {
            self.pendente = true;
        }
        self.contagem = self.contagem.wrapping_add(ticks as u32);
    }

    fn ciclos_ate_evento(&self) -> Option<u64> {
        if !self.ligado() {
            return None;
        }
        let ate = u64::from(self.alarme.wrapping_sub(self.contagem));
        if ate == 0 {
            return None;
        }
        Some(
            (ate * prescaler(self.ctrl))
                .saturating_sub(self.resto)
                .max(1),
        )
    }

    fn ler(&self, desloc: u32) -> u32 {
        match desloc {
            0x20 => self.carga,
            0x24 => self.contagem,
            0x28 => self.ctrl | (u32::from(self.pendente) << 8),
            0x30 => self.alarme,
            _ => 0,
        }
    }

    fn escrever(&mut self, desloc: u32, v: u32) {
        match desloc {
            0x20 => {
                self.carga = v;
                self.contagem = v;
                self.resto = 0;
            }
            0x28 => self.ctrl = v & 0xff,
            0x2c if v & 1 != 0 => self.pendente = false,
            0x30 => self.alarme = v,
            _ => {}
        }
    }
}

/// Todos os periféricos juntos, mais registradores que só guardam o valor escrito.
pub struct Perifericos {
    pub uart: [Uart; 2],
    pub gpio: Gpio,
    pub frc1: Frc1,
    pub frc2: Frc2,
    /// Registradores de blocos que só armazenam (DPORT, IO_MUX, RTC, WDT, SPI, SLC…).
    genericos: BTreeMap<u32, u32>,
    /// Endereços de periféricos que o firmware tocou e que não modelamos (diagnóstico).
    desconhecidos: BTreeSet<u32>,
}

impl Default for Perifericos {
    fn default() -> Self {
        Self::novo()
    }
}

/// O endereço é de periférico (bloco `0x6000_0xxx` ou DPORT `0x3ff0_0xxx`)?
pub fn endereco_periferico(addr: u32) -> bool {
    (0x6000_0000..0x6000_1000).contains(&addr) || (0x3ff0_0000..0x3ff0_1000).contains(&addr)
}

impl Perifericos {
    pub fn novo() -> Self {
        Perifericos {
            uart: [Uart::novo(), Uart::novo()],
            gpio: Gpio::default(),
            frc1: Frc1::default(),
            frc2: Frc2::default(),
            genericos: BTreeMap::new(),
            desconhecidos: BTreeSet::new(),
        }
    }

    /// Endereços de registradores não modelados que o firmware leu ou escreveu.
    pub fn desconhecidos(&self) -> Vec<u32> {
        self.desconhecidos.iter().copied().collect()
    }

    pub fn ler(&mut self, addr: u32) -> u32 {
        if addr >> 20 == 0x3ff {
            return self.generico_ler(addr, true);
        }
        let desloc = addr & 0xfff;
        match desloc >> 8 {
            0x0 => self.uart[0].ler(desloc & 0xff),
            0xf => self.uart[1].ler(desloc & 0xff),
            0x3 => self.gpio.ler(desloc & 0xff),
            0x6 => {
                let d = desloc & 0xff;
                if d < 0x20 {
                    self.frc1.ler(d)
                } else if d < 0x40 {
                    self.frc2.ler(d)
                } else {
                    self.generico_ler(addr, false)
                }
            }
            0x7 => match self.gpio.gpio16_ler(desloc) {
                Some(v) => v,
                None => self.generico_ler(addr, true),
            },
            // SPI1 (0x100), SPI0 (0x200, normalmente tratado no barramento), IO_MUX (0x800),
            // WDT (0x900), SLC (0xb00)
            0x1 | 0x2 | 0x8 | 0x9 | 0xb => self.generico_ler(addr, true),
            _ => self.generico_ler(addr, false),
        }
    }

    pub fn escrever(&mut self, addr: u32, v: u32, ciclo: u64) {
        if addr >> 20 == 0x3ff {
            self.generico_escrever(addr, v, true);
            return;
        }
        let desloc = addr & 0xfff;
        match desloc >> 8 {
            0x0 => self.uart[0].escrever(desloc & 0xff, v),
            0xf => self.uart[1].escrever(desloc & 0xff, v),
            0x3 => self.gpio.escrever(desloc & 0xff, v, ciclo),
            0x6 => {
                let d = desloc & 0xff;
                if d < 0x20 {
                    self.frc1.escrever(d, v);
                } else if d < 0x40 {
                    self.frc2.escrever(d, v);
                } else {
                    self.generico_escrever(addr, v, false);
                }
            }
            0x7 => {
                if !self.gpio.gpio16_escrever(desloc, v, ciclo) {
                    self.generico_escrever(addr, v, true);
                }
            }
            0x8 => {
                if let Some(pino) = IO_MUX.iter().position(|&d| d == desloc & 0xff) {
                    self.gpio
                        .definir_pullup(pino as u8, v & IO_MUX_PULLUP != 0, ciclo);
                }
                self.generico_escrever(addr, v, true);
            }
            0x1 | 0x2 | 0x9 | 0xb => self.generico_escrever(addr, v, true),
            _ => self.generico_escrever(addr, v, false),
        }
    }

    fn generico_ler(&mut self, addr: u32, conhecido: bool) -> u32 {
        if !conhecido {
            self.desconhecidos.insert(addr);
        }
        self.genericos.get(&addr).copied().unwrap_or(0)
    }

    fn generico_escrever(&mut self, addr: u32, v: u32, conhecido: bool) {
        if !conhecido {
            self.desconhecidos.insert(addr);
        }
        self.genericos.insert(addr, v);
    }

    /// Deixa passar `ciclos` de 80 MHz.
    pub fn avancar(&mut self, ciclos: u64) {
        self.frc1.avancar(ciclos);
        self.frc2.avancar(ciclos);
    }

    /// Ciclos até o próximo evento próprio dos periféricos (para pular o tempo ocioso).
    pub fn ciclos_ate_evento(&self) -> Option<u64> {
        [self.frc1.ciclos_ate_evento(), self.frc2.ciclos_ate_evento()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Linhas de interrupção para o CPU: bit = número da interrupção do LX106.
    pub fn linhas_irq(&self) -> u32 {
        let mut l = 0;
        if self.gpio.linha() {
            l |= 1 << INUM_GPIO;
        }
        if self.uart[0].linha() || self.uart[1].linha() {
            l |= 1 << INUM_UART;
        }
        if self.frc1.pendente {
            l |= 1 << INUM_FRC1;
        }
        l
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn frc1_recarrega_e_interrompe() {
        let mut p = Perifericos::novo();
        p.escrever(0x6000_0600, 1000, 0); // carga
        p.escrever(0x6000_0608, CTRL_LIGA | CTRL_RECARGA, 0);
        p.avancar(999);
        assert!(!p.frc1.pendente);
        assert_eq!(p.ler(0x6000_0604), 1);
        p.avancar(1);
        assert!(p.frc1.pendente);
        assert_eq!(p.ler(0x6000_0604), 1000);
        assert_eq!(p.linhas_irq(), 1 << INUM_FRC1);
        p.escrever(0x6000_060c, 1, 0);
        assert_eq!(p.linhas_irq(), 0);
    }

    #[test]
    fn frc1_com_prescaler_16() {
        let mut p = Perifericos::novo();
        p.escrever(0x6000_0600, 10, 0);
        p.escrever(0x6000_0608, CTRL_LIGA | (1 << 2), 0);
        assert_eq!(p.ciclos_ate_evento(), Some(160));
        p.avancar(159);
        assert!(!p.frc1.pendente);
        p.avancar(1);
        assert!(p.frc1.pendente);
        // sem recarga: para em zero
        assert_eq!(p.ler(0x6000_0608) & 0x80, 0);
    }

    #[test]
    fn gpio_saida_entrada_e_eventos() {
        let mut p = Perifericos::novo();
        p.gpio.observar = true;
        p.escrever(0x6000_0310, 1 << 2, 5); // habilita GPIO2 como saída (W1TS)
        p.escrever(0x6000_0304, 1 << 2, 7); // OUT_W1TS
        assert_eq!(p.ler(0x6000_0318) & 4, 4);
        p.escrever(0x6000_0308, 1 << 2, 9); // OUT_W1TC
        assert_eq!(p.ler(0x6000_0318) & 4, 0);
        assert_eq!(
            p.gpio.eventos,
            vec![
                EventoGpio {
                    pino: 2,
                    nivel: true,
                    ciclo: 7
                },
                EventoGpio {
                    pino: 2,
                    nivel: false,
                    ciclo: 9
                },
            ]
        );
    }

    #[test]
    fn gpio16_pelo_bloco_rtc() {
        let mut p = Perifericos::novo();
        p.gpio.observar = true;
        p.escrever(0x6000_0774, 1, 1); // GP16E: saída
        p.escrever(0x6000_0768, 1, 2); // GP16O: alto
        assert_eq!(p.gpio.nivel() >> 16, 1);
        assert_eq!(p.ler(0x6000_078c), 1);
        // escrever o GPIO_OUT dos pinos 0..15 não mexe no GPIO16
        p.escrever(0x6000_0300, 0, 3);
        assert_eq!(p.ler(0x6000_078c), 1);
        assert_eq!(p.gpio.eventos.len(), 1);
        assert_eq!(p.gpio.eventos[0].pino, 16);
    }

    #[test]
    fn pullup_do_io_mux_decide_o_pino_solto() {
        let mut p = Perifericos::novo();
        assert_eq!(p.ler(0x6000_0318) & 1, 0);
        p.escrever(0x6000_0834, IO_MUX_PULLUP, 0); // GPIO0
        assert_eq!(p.ler(0x6000_0318) & 1, 1);
        p.gpio.definir_externo(0, false, 1);
        assert_eq!(p.ler(0x6000_0318) & 1, 0);
        p.gpio.soltar_externo(0, 2);
        assert_eq!(p.ler(0x6000_0318) & 1, 1);
    }

    #[test]
    fn gpio_interrupcao_por_borda_de_subida() {
        let mut p = Perifericos::novo();
        p.escrever(0x6000_0328 + 4 * 4, 1 << 7, 0); // GPIO4: int_type = 1 (subida)
        p.gpio.definir_externo(4, false, 1);
        assert_eq!(p.linhas_irq(), 0);
        p.gpio.definir_externo(4, true, 2);
        assert_eq!(p.linhas_irq(), 1 << INUM_GPIO);
        p.escrever(0x6000_0324, 1 << 4, 3); // STATUS_W1TC
        assert_eq!(p.linhas_irq(), 0);
    }

    #[test]
    fn uart_rx_e_status() {
        let mut p = Perifericos::novo();
        p.uart[0].receber(b"ab");
        assert_eq!(p.ler(0x6000_001c) & 0xff, 2);
        assert_eq!(p.ler(0x6000_0000), u32::from(b'a'));
        assert_eq!(p.ler(0x6000_001c) & 0xff, 1);
        p.escrever(0x6000_0000, u32::from(b'x'), 0);
        assert_eq!(p.uart[0].saida, b"x");
    }

    #[test]
    fn uart_interrupcao_de_recepcao() {
        let mut p = Perifericos::novo();
        p.escrever(0x6000_0024, 1, 0); // limiar de FIFO cheio = 1 byte
        p.escrever(0x6000_000c, UART_INT_RXFULL, 0);
        assert_eq!(p.linhas_irq(), 0);
        p.uart[0].receber(b"z");
        assert_eq!(p.linhas_irq(), 1 << INUM_UART);
        p.ler(0x6000_0000);
        p.escrever(0x6000_0010, UART_INT_RXFULL, 0);
        assert_eq!(p.linhas_irq(), 0);
    }

    #[test]
    fn registrador_desconhecido_e_lembrado() {
        let mut p = Perifericos::novo();
        p.escrever(0x6000_0a00, 7, 0);
        assert_eq!(p.ler(0x6000_0a00), 7);
        assert_eq!(p.desconhecidos(), vec![0x6000_0a00]);
        p.escrever(0x6000_0800, 1, 0); // IO_MUX: genérico, mas conhecido
        assert_eq!(p.desconhecidos().len(), 1);
    }
}
