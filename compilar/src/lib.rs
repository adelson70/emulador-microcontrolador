//! Compilar Arduino com o `arduino-cli` baixado sob demanda (D9, fase 2).
//!
//! - `ferramentas`: baixa o arduino-cli e o mklittlefs (versão fixada, SHA-256 conferido).
//! - `nucleo`: núcleo e versão por projeto, cada um numa pasta isolada (E1).
//! - `compilacao`: o pedido, a execução, os artefatos e o uso de flash/RAM (E3).
//! - `dicas`: erros comuns em pt-BR (migração ESP32 2.x→3.x, caixa de `#include`, biblioteca
//!   faltando) (E1, E2).
//! - `littlefs`: imagem LittleFS a partir de `data/`.
//!
//! Funciona igual em Windows e Linux (docs/11). Os downloads usam o `curl` e o `tar` do sistema.

pub mod arduino;
pub mod baixar;
pub mod compilacao;
pub mod dados;
pub mod dicas;
pub mod ferramentas;
pub mod littlefs;
pub mod nucleo;

pub use compilacao::{compilar, Artefato, Pedido, Resultado, TipoArtefato, Uso, FQBN_PADRAO};
pub use dicas::{Dica, Gravidade, Mensagem};
pub use nucleo::Nucleo;
