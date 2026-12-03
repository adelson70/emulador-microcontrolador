//! Solver elétrico do emulador (D6).
//!
//! A bancada vira uma **netlist**: nós ([`No`]) e elementos ([`Id`]) — resistor, fio, fonte,
//! pino de microcontrolador, LED, botão, potenciômetro, LDR/NTC, transistor NPN e MOSFET-N.
//! [`Circuito::resolver`] calcula a tensão de cada nó por análise nodal (eliminação de Gauss) e
//! trata as peças não lineares (LED, transistor) por iteração de estados.
//!
//! Uso típico, a cada evento de pino:
//!
//! ```
//! use eletrica::{Circuito, Cor, ModoPino, No};
//!
//! let mut c = Circuito::novo();
//! let v33 = c.no();
//! c.fonte(v33, 3.3);
//! let gpio = c.no();
//! let pino = c.pino(gpio, 3.3);
//! let meio = c.no();
//! c.resistor(gpio, meio, 220.0);
//! let led = c.led(meio, No::GND, Cor::Vermelho);
//!
//! c.definir_modo(pino, ModoPino::Saida(true)); // evento: firmware ligou o pino
//! c.resolver();                                // recalcula só porque algo mudou
//! assert!(c.led_aceso(led));
//! ```
//!
//! Regras de ouro: `resolver` só recalcula se algo mudou desde a última chamada; os métodos de
//! leitura (`tensao`, `corrente`, `nivel_pino`…) usam o resultado da última chamada.
//! Tempo (rebote do botão) entra por [`Circuito::avancar_ate`].

mod aviso;
mod botao;
mod circuito;
mod elementos;
mod solver;

pub mod sensores;

pub use aviso::Aviso;
pub use botao::Rebote;
pub use circuito::{Circuito, Limites};
pub use elementos::{Cor, EstadoTransistor, Id, ModoPino, Nivel, No};
