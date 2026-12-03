//! Medição de desempenho do emulador (fase 1, docs/13 e docs/desempenho/).
//!
//! Sem dependência pesada e sem `cargo bench` externo (criterion): o harness é nosso, porque
//! precisamos de três coisas que ele não dá de graça: tempo emulado × tempo real, memória
//! residente do processo e comparação com `docs/desempenho/linha-de-base.json`.
//!
//! - [`cenarios`]: o que se mede (ESP32 ocioso, IoT, 100% de CPU, boot, memória, paralelo;
//!   1000 comandos e DHCP com 100 dispositivos no laboratório).
//! - [`relatorio`]: resultado em JSON, comparação com a linha de base e texto para o terminal.
//! - [`memoria`]: memória residente do processo (Windows e Linux).
//! - [`firmware_laco`]: imagem mínima de bootloader que roda um laço infinito (100% de CPU).

pub mod cenarios;
pub mod firmware_laco;
pub mod memoria;
pub mod relatorio;
