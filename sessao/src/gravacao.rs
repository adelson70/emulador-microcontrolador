//! Formato do arquivo de sessão gravada (`*.sessao.json`).
//!
//! Uma gravação guarda o laboratório do início, as **entradas** (comandos do laboratório e da
//! execução, cada um com o instante emulado em que foi aplicado) e as **saídas** observadas
//! (eventos de pino, de peça e de serial, também datados). Com o relógio emulado único (D13),
//! reaplicar as mesmas entradas nos mesmos instantes dá as mesmas saídas: é o que
//! [`reproduzir`](crate::reproduzir) confere.

use laboratorio::Laboratorio;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const FORMATO: &str = "emulador-microcontrolador/sessao";
pub const VERSAO_FORMATO: u32 = 1;

/// Passo padrão de observação: 1 ms emulado.
pub const PASSO_PADRAO_NS: u64 = 1_000_000;

/// Um comando aplicado num instante emulado. `comando` é o JSON do comando (o mesmo da
/// interface e do MCP: `{"acao": "...", ...}`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entrada {
    pub t_ns: u64,
    pub comando: Value,
}

/// Algo que a sessão observou, com o instante emulado.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Evento {
    /// Nível de um pino mudou (`None` = solto/indefinido).
    Pino {
        t_ns: u64,
        dispositivo: String,
        pino: String,
        nivel: Option<u8>,
    },
    /// O estado visível de uma peça mudou (LED aceso, servo no ângulo, texto do LCD…).
    Peca {
        t_ns: u64,
        dispositivo: String,
        peca: String,
        estado: Value,
    },
    /// O firmware escreveu na serial (UART0).
    Serial {
        t_ns: u64,
        dispositivo: String,
        texto: String,
    },
    /// Resultado de um comando (aceito ou recusado). Entra na comparação: um comando que
    /// falhou na gravação tem de falhar igual na reprodução.
    Resposta {
        t_ns: u64,
        acao: String,
        ok: bool,
        mensagem: String,
    },
    /// O chip parou (pânico, instrução inválida…).
    Parou {
        t_ns: u64,
        dispositivo: String,
        motivo: String,
    },
}

impl Evento {
    pub fn t_ns(&self) -> u64 {
        match self {
            Evento::Pino { t_ns, .. }
            | Evento::Peca { t_ns, .. }
            | Evento::Serial { t_ns, .. }
            | Evento::Resposta { t_ns, .. }
            | Evento::Parou { t_ns, .. } => *t_ns,
        }
    }
}

/// Um pino a observar mesmo sem fio na bancada (`pino_ler` a cada passo).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct PinoObservado {
    pub dispositivo: String,
    pub pino: String,
}

/// Sessão gravada.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Gravacao {
    pub formato: String,
    pub versao: u32,
    #[serde(default)]
    pub nome: String,
    /// Passo de observação (e de avanço do relógio) usado na gravação.
    pub passo_ns: u64,
    pub laboratorio_inicial: Laboratorio,
    #[serde(default)]
    pub observar: Vec<PinoObservado>,
    #[serde(default)]
    pub entradas: Vec<Entrada>,
    #[serde(default)]
    pub eventos: Vec<Evento>,
    /// Instante emulado em que a gravação terminou.
    #[serde(default)]
    pub fim_ns: u64,
    /// Laboratório no fim (para corrigir uma aula a partir da gravação).
    #[serde(default)]
    pub laboratorio_final: Option<Laboratorio>,
    /// Estado no fim: laboratório, estado de cada bancada, serial completa.
    #[serde(default)]
    pub estado_final: Value,
}

/// Teto do tempo emulado de uma gravação: 1 hora.
pub const TEMPO_MAXIMO_NS: u64 = 3_600 * 1_000_000_000;
/// Passo de observação aceito numa gravação lida de arquivo: 10 µs a 1 s.
pub const PASSO_MINIMO_NS: u64 = 10_000;
pub const PASSO_MAXIMO_NS: u64 = 1_000_000_000;
/// Teto de passos do relógio ao reproduzir.
pub const PASSOS_MAXIMOS: u64 = 10_000_000;

impl Gravacao {
    /// Gravação vazia a partir de um laboratório. O servidor pode usar isto direto
    /// ([`registrar_comando`](Self::registrar_comando), [`registrar_evento`](Self::registrar_evento));
    /// o [`Ensaio`](crate::Ensaio) já grava sozinho.
    pub fn nova(laboratorio_inicial: Laboratorio, passo_ns: u64) -> Gravacao {
        Gravacao {
            formato: FORMATO.to_string(),
            versao: VERSAO_FORMATO,
            nome: laboratorio_inicial.nome.clone(),
            passo_ns: passo_ns.max(1),
            laboratorio_inicial,
            observar: vec![],
            entradas: vec![],
            eventos: vec![],
            fim_ns: 0,
            laboratorio_final: None,
            estado_final: Value::Null,
        }
    }

    pub fn registrar_comando(&mut self, t_ns: u64, comando: Value) {
        self.entradas.push(Entrada { t_ns, comando });
    }

    pub fn registrar_evento(&mut self, evento: Evento) {
        self.eventos.push(evento);
    }

    /// Texto JSON (bonito) da gravação.
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("gravação vira JSON")
    }

    /// Lê uma gravação de texto JSON, conferindo formato e versão.
    pub fn de_json(texto: &str) -> Result<Gravacao, String> {
        let g: Gravacao =
            serde_json::from_str(texto).map_err(|e| format!("gravação inválida: {e}"))?;
        if g.formato != FORMATO {
            return Err(format!(
                "formato '{}' não é de sessão gravada ({FORMATO})",
                g.formato
            ));
        }
        if g.versao > VERSAO_FORMATO {
            return Err(format!(
                "gravação na versão {} (este emulador lê até a {VERSAO_FORMATO})",
                g.versao
            ));
        }
        // A gravação pode vir de outra pessoa e reproduzir anda passo a passo até o fim: tempo
        // e passo têm teto (EMU-SA-07).
        if !(PASSO_MINIMO_NS..=PASSO_MAXIMO_NS).contains(&g.passo_ns) {
            return Err(format!(
                "passo_ns vai de {PASSO_MINIMO_NS} a {PASSO_MAXIMO_NS} ns"
            ));
        }
        let fim = g
            .entradas
            .iter()
            .map(|e| e.t_ns)
            .max()
            .unwrap_or(0)
            .max(g.fim_ns);
        if fim > TEMPO_MAXIMO_NS || fim / g.passo_ns > PASSOS_MAXIMOS {
            return Err("gravação longa demais (até 1 h de tempo emulado)".into());
        }
        Ok(g)
    }

    pub fn salvar(&self, caminho: &Path) -> Result<(), String> {
        std::fs::write(caminho, self.para_json())
            .map_err(|e| format!("não consegui gravar {}: {e}", caminho.display()))
    }

    pub fn abrir(caminho: &Path) -> Result<Gravacao, String> {
        let texto = std::fs::read_to_string(caminho)
            .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
        Gravacao::de_json(&texto)
    }

    /// Texto que o firmware de `dispositivo` escreveu na serial (todos os eventos).
    pub fn serial(&self, dispositivo: &str) -> String {
        self.eventos
            .iter()
            .filter_map(|e| match e {
                Evento::Serial {
                    dispositivo: d,
                    texto,
                    ..
                } if d == dispositivo => Some(texto.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// Compara dois valores JSON tolerando o último dígito de números com vírgula (o JSON lido de
/// arquivo pode diferir em 1 ULP do calculado).
pub fn valores_iguais(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if let (Some(i), Some(j)) = (x.as_i64(), y.as_i64()) {
                return i == j;
            }
            if let (Some(i), Some(j)) = (x.as_u64(), y.as_u64()) {
                return i == j;
            }
            match (x.as_f64(), y.as_f64()) {
                (Some(f), Some(g)) => {
                    f == g || (f - g).abs() <= 1e-9 * f.abs().max(g.abs()).max(1e-300)
                }
                _ => false,
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| valores_iguais(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| valores_iguais(v, w)))
        }
        _ => a == b,
    }
}

/// Compara dois eventos com a mesma tolerância de [`valores_iguais`].
pub fn eventos_iguais(a: &Evento, b: &Evento) -> bool {
    match (serde_json::to_value(a), serde_json::to_value(b)) {
        (Ok(x), Ok(y)) => valores_iguais(&x, &y),
        _ => false,
    }
}

#[cfg(test)]
mod testes_limites {
    use super::*;

    /// Auditoria run-2 (EMU-SA-07): a gravação vem de outra pessoa; tempo emulado e passo têm
    /// teto (reproduzir anda passo a passo até `fim_ns`).
    #[test]
    fn gravacao_com_tempo_fora_do_teto_e_recusada() {
        let g = Gravacao::nova(Laboratorio::novo("x"), 1_000_000);
        let base: serde_json::Value = serde_json::from_str(&g.para_json()).unwrap();
        assert!(Gravacao::de_json(&base.to_string()).is_ok());
        let com = |campo: &str, v: serde_json::Value| {
            let mut x = base.clone();
            x[campo] = v;
            Gravacao::de_json(&x.to_string())
        };
        assert!(com("fim_ns", 4_000_000_000_000_000_000u64.into()).is_err());
        assert!(com("passo_ns", 1.into()).is_err(), "passo de 1 ns aceito");
        assert!(com(
            "entradas",
            serde_json::json!([{"t_ns": 4_000_000_000_000_000_000u64, "comando": {}}])
        )
        .is_err());
    }
}
