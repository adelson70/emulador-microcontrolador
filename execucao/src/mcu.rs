//! O que a execução precisa de um microcontrolador além do trait `Microcontrolador`: a direção
//! de cada pino (saída com nível, entrada, entrada com pull). É o que liga o pino do chip ao
//! solver elétrico: um pino que o firmware dirige vira uma saída no circuito, e um que ele lê
//! recebe o nível que o circuito resolver.

use nucleo::{Estado, EventoPino, Instante, Microcontrolador, Nivel, PinoId};

/// Como o chip está usando um pino agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoMcu {
    /// Entrada sem pull (alta impedância).
    Entrada,
    EntradaPullUp,
    EntradaPullDown,
    /// Saída em nível alto (`true`) ou baixo.
    Saida(bool),
}

impl ModoMcu {
    pub fn eh_saida(self) -> bool {
        matches!(self, ModoMcu::Saida(_))
    }

    pub fn texto(self) -> &'static str {
        match self {
            ModoMcu::Entrada => "entrada",
            ModoMcu::EntradaPullUp => "entrada_pull_up",
            ModoMcu::EntradaPullDown => "entrada_pull_down",
            ModoMcu::Saida(_) => "saida",
        }
    }
}

/// O chip mudou o modo (ou o nível, se for saída) de um pino em `t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventoModo {
    pub t: Instante,
    pub pino: PinoId,
    pub modo: ModoMcu,
}

/// Um microcontrolador que a execução sabe ligar ao circuito.
///
/// `eventos_modo` e `Microcontrolador::eventos_pino` consomem a mesma fila: use só um dos dois.
pub trait McuLigado: Microcontrolador {
    /// Mudanças de modo/nível dos pinos desde a última chamada, em ordem de tempo.
    fn eventos_modo(&mut self) -> Vec<EventoModo>;

    /// Modo atual do pino. Pino que o chip não tem: `Entrada`.
    fn modo_atual(&self, pino: PinoId) -> ModoMcu;

    /// Tensão lógica dos pinos do chip, em volts.
    fn vdd(&self) -> f64;

    /// O chip tem rádio Wi-Fi que a rede do laboratório sabe ligar (só o ESP32, hoje).
    fn tem_wifi(&self) -> bool {
        false
    }

    /// Liga o AP virtual do chip à rede do laboratório (`ssid=..,psk=..`, formato do esp32sim).
    /// Os quadros Ethernet passam a sair por `rede_quadros_enviados` e a entrar por
    /// `rede_receber_quadro`.
    fn rede_ligar(&mut self, _config: &str) -> Result<(), String> {
        Err("este microcontrolador não tem Wi-Fi".into())
    }

    /// Quadros Ethernet que o firmware enviou desde a última chamada.
    fn rede_quadros_enviados(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// Entrega um quadro Ethernet da rede ao firmware.
    fn rede_receber_quadro(&mut self, _quadro: &[u8]) -> Result<(), String> {
        Err("este microcontrolador não tem Wi-Fi".into())
    }

    /// Quadros WS2812 que um periférico (RMT do ESP32) mandou desde a última chamada, já em
    /// cores `[R, G, B]` por LED, com o pino de saída. Quem só mexe no pino devolve vazio.
    fn quadros_ws2812(&mut self) -> Vec<(PinoId, Vec<[u8; 3]>)> {
        Vec::new()
    }
}

/// Converte eventos de modo em eventos de nível do trait (só as saídas).
pub(crate) fn so_saidas(eventos: Vec<EventoModo>) -> Vec<EventoPino> {
    eventos
        .into_iter()
        .filter_map(|e| match e.modo {
            ModoMcu::Saida(alto) => Some(EventoPino {
                pino: e.pino,
                nivel: Nivel::from(alto),
                t: e.t,
            }),
            _ => None,
        })
        .collect()
}

/// `Estado` quando o chip não para nunca.
pub(crate) fn rodando() -> Estado {
    Estado::Rodando
}
