//! Núcleo comum de todos os microcontroladores emulados (D1).
//!
//! Cada família (`mcus/esp32`, `mcus/avr`, `mcus/rp2040`…) implementa o trait
//! [`Microcontrolador`]. Quem usa o chip (laboratório, circuito, linha de comando) conversa só
//! com este trait e com os tipos daqui: não precisa saber qual família está por baixo.
//!
//! - [`tempo`]: o relógio emulado único (D13): [`Instante`] e [`Relogio`].
//! - [`pino`]: pinos, níveis e eventos datados.
//! - [`firmware`]: formatos de firmware aceitos.
//!
//! Este crate não tem dependências e não faz E/S.

pub mod erro;
pub mod firmware;
pub mod microcontrolador;
pub mod pino;
pub mod tempo;

pub use erro::Erro;
pub use firmware::{Firmware, FormatoFirmware};
pub use microcontrolador::{Estado, InfoMcu, Microcontrolador, PlacaInfo};
pub use pino::{EventoPino, Nivel, PinoId};
pub use tempo::{Instante, Relogio};
