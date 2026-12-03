//! Avisos que o solver produz depois de cada cálculo.

use crate::elementos::{Id, No};

#[derive(Clone, Debug, PartialEq)]
pub enum Aviso {
    /// Duas fontes de tensões diferentes ligadas ao mesmo nó (ex.: 3V3 em GND).
    Curto {
        no: No,
        tensao_a: f64,
        tensao_b: f64,
    },
    /// Pino de saída fornecendo/drenando mais que o limite (40 mA).
    SobrecorrentePino { pino: Id, corrente_a: f64 },
    /// LED acima da corrente máxima (30 mA): sem resistor limitador.
    SobrecorrenteLed { led: Id, corrente_a: f64 },
    /// Fonte fornecendo mais que o limite (1 A).
    SobrecorrenteFonte { fonte: Id, corrente_a: f64 },
    /// Entrada recebendo tensão fora de 0..Vdd (ex.: 5 V em pino de 3,3 V).
    TensaoExcessiva { pino: Id, tensao: f64 },
    /// Entrada sem pull e sem nada ligado: leitura incerta.
    EntradaFlutuante { pino: Id },
    /// A iteração dos estados não estabilizou; o resultado é aproximado.
    NaoConvergiu,
}

impl Aviso {
    /// `erro`, `alerta` ou `info` (mesmos níveis do assistente de montagem do laboratório).
    pub fn nivel(&self) -> &'static str {
        match self {
            Aviso::Curto { .. } | Aviso::SobrecorrenteLed { .. } => "erro",
            Aviso::SobrecorrentePino { .. }
            | Aviso::SobrecorrenteFonte { .. }
            | Aviso::TensaoExcessiva { .. }
            | Aviso::NaoConvergiu => "alerta",
            Aviso::EntradaFlutuante { .. } => "info",
        }
    }

    pub fn mensagem(&self) -> String {
        match self {
            Aviso::Curto {
                tensao_a, tensao_b, ..
            } => format!(
                "Curto: fontes de {tensao_a:.1} V e {tensao_b:.1} V ligadas no mesmo ponto."
            ),
            Aviso::SobrecorrentePino { corrente_a, .. } => format!(
                "Pino com {:.0} mA (limite 40 mA): falta um resistor ou há saídas em conflito.",
                corrente_a.abs() * 1000.0
            ),
            Aviso::SobrecorrenteLed { corrente_a, .. } => format!(
                "LED com {:.0} mA (máximo 30 mA): use um resistor em série.",
                corrente_a * 1000.0
            ),
            Aviso::SobrecorrenteFonte { corrente_a, .. } => {
                format!(
                    "Fonte fornecendo {:.1} A: provável curto.",
                    corrente_a.abs()
                )
            }
            Aviso::TensaoExcessiva { tensao, .. } => {
                format!("Entrada recebendo {tensao:.1} V, fora da faixa do pino.")
            }
            Aviso::EntradaFlutuante { .. } => {
                "Entrada flutuante: ligue a algo ou use pull-up/pull-down.".to_string()
            }
            Aviso::NaoConvergiu => "O cálculo do circuito não estabilizou.".to_string(),
        }
    }
}
