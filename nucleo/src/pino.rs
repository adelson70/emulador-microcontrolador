//! Pinos: identificador, nível lógico e eventos datados.

use crate::Instante;
use std::fmt;

/// Número de um pino do chip (GPIO do ESP32, PORTx do AVR…). O significado do número é da
/// família; o circuito liga pinos pelo `PinoId` que a placa informa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PinoId(pub u16);

impl fmt::Display for PinoId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GPIO{}", self.0)
    }
}

/// Nível lógico de um pino digital.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Nivel {
    Baixo,
    Alto,
}

impl From<bool> for Nivel {
    fn from(alto: bool) -> Self {
        if alto {
            Nivel::Alto
        } else {
            Nivel::Baixo
        }
    }
}

impl From<Nivel> for bool {
    fn from(n: Nivel) -> bool {
        n == Nivel::Alto
    }
}

/// Mudança de nível de um pino, com o instante emulado em que ocorreu.
///
/// Vale tanto para o que o firmware escreveu (saída) quanto para o que o circuito aplicou de
/// fora; a ordem é a do relógio emulado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoPino {
    pub pino: PinoId,
    pub nivel: Nivel,
    pub t: Instante,
}
