//! Execução do firmware no laboratório (fase 3).
//!
//! - [`mcu`]: o que a execução precisa de um chip (`McuLigado`) e os adaptadores [`avr::Avr`],
//!   [`rp2040::Pico`] e [`esp32::Esp32Ligado`] para o trait `nucleo::Microcontrolador`.
//! - [`bancada`]: o chip ligado à netlist do laboratório (solver `eletrica` + modelos de `pecas`).
//! - [`sessao`]: a bancada numa thread com o relógio emulado, comandos e estado publicado.
//! - [`firmware`]: ler firmware de arquivo, pasta de build ou base64 e criar o chip.
//! - [`rede_lab`]: a rede do laboratório (crate `rede`) ligada às sessões: o Wi-Fi do ESP32 troca
//!   quadros com os outros dispositivos, e o modo Simulação segura os pacotes para o passo a passo.
//!
//! O `servidor` guarda as sessões ([`Execucoes`]); o MCP e a interface usam o mesmo caminho.

pub mod avr;
pub mod bancada;
pub mod base64;
pub mod esp32;
pub mod firmware;
pub mod mcu;
pub mod rede_lab;
pub mod rp2040;
pub mod sessao;

pub use bancada::Bancada;
pub use firmware::{criar_mcu, criar_mcu_com_mac, criar_por_chip, ler_firmware, FirmwareLido};
pub use mcu::{EventoModo, McuLigado, ModoMcu};
pub use rede_lab::{ConfigWifi, RedeLaboratorio, Transporte};
pub use sessao::{EstadoSessao, InfoSessao, Sessao};
