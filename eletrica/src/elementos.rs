//! Tipos públicos do circuito e os elementos guardados na netlist.

use crate::botao::Botao;

/// Nó elétrico. `No::GND` (0) é a referência e existe em todo circuito.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct No(pub usize);

impl No {
    pub const GND: No = No(0);
}

/// Identificador de um elemento (resistor, LED, pino…), devolvido ao adicioná-lo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub usize);

/// Cor do LED; define a queda de tensão direta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cor {
    Vermelho,
    Laranja,
    Amarelo,
    Verde,
    Azul,
    Branco,
}

impl Cor {
    /// Queda de tensão direta típica, em volts.
    pub fn queda_v(self) -> f64 {
        match self {
            Cor::Vermelho | Cor::Laranja => 2.0,
            Cor::Amarelo => 2.1,
            Cor::Verde => 2.2,
            Cor::Azul | Cor::Branco => 3.0,
        }
    }
}

/// Modo de um pino de microcontrolador.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModoPino {
    /// Alta impedância: não dirige nem puxa nada (e não gera aviso de flutuante).
    AltaImpedancia,
    /// Entrada sem pull: lê o que houver; se nada liga o nó a uma fonte, está flutuante.
    Entrada,
    EntradaPullUp,
    EntradaPullDown,
    /// Saída push-pull (`true` = nível alto).
    Saida(bool),
    /// Dreno aberto: em `false` puxa para GND, em `true` solta o nó.
    SaidaDrenoAberto(bool),
}

/// Nível lógico lido por uma entrada (limiares do ESP32: 25% e 75% de Vdd).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nivel {
    Baixo,
    Alto,
    /// Entre os limiares (divisor, pot no meio): leitura incerta.
    Indefinido,
    /// Nenhuma fonte alcança o nó: o valor lido seria ruído.
    Flutuante,
}

/// Região de operação do transistor NPN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoTransistor {
    Corte,
    Ativo,
    Saturado,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TipoResistor {
    Fixo,
    Ldr,
    Ntc,
}

#[derive(Clone, Debug)]
pub(crate) struct Pino {
    pub no: usize,
    pub vdd: f64,
    pub rsaida: f64,
    pub rpull: f64,
    pub modo: ModoPino,
    pub ultimo: Nivel,
}

#[derive(Clone, Debug)]
pub(crate) enum Elemento {
    Removido,
    Resistor {
        a: usize,
        b: usize,
        ohms: f64,
        tipo: TipoResistor,
    },
    Fio {
        a: usize,
        b: usize,
    },
    Fonte {
        no: usize,
        volts: f64,
    },
    Pino(Pino),
    Led {
        anodo: usize,
        catodo: usize,
        vf: f64,
        rs: f64,
        ligado: bool,
    },
    Botao(Botao),
    Pot {
        a: usize,
        cursor: usize,
        b: usize,
        ohms: f64,
        pos: f64,
    },
    Npn {
        c: usize,
        b: usize,
        e: usize,
        beta: f64,
        estado: EstadoTransistor,
        ib: f64,
    },
    Nmos {
        d: usize,
        g: usize,
        s: usize,
        vth: f64,
        rds_on: f64,
        ligado: bool,
    },
}
