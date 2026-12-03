//! Erros comuns do trait [`Microcontrolador`](crate::Microcontrolador).

use crate::PinoId;
use std::fmt;

/// Falha numa operação do microcontrolador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Erro {
    /// Firmware recusado (formato, tamanho, imagem inválida).
    Firmware(String),
    /// O chip não tem esse pino (ou ele não faz o que foi pedido, como ADC num pino digital).
    PinoInexistente(PinoId),
    /// O chip não tem essa UART.
    PortaInexistente(u8),
    /// O chip tem a função, mas esta versão do emulador ainda não a expõe.
    NaoSuportado(String),
    /// Operação fora de hora (ex.: trocar o firmware com o chip já rodando).
    Estado(String),
    /// Falha de arquivo (flash persistente).
    Arquivo(String),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Firmware(m) | Erro::Estado(m) | Erro::Arquivo(m) => f.write_str(m),
            Erro::PinoInexistente(p) => write!(f, "o chip não tem o pino {p}"),
            Erro::PortaInexistente(n) => write!(f, "o chip não tem a UART{n}"),
            Erro::NaoSuportado(m) => write!(f, "ainda não suportado: {m}"),
        }
    }
}

impl std::error::Error for Erro {}
