//! Rádio virtual (fase 4): o "ar" compartilhado entre os dispositivos do laboratório.
//!
//! - `Ar`: posições no Mapa, quem escuta qual canal, transmissões; decide alcance (perda de
//!   percurso pela distância), colisão e perda sorteada, e devolve as `Entrega`s.
//! - `Canal` / `Modulacao`: LoRa (SF, largura, palavra de sincronismo), GFSK do nRF24, BLE.
//! - `tempo`: tempo no ar de cada tipo de quadro (LoRa pela fórmula do SX1276, nRF24, BLE).
//! - `ble`: anúncio e varredura BLE entre dispositivos (L5), em fotografia.
//!
//! Sem dependências. As peças de rádio (SX1276, nRF24L01+) ficam em `pecas::radio` e falam
//! com o ar por `EventoAr` e `Entrega`. Veja `docs/progresso/f4-radio.md`.

mod ar;
pub mod ble;
mod canal;
pub mod propagacao;
pub mod tempo;

pub use ar::{Ar, ConfigAr, Descarte, Entrega, Estatistica, EventoAr, IdRadio, Motivo};
pub use canal::{Canal, Modulacao};

/// Tempo emulado em nanossegundos (o mesmo `Ns` do crate `pecas`).
pub type Ns = u64;
