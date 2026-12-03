//! Gravar e reproduzir sessões do laboratório (O5) e modo aula com correção automática (O8).
//!
//! - [`Ensaio`]: laboratório + chips num relógio emulado único (D13), sem threads. Cada comando
//!   (`{"acao": ...}`, o mesmo da interface e do MCP) entra num instante emulado exato; pinos,
//!   peças e serial são observados numa grade fixa. Tudo vira uma [`Gravacao`].
//! - [`Gravacao`]: arquivo `*.sessao.json` (laboratório inicial, entradas, eventos, estado final).
//! - [`reproduzir`]: reaplica a gravação e confere eventos e estado final.
//! - [`aula`]: [`Roteiro`] em JSON (enunciado + checagens), [`corrigir`] e [`Relatorio`].
//!
//! A ligação com o servidor, o MCP e a interface fica para depois (ver
//! `docs/progresso/f5-sessao-aula.md`).

pub mod aula;
pub mod ensaio;
pub mod gravacao;
pub mod reproducao;

pub use aula::{
    corrigir, corrigir_executando, corrigir_gravacao, Checagem, ItemRelatorio, Regra, Relatorio,
    Roteiro,
};
pub use ensaio::{Ensaio, Fabrica, FabricaArquivos, Saida};
pub use gravacao::{Entrada, Evento, Gravacao, PinoObservado};
pub use reproducao::{reproduzir, Reproducao};
