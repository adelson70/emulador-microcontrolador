//! GPIO das portas B, C e D, com eventos datados em ciclos de CPU.
//!
//! Portado do modelo `AVRIOPort` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES), com
//! duas diferenças: (1) cada mudança vira um `EventoGpio` com o ciclo em que aconteceu, em vez de
//! chamar ouvintes; (2) uma entrada que ninguém dirige lê o pull-up interno (PORT) em vez de
//! sempre 0.

/// Portas de E/S do AVR. O ATmega328P tem B, C e D; o ATmega2560 tem de A a L (sem I).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Porta {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    J,
    K,
    L,
}

impl Porta {
    /// Todas as letras, na ordem do datasheet do ATmega2560.
    pub const TODAS: [Porta; 11] = [
        Porta::A,
        Porta::B,
        Porta::C,
        Porta::D,
        Porta::E,
        Porta::F,
        Porta::G,
        Porta::H,
        Porta::J,
        Porta::K,
        Porta::L,
    ];

    /// Posição da letra (A = 0 … L = 10). Não é o índice da porta dentro de um chip.
    pub fn indice(self) -> usize {
        self as usize
    }

    pub fn do_indice(i: usize) -> Porta {
        Porta::TODAS[i]
    }

    pub fn letra(self) -> char {
        b"ABCDEFGHJKL"[self as usize] as char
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
    /// Bits cujo valor de saída um periférico (SPI, TWI) dirige no lugar de PORT.
    pub per_valor_m: u8,
    pub per_valor: u8,
    /// Bits cuja direção um periférico (TWI, dreno aberto) dirige no lugar de DDR.
    pub per_ddr_m: u8,
    pub per_ddr: u8,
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
            per_valor_m: 0,
            per_valor: 0,
            per_ddr_m: 0,
            per_ddr: 0,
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

/// Pinos do Arduino Mega 2560: D0–D53 e A0–A15 (números 54 a 69). Tabela conferida com o
/// `pins_arduino.h` da variante `mega` do núcleo arduino:avr 1.8.8 (fato de hardware).
#[rustfmt::skip]
const MEGA: [(Porta, u8); 70] = {
    use Porta::*;
    [
        (E, 0), (E, 1), (E, 4), (E, 5), (G, 5), (E, 3), (H, 3), (H, 4), (H, 5), (H, 6), // D0–D9
        (B, 4), (B, 5), (B, 6), (B, 7), (J, 1), (J, 0), (H, 1), (H, 0), (D, 3), (D, 2), // D10–D19
        (D, 1), (D, 0), (A, 0), (A, 1), (A, 2), (A, 3), (A, 4), (A, 5), (A, 6), (A, 7), // D20–D29
        (C, 7), (C, 6), (C, 5), (C, 4), (C, 3), (C, 2), (C, 1), (C, 0), (D, 7), (G, 2), // D30–D39
        (G, 1), (G, 0), (L, 7), (L, 6), (L, 5), (L, 4), (L, 3), (L, 2), (L, 1), (L, 0), // D40–D49
        (B, 3), (B, 2), (B, 1), (B, 0), // D50–D53
        (F, 0), (F, 1), (F, 2), (F, 3), (F, 4), (F, 5), (F, 6), (F, 7), // A0–A7
        (K, 0), (K, 1), (K, 2), (K, 3), (K, 4), (K, 5), (K, 6), (K, 7), // A8–A15
    ]
};

/// Mapeamento dos pinos do Arduino Mega 2560 (D0–D69; A0 = 54) para a porta do ATmega2560.
pub fn pino_arduino_mega(numero: u8) -> Option<(Porta, u8)> {
    MEGA.get(numero as usize).copied()
}

/// Número do pino do Arduino Mega para (porta, bit), o inverso de `pino_arduino_mega`.
pub fn numero_arduino_mega(porta: Porta, bit: u8) -> Option<u8> {
    MEGA.iter()
        .position(|&p| p == (porta, bit))
        .map(|n| n as u8)
}
