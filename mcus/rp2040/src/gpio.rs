//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/gpio-pin.ts`, `src/peripherals/io.ts` e
//! `src/peripherals/pads.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! Pinos GPIO (IO_BANK0 + PADS_BANK0) e pinos QSPI.
//!
//! A saída de cada pino vem do periférico escolhido no FUNCSEL. O barramento guarda, por função,
//! duas máscaras de 30 bits (nível e OE) em [`Saidas`]; o pino lê a da sua função.

pub const FUNCAO_SPI: u32 = 1;
pub const FUNCAO_UART: u32 = 2;
pub const FUNCAO_I2C: u32 = 3;
pub const FUNCAO_PWM: u32 = 4;
pub const FUNCAO_SIO: u32 = 5;
pub const FUNCAO_PIO0: u32 = 6;
pub const FUNCAO_PIO1: u32 = 7;

pub const IRQ_BORDA_ALTA: u32 = 1 << 3;
pub const IRQ_BORDA_BAIXA: u32 = 1 << 2;
pub const IRQ_NIVEL_ALTO: u32 = 1 << 1;
pub const IRQ_NIVEL_BAIXO: u32 = 1;

/// Valor de reset do registrador de pad de cada GPIO (`PADS_BANK0.GPIOx`): 0x56
/// (entrada ligada, 4 mA, schmitt, pull-down).
pub const PAD_PADRAO: u32 = 0x56;

/// Saída e OE de cada função (índice = FUNCSEL, 0 a 9), uma máscara de 30 bits por função.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Saidas {
    pub nivel: [u32; 10],
    pub oe: [u32; 10],
}

impl Saidas {
    fn bit(mascaras: &[u32; 10], funcao: u32, pino: u8) -> bool {
        mascaras
            .get(funcao as usize)
            .is_some_and(|m| m & (1 << pino) != 0)
    }
}

/// O que o circuito enxerga no pino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoPino {
    Baixo,
    Alto,
    Entrada,
    EntradaPullUp,
    EntradaPullDown,
    /// Pull-up e pull-down juntos: o pad segura o último nível.
    EntradaBusKeeper,
}

/// Mudança de estado de um pino de saída, com o instante (ps desde o início).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventoPino {
    pub pino: u8,
    pub estado: EstadoPino,
    pub tempo_ps: u64,
}

fn sobrepor(valor: bool, tipo: u32) -> bool {
    match tipo {
        0 => valor,
        1 => !valor,
        2 => false,
        _ => true,
    }
}

/// Um pino. A saída vem da função escolhida (ver [`Saidas`]).
#[derive(Debug, Clone)]
pub struct Pino {
    pub indice: u8,
    pub ctrl: u32,
    pub pad: u32,
    /// Interrupção habilitada/forçada para o núcleo 0 (`PROC0_INTE/INTF`).
    pub irq_habilita: u32,
    pub irq_forca: u32,
    /// O mesmo para o núcleo 1 (`PROC1_INTE/INTF`).
    pub irq_habilita1: u32,
    pub irq_forca1: u32,
    pub irq_status: u32,
    entrada_bruta: bool,
    ultimo: EstadoPino,
}

impl Pino {
    pub fn novo(indice: u8) -> Self {
        Pino {
            indice,
            ctrl: 0x1f, // função nula
            pad: PAD_PADRAO,
            irq_habilita: 0,
            irq_forca: 0,
            irq_habilita1: 0,
            irq_forca1: 0,
            irq_status: 0,
            entrada_bruta: false,
            ultimo: EstadoPino::EntradaPullDown,
        }
    }

    /// Volta ao estado de reset (o bloco IO ou PADS foi resetado).
    pub fn reiniciar_io(&mut self) {
        self.ctrl = 0x1f;
        self.irq_habilita = 0;
        self.irq_forca = 0;
        self.irq_habilita1 = 0;
        self.irq_forca1 = 0;
        self.irq_status = 0;
    }

    pub fn reiniciar_pad(&mut self) {
        self.pad = PAD_PADRAO;
    }

    pub fn funcao(&self) -> u32 {
        self.ctrl & 0x1f
    }
    pub fn pull_up(&self) -> bool {
        self.pad & 8 != 0
    }
    pub fn pull_down(&self) -> bool {
        self.pad & 4 != 0
    }
    pub fn entrada_habilitada(&self) -> bool {
        self.pad & 0x40 != 0
    }
    pub fn saida_desabilitada(&self) -> bool {
        self.pad & 0x80 != 0
    }
    fn sobrepor_saida(&self) -> u32 {
        (self.ctrl >> 8) & 3
    }
    fn sobrepor_oe(&self) -> u32 {
        (self.ctrl >> 12) & 3
    }
    fn sobrepor_entrada(&self) -> u32 {
        (self.ctrl >> 16) & 3
    }
    fn sobrepor_irq(&self) -> u32 {
        (self.ctrl >> 28) & 3
    }

    pub fn interrupcao_bruta(&self) -> bool {
        (self.irq_status & self.irq_habilita) | self.irq_forca != 0
    }
    pub fn valor_irq(&self) -> bool {
        sobrepor(self.interrupcao_bruta(), self.sobrepor_irq())
    }
    /// Pedido de interrupção do pino para o núcleo `nucleo`.
    pub fn valor_irq_nucleo(&self, nucleo: usize) -> bool {
        if nucleo == 0 {
            return self.valor_irq();
        }
        let bruta = (self.irq_status & self.irq_habilita1) | self.irq_forca1 != 0;
        sobrepor(bruta, self.sobrepor_irq())
    }
    pub fn valor_entrada(&self) -> bool {
        sobrepor(
            self.entrada_bruta && self.entrada_habilitada(),
            self.sobrepor_entrada(),
        )
    }

    /// Saída do periférico ligado ao pino pelo FUNCSEL.
    fn oe_bruto(&self, s: &Saidas) -> bool {
        Saidas::bit(&s.oe, self.funcao(), self.indice)
    }
    fn saida_bruta(&self, s: &Saidas) -> bool {
        Saidas::bit(&s.nivel, self.funcao(), self.indice)
    }
    pub fn oe(&self, s: &Saidas) -> bool {
        sobrepor(self.oe_bruto(s), self.sobrepor_oe())
    }
    pub fn saida(&self, s: &Saidas) -> bool {
        sobrepor(self.saida_bruta(s), self.sobrepor_saida())
    }

    /// Registrador STATUS do pino (seção 2.19.6 do datasheet).
    pub fn status(&self, s: &Saidas) -> u32 {
        (if self.valor_irq() { 1 << 26 } else { 0 })
            | (if self.interrupcao_bruta() { 1 << 24 } else { 0 })
            | (if self.valor_entrada() { 1 << 19 } else { 0 })
            | (if self.entrada_bruta { 1 << 17 } else { 0 })
            | (if self.oe(s) { 1 << 13 } else { 0 })
            | (if self.oe_bruto(s) { 1 << 12 } else { 0 })
            | (if self.saida(s) { 1 << 9 } else { 0 })
            | (if self.saida_bruta(s) { 1 << 8 } else { 0 })
    }

    /// Estado visto de fora (para o circuito).
    pub fn estado(&self, s: &Saidas) -> EstadoPino {
        if self.oe(s) {
            if self.saida(s) {
                EstadoPino::Alto
            } else {
                EstadoPino::Baixo
            }
        } else if self.pull_down() && self.pull_up() {
            EstadoPino::EntradaBusKeeper
        } else if self.pull_down() {
            EstadoPino::EntradaPullDown
        } else if self.pull_up() {
            EstadoPino::EntradaPullUp
        } else {
            EstadoPino::Entrada
        }
    }

    pub fn nivel_entrada_bruto(&self) -> bool {
        self.entrada_bruta
    }

    /// O circuito aplica um nível no pino.
    pub fn definir_entrada(&mut self, valor: bool) {
        self.entrada_bruta = valor;
        if valor && self.entrada_habilitada() {
            self.irq_status |= IRQ_BORDA_ALTA | IRQ_NIVEL_ALTO;
            self.irq_status &= !IRQ_NIVEL_BAIXO;
        } else {
            self.irq_status |= IRQ_BORDA_BAIXA | IRQ_NIVEL_BAIXO;
            self.irq_status &= !IRQ_NIVEL_ALTO;
        }
    }

    pub fn reavaliar_entrada(&mut self) {
        self.definir_entrada(self.entrada_bruta);
    }

    /// Escrever 1 em INTR limpa as bordas.
    pub fn limpar_bordas(&mut self, valor: u32) {
        if valor & IRQ_BORDA_BAIXA != 0 {
            self.irq_status &= !IRQ_BORDA_BAIXA;
        }
        if valor & IRQ_BORDA_ALTA != 0 {
            self.irq_status &= !IRQ_BORDA_ALTA;
        }
    }

    /// Compara com o último estado publicado; devolve o novo se mudou.
    pub fn mudou(&mut self, s: &Saidas) -> Option<EstadoPino> {
        let atual = self.estado(s);
        if atual != self.ultimo {
            self.ultimo = atual;
            Some(atual)
        } else {
            None
        }
    }
}

/// Todos os pinos: 30 GPIO e 6 do QSPI.
#[derive(Debug, Clone)]
pub struct Gpio {
    pub pinos: Vec<Pino>,
    pub qspi: Vec<Pino>,
}

impl Default for Gpio {
    fn default() -> Self {
        Self::novo()
    }
}

impl Gpio {
    pub fn novo() -> Self {
        let mut qspi: Vec<Pino> = (0..6).map(Pino::novo).collect();
        // QSPI_SS tem pull-up na placa: em nível baixo a bootrom entraria no modo USB (BOOTSEL).
        qspi[1].entrada_bruta = true;
        Gpio {
            pinos: (0..30).map(Pino::novo).collect(),
            qspi,
        }
    }

    /// Máscara dos pinos cuja entrada está em nível alto (registrador `GPIO_IN`).
    pub fn valores_entrada(&self) -> u32 {
        self.pinos
            .iter()
            .enumerate()
            .fold(0, |m, (i, p)| m | (u32::from(p.valor_entrada()) << i))
    }

    pub fn valores_entrada_qspi(&self) -> u32 {
        self.qspi
            .iter()
            .enumerate()
            .fold(0, |m, (i, p)| m | (u32::from(p.valor_entrada()) << i))
    }

    /// Alguma linha do IO_BANK0 pede interrupção ao núcleo 0?
    pub fn irq_io(&self) -> bool {
        self.pinos.iter().any(Pino::valor_irq)
    }

    /// Alguma linha do IO_BANK0 pede interrupção ao núcleo `nucleo`?
    pub fn irq_io_nucleo(&self, nucleo: usize) -> bool {
        self.pinos.iter().any(|p| p.valor_irq_nucleo(nucleo))
    }

    pub fn ler_io(&self, off: u32, s: &Saidas) -> u32 {
        if off <= 0xec {
            let p = &self.pinos[(off >> 3) as usize];
            return if off & 4 != 0 { p.ctrl } else { p.status(s) };
        }
        if (0xf0..=0x15c).contains(&off) {
            let inicio = ((off & 0xf) * 2) as usize;
            let reg = off & !0xf;
            let mut r = 0u32;
            for i in (0..8).rev() {
                let Some(p) = self.pinos.get(i + inicio) else {
                    continue;
                };
                r <<= 4;
                r |= match reg {
                    0xf0 => p.irq_status,
                    0x100 => p.irq_habilita,
                    0x110 => p.irq_forca,
                    0x120 => (p.irq_status & p.irq_habilita) | p.irq_forca,
                    0x130 => p.irq_habilita1,
                    0x140 => p.irq_forca1,
                    0x150 => (p.irq_status & p.irq_habilita1) | p.irq_forca1,
                    _ => 0,
                };
            }
            return r;
        }
        0
    }

    pub fn escrever_io(&mut self, off: u32, valor: u32, bruto: u32) {
        if off <= 0xec {
            if off & 4 != 0 {
                self.pinos[(off >> 3) as usize].ctrl = valor;
            }
            return;
        }
        if (0xf0..=0x15c).contains(&off) {
            let inicio = ((off & 0xf) * 2) as usize;
            let reg = off & !0xf;
            for i in 0..8usize {
                let Some(p) = self.pinos.get_mut(i + inicio) else {
                    continue;
                };
                let v = (valor >> (i * 4)) & 0xf;
                let b = (bruto >> (i * 4)) & 0xf;
                match reg {
                    0xf0 => p.limpar_bordas(b),
                    0x100 => p.irq_habilita = v,
                    0x110 => p.irq_forca = v,
                    0x130 => p.irq_habilita1 = v,
                    0x140 => p.irq_forca1 = v,
                    _ => {}
                }
            }
        }
    }

    pub fn ler_pads(&self, off: u32, qspi: bool) -> u32 {
        let (primeiro, ultimo) = if qspi { (4, 0x18) } else { (4, 0x78) };
        if off >= primeiro && off <= ultimo {
            let i = ((off - 4) >> 2) as usize;
            let lista = if qspi { &self.qspi } else { &self.pinos };
            return lista.get(i).map_or(0, |p| p.pad);
        }
        0
    }

    /// Devolve o índice do pino mudado, para o chamador publicar o evento.
    pub fn escrever_pads(&mut self, off: u32, valor: u32, qspi: bool) -> Option<usize> {
        let ultimo = if qspi { 0x18 } else { 0x78 };
        if (4..=ultimo).contains(&off) {
            let i = ((off - 4) >> 2) as usize;
            let lista = if qspi {
                &mut self.qspi
            } else {
                &mut self.pinos
            };
            if let Some(p) = lista.get_mut(i) {
                let antes = p.entrada_habilitada();
                p.pad = valor;
                if antes != p.entrada_habilitada() {
                    p.reavaliar_entrada();
                }
                return Some(i);
            }
        }
        None
    }
}
