//! GPIO das portas B, C e D, com eventos datados em ciclos de CPU.
//!
//! Portado do modelo `AVRIOPort` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES), com
//! duas diferenças: (1) cada mudança vira um `EventoGpio` com o ciclo em que aconteceu, em vez de
//! chamar ouvintes; (2) uma entrada que ninguém dirige lê o pull-up interno (PORT) em vez de
//! sempre 0.

/// Portas de E/S do ATmega328P.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Porta {
    B,
    C,
    D,
}

impl Porta {
    pub const TODAS: [Porta; 3] = [Porta::B, Porta::C, Porta::D];

    /// 0 = B, 1 = C, 2 = D.
    pub fn indice(self) -> usize {
        match self {
            Porta::B => 0,
            Porta::C => 1,
            Porta::D => 2,
        }
    }

    pub fn do_indice(i: usize) -> Porta {
        Porta::TODAS[i]
    }

    pub fn letra(self) -> char {
        match self {
            Porta::B => 'B',
            Porta::C => 'C',
            Porta::D => 'D',
        }
    }
}

/// Estado elétrico de um pino, do ponto de vista de quem está do lado de fora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoPino {
    /// Saída em nível baixo.
    Baixo,
    /// Saída em nível alto.
    Alto,
    /// Entrada sem pull-up (alta impedância).
    Entrada,
    /// Entrada com o pull-up interno ligado.
    EntradaPullUp,
}

/// Mudança no que a porta está dirigindo (valor de saída ou direção).
///
/// `valor` é o que a porta coloca nos pinos: nos pinos de saída, o nível; nos de entrada, o bit
/// de PORT (1 = pull-up). Use `ddr` para saber quais pinos são saída.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoGpio {
    /// Ciclo de CPU em que a mudança valeu.
    pub ciclo: u64,
    pub porta: Porta,
    pub valor: u8,
    pub anterior: u8,
    pub ddr: u8,
}

impl EventoGpio {
    /// Nível do pino `pino` (0..=7) depois da mudança.
    pub fn nivel(&self, pino: u8) -> bool {
        self.valor & (1 << pino) != 0
    }

    /// O bit `pino` mudou de valor neste evento?
    pub fn mudou(&self, pino: u8) -> bool {
        (self.valor ^ self.anterior) & (1 << pino) != 0
    }

    /// O pino `pino` é saída depois da mudança?
    pub fn saida(&self, pino: u8) -> bool {
        self.ddr & (1 << pino) != 0
    }
}

/// Como um timer mexe no pino de saída de comparação (OCnx).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Override {
    Nenhum,
    Habilitar,
    Set,
    Clear,
    Toggle,
}

/// Estado interno de uma porta.
#[derive(Clone, Debug)]
pub(crate) struct EstadoPorta {
    /// Último valor dirigido (já com a sobreposição dos timers).
    pub ultimo_valor: u8,
    pub ultimo_ddr: u8,
    /// Nível imposto de fora, valendo só nos bits de `ext_ativo`.
    pub ext_valor: u8,
    pub ext_ativo: u8,
    pub ultimo_pin: u8,
    pub ov_mascara: u8,
    pub ov_valor: u8,
}

impl EstadoPorta {
    pub fn nova() -> Self {
        EstadoPorta {
            ultimo_valor: 0,
            ultimo_ddr: 0,
            ext_valor: 0,
            ext_ativo: 0,
            ultimo_pin: 0,
            ov_mascara: 0xFF,
            ov_valor: 0,
        }
    }
}

/// Mapeamento dos pinos do Arduino Uno/Nano para a porta do ATmega328P.
///
/// D0–D7 = PD0–PD7, D8–D13 = PB0–PB5, A0–A5 = PC0–PC5 (números 14 a 19).
pub fn pino_arduino(numero: u8) -> Option<(Porta, u8)> {
    match numero {
        0..=7 => Some((Porta::D, numero)),
        8..=13 => Some((Porta::B, numero - 8)),
        14..=19 => Some((Porta::C, numero - 14)),
        _ => None,
    }
}
