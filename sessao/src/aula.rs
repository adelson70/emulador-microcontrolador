//! Modo aula (O8): roteiro em JSON com enunciado e checagens, correção automática e relatório.
//!
//! Checagens de **montagem** olham o laboratório (netlist da bancada). Checagens de
//! **comportamento** olham os eventos de uma execução (pino, peça, serial), que vêm de uma
//! [`Gravacao`] ou de um [`Ensaio`] rodado na hora por [`corrigir_executando`].

use crate::ensaio::{Ensaio, Fabrica};
use crate::gravacao::{Evento, Gravacao};
use laboratorio::catalogo::{placa_de, tipo_peca, TipoPlaca};
use laboratorio::circuito::{no_eletrico, nos, verificar};
use laboratorio::Laboratorio;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const FORMATO_ROTEIRO: &str = "emulador-microcontrolador/aula";
pub const VERSAO_ROTEIRO: u32 = 1;

fn um() -> u32 {
    1
}
fn sim() -> bool {
    true
}
fn erro() -> String {
    "erro".into()
}
fn dez_por_cento() -> f64 {
    0.1
}
fn tres_segundos() -> f64 {
    3.0
}

/// Roteiro de uma aula.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Roteiro {
    pub formato: String,
    pub versao: u32,
    pub titulo: String,
    /// Texto para o aluno (Markdown simples).
    pub enunciado: String,
    /// Tipo do dispositivo da aula (`esp32-devkit-v1`, `arduino-uno`…). Sem ele, vale o
    /// primeiro microcontrolador do laboratório.
    #[serde(default)]
    pub placa: Option<String>,
    /// Quanto tempo emulado rodar o firmware para as checagens de comportamento.
    #[serde(default = "tres_segundos")]
    pub duracao_s: f64,
    pub checagens: Vec<Checagem>,
}

/// Uma checagem do roteiro.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Checagem {
    pub id: String,
    /// O que o aluno lê no relatório ("LED no GPIO2 com resistor").
    pub descricao: String,
    #[serde(default = "um")]
    pub peso: u32,
    #[serde(flatten)]
    pub regra: Regra,
}

/// O que se confere. No JSON, o campo `regra` diz qual (`"regra": "ligacao"`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "regra", rename_all = "snake_case")]
pub enum Regra {
    /// Há um dispositivo desse tipo no laboratório.
    Dispositivo { tipo: String },
    /// Há ao menos `quantidade` peças desse tipo na bancada.
    Peca {
        tipo: String,
        #[serde(default = "um")]
        quantidade: u32,
    },
    /// Caminho em série de `de` até `ate` passando exatamente pelas peças de dois pinos
    /// listadas (em qualquer ordem). Pinos sem prefixo são da placa (`GPIO2`, `GND`, `D13`).
    /// Com `polaridade`, o LED tem de estar com o anodo do lado de `de`.
    Ligacao {
        de: String,
        ate: String,
        #[serde(default)]
        passando_por: Vec<String>,
        #[serde(default = "sim")]
        polaridade: bool,
    },
    /// Nenhum aviso elétrico desse nível ou mais grave (`erro`, `alerta`, `info`).
    SemAvisos {
        #[serde(default = "erro")]
        nivel: String,
    },
    /// A serial mostrou o texto (até `ate_s`, se dado).
    SerialContem {
        texto: String,
        #[serde(default)]
        ate_s: Option<f64>,
    },
    /// Um pino ou uma peça (LED: `aceso`) pisca na frequência pedida, com tolerância
    /// relativa (0,1 = 10%). `peca` aceita o id (`led-1`) ou o tipo (`led`).
    Pisca {
        #[serde(default)]
        pino: Option<String>,
        #[serde(default)]
        peca: Option<String>,
        frequencia_hz: f64,
        #[serde(default = "dez_por_cento")]
        tolerancia: f64,
        #[serde(default)]
        de_s: Option<f64>,
        #[serde(default)]
        ate_s: Option<f64>,
    },
}

/// Teto do tempo emulado de uma correção (`duracao_s`): 10 minutos.
pub const DURACAO_MAXIMA_S: f64 = 600.0;

impl Roteiro {
    pub fn de_json(texto: &str) -> Result<Roteiro, String> {
        let r: Roteiro =
            serde_json::from_str(texto).map_err(|e| format!("roteiro inválido: {e}"))?;
        if r.formato != FORMATO_ROTEIRO {
            return Err(format!(
                "formato '{}' não é de roteiro de aula ({FORMATO_ROTEIRO})",
                r.formato
            ));
        }
        if r.versao > VERSAO_ROTEIRO {
            return Err(format!(
                "roteiro na versão {} (este emulador lê até a {VERSAO_ROTEIRO})",
                r.versao
            ));
        }
        // O roteiro vem do professor: o tempo emulado da correção tem teto (EMU-SA-07).
        if !(r.duracao_s.is_finite() && (0.0..=DURACAO_MAXIMA_S).contains(&r.duracao_s)) {
            return Err(format!("duracao_s vai de 0 a {DURACAO_MAXIMA_S} segundos"));
        }
        let mut ids = BTreeSet::new();
        for c in &r.checagens {
            if !ids.insert(c.id.as_str()) {
                return Err(format!("checagem '{}' repetida", c.id));
            }
        }
        Ok(r)
    }

    pub fn abrir(caminho: &std::path::Path) -> Result<Roteiro, String> {
        let t = std::fs::read_to_string(caminho)
            .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
        Roteiro::de_json(&t)
    }

    /// O dispositivo do laboratório que a aula corrige.
    pub fn dispositivo_alvo(&self, lab: &Laboratorio) -> Option<String> {
        lab.dispositivos
            .iter()
            .find(|d| match &self.placa {
                Some(t) => &d.tipo == t,
                None => placa_de(&d.tipo).is_some(),
            })
            .map(|d| d.id.clone())
    }

    /// Pinos que as checagens de `pisca` olham (para observar mesmo sem fio).
    pub fn pinos_observados(&self) -> Vec<String> {
        self.checagens
            .iter()
            .filter_map(|c| match &c.regra {
                Regra::Pisca { pino: Some(p), .. } => Some(p.clone()),
                _ => None,
            })
            .collect()
    }
}

/// Resultado de uma checagem.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ItemRelatorio {
    pub id: String,
    pub descricao: String,
    pub ok: bool,
    pub peso: u32,
    /// Por que passou ou falhou, em pt-BR.
    pub detalhe: String,
}

/// Relatório da correção.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Relatorio {
    pub titulo: String,
    pub dispositivo: Option<String>,
    /// Todas as checagens passaram.
    pub aprovado: bool,
    /// 0 a 100, pelos pesos.
    pub nota: u32,
    pub pontos: u32,
    pub total: u32,
    pub itens: Vec<ItemRelatorio>,
    /// Problemas fora das checagens (firmware recusado, chip parou).
    #[serde(default)]
    pub avisos: Vec<String>,
}

impl Relatorio {
    /// Relatório em texto, para o terminal ou para o agente.
    pub fn texto(&self) -> String {
        let mut s = format!(
            "{} — {} ({} de 100)\n",
            self.titulo,
            if self.aprovado {
                "aprovado"
            } else {
                "não aprovado"
            },
            self.nota
        );
        for i in &self.itens {
            s.push_str(&format!(
                "[{}] {}: {}\n",
                if i.ok { "ok" } else { "falhou" },
                i.descricao,
                i.detalhe
            ));
        }
        for a in &self.avisos {
            s.push_str(&format!("aviso: {a}\n"));
        }
        s
    }
}

fn num(x: f64) -> String {
    format!("{x:.2}").replace('.', ",")
}

/// Corrige a aula com o laboratório e os eventos de uma execução (pode ser vazio: aí só as
/// checagens de montagem passam).
pub fn corrigir(roteiro: &Roteiro, lab: &Laboratorio, eventos: &[Evento]) -> Relatorio {
    let disp = roteiro.dispositivo_alvo(lab);
    let mut itens = vec![];
    for c in &roteiro.checagens {
        let r = match &disp {
            None if !matches!(c.regra, Regra::Dispositivo { .. }) => Err(format!(
                "não há {} no laboratório",
                roteiro.placa.as_deref().unwrap_or("microcontrolador")
            )),
            _ => checar(&c.regra, lab, disp.as_deref().unwrap_or(""), eventos),
        };
        let (ok, detalhe) = match r {
            Ok(d) => (true, d),
            Err(d) => (false, d),
        };
        itens.push(ItemRelatorio {
            id: c.id.clone(),
            descricao: c.descricao.clone(),
            ok,
            peso: c.peso,
            detalhe,
        });
    }
    let total: u32 = itens.iter().map(|i| i.peso).sum();
    let pontos: u32 = itens.iter().filter(|i| i.ok).map(|i| i.peso).sum();
    let nota = (pontos * 100 + total / 2).checked_div(total).unwrap_or(100);
    let mut avisos = vec![];
    for e in eventos {
        match e {
            Evento::Parou {
                dispositivo,
                motivo,
                ..
            } => avisos.push(format!("{dispositivo} parou: {motivo}")),
            Evento::Resposta {
                acao,
                ok: false,
                mensagem,
                ..
            } if acao == "firmware_carregar" => {
                avisos.push(format!("firmware recusado: {mensagem}"));
            }
            _ => {}
        }
    }
    Relatorio {
        titulo: roteiro.titulo.clone(),
        dispositivo: disp,
        aprovado: itens.iter().all(|i| i.ok),
        nota,
        pontos,
        total,
        itens,
        avisos,
    }
}

/// Corrige a partir de uma sessão gravada (laboratório do fim + eventos).
pub fn corrigir_gravacao(roteiro: &Roteiro, g: &Gravacao) -> Relatorio {
    let lab = g
        .laboratorio_final
        .as_ref()
        .unwrap_or(&g.laboratorio_inicial);
    corrigir(roteiro, lab, &g.eventos)
}

/// Roda o firmware no laboratório por `roteiro.duracao_s` (relógio emulado, determinístico) e
/// corrige. `firmware` é o JSON de um `firmware_carregar` (sem `acao` também serve); sem
/// `dispositivo`, vai para o dispositivo alvo da aula. Devolve o relatório e a gravação da
/// execução (que pode ser reproduzida).
pub fn corrigir_executando<F: Fabrica>(
    roteiro: &Roteiro,
    lab: &Laboratorio,
    fabrica: F,
    firmware: Value,
) -> (Relatorio, Gravacao) {
    let mut e = Ensaio::novo(lab.clone(), fabrica);
    if let Some(disp) = roteiro.dispositivo_alvo(lab) {
        for p in roteiro.pinos_observados() {
            e.observar_pino(&disp, &p);
        }
        let mut cmd = match firmware {
            Value::Object(m) => m,
            _ => Default::default(),
        };
        cmd.insert("acao".into(), "firmware_carregar".into());
        cmd.entry("dispositivo").or_insert(Value::String(disp));
        let _ = e.comando(Value::Object(cmd));
        e.avancar(roteiro.duracao_s);
    }
    let g = e.terminar();
    (corrigir_gravacao(roteiro, &g), g)
}

// ---------------------------------------------------------------------- checagens

fn checar(
    regra: &Regra,
    lab: &Laboratorio,
    disp: &str,
    eventos: &[Evento],
) -> Result<String, String> {
    match regra {
        Regra::Dispositivo { tipo } => lab
            .dispositivos
            .iter()
            .find(|d| &d.tipo == tipo)
            .map(|d| format!("{} está no laboratório", d.id))
            .ok_or_else(|| format!("não há {tipo} no laboratório")),
        Regra::Peca { tipo, quantidade } => {
            let n = lab
                .pecas
                .iter()
                .filter(|p| p.dispositivo == disp && &p.tipo == tipo)
                .count() as u32;
            if n >= *quantidade {
                Ok(format!("{n} {tipo} na bancada"))
            } else {
                Err(format!(
                    "{n} {tipo} na bancada; o roteiro pede {quantidade}"
                ))
            }
        }
        Regra::Ligacao {
            de,
            ate,
            passando_por,
            polaridade,
        } => checar_ligacao(lab, disp, de, ate, passando_por, *polaridade),
        Regra::SemAvisos { nivel } => {
            let grau = |n: &str| match n {
                "erro" => 3,
                "alerta" => 2,
                _ => 1,
            };
            let minimo = grau(nivel);
            let achados: Vec<String> = verificar(lab, Some(disp))
                .into_iter()
                .filter(|a| grau(a.nivel) >= minimo)
                .map(|a| a.mensagem)
                .collect();
            if achados.is_empty() {
                Ok("sem avisos elétricos".into())
            } else {
                Err(achados.join(" | "))
            }
        }
        Regra::SerialContem { texto, ate_s } => {
            let limite = ate_s.map(|s| (s * 1e9) as u64);
            let serial: String = eventos
                .iter()
                .filter_map(|e| match e {
                    Evento::Serial {
                        t_ns,
                        dispositivo,
                        texto,
                    } if dispositivo == disp && limite.is_none_or(|l| *t_ns <= l) => {
                        Some(texto.as_str())
                    }
                    _ => None,
                })
                .collect();
            if serial.contains(texto.as_str()) {
                Ok(format!("a serial mostrou \"{texto}\""))
            } else if serial.is_empty() {
                Err("a serial ficou vazia".into())
            } else {
                let mut amostra: String = serial.chars().take(60).collect();
                if serial.chars().count() > 60 {
                    amostra.push('…');
                }
                Err(format!(
                    "\"{texto}\" não apareceu; a serial mostrou \"{}\"",
                    amostra.replace('\n', "\\n")
                ))
            }
        }
        Regra::Pisca {
            pino,
            peca,
            frequencia_hz,
            tolerancia,
            de_s,
            ate_s,
        } => checar_pisca(
            lab,
            disp,
            eventos,
            pino.as_deref(),
            peca.as_deref(),
            *frequencia_hz,
            *tolerancia,
            (*de_s, *ate_s),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn checar_pisca(
    lab: &Laboratorio,
    disp: &str,
    eventos: &[Evento],
    pino: Option<&str>,
    peca: Option<&str>,
    frequencia_hz: f64,
    tolerancia: f64,
    (de_s, ate_s): (Option<f64>, Option<f64>),
) -> Result<String, String> {
    let placa = placa_do(lab, disp)?;
    // série (instante, ligado)
    let (nome, serie): (String, Vec<(u64, bool)>) = match (pino, peca) {
        (Some(p), _) => {
            let n = placa
                .normalizar(p)
                .ok_or_else(|| format!("a placa não tem o pino {p}"))?;
            let s = eventos
                .iter()
                .filter_map(|e| match e {
                    Evento::Pino {
                        t_ns,
                        dispositivo,
                        pino,
                        nivel: Some(v),
                    } if dispositivo == disp && pino == n => Some((*t_ns, *v != 0)),
                    _ => None,
                })
                .collect();
            (n.to_string(), s)
        }
        (None, Some(q)) => {
            let id = lab
                .peca(q)
                .filter(|p| p.dispositivo == disp)
                .or_else(|| {
                    lab.pecas
                        .iter()
                        .find(|p| p.dispositivo == disp && p.tipo == q)
                })
                .map(|p| p.id.clone())
                .ok_or_else(|| format!("não há {q} na bancada"))?;
            let s = eventos
                .iter()
                .filter_map(|e| match e {
                    Evento::Peca {
                        t_ns,
                        dispositivo,
                        peca,
                        estado,
                    } if dispositivo == disp && *peca == id => estado
                        .get("aceso")
                        .or_else(|| estado.get("ligado"))
                        .and_then(Value::as_bool)
                        .map(|b| (*t_ns, b)),
                    _ => None,
                })
                .collect();
            (id, s)
        }
        (None, None) => return Err("a checagem 'pisca' precisa de 'pino' ou 'peca'".into()),
    };
    let de = de_s.map_or(0, |s| (s * 1e9) as u64);
    let ate = ate_s.map_or(u64::MAX, |s| (s * 1e9) as u64);
    let mut subidas = vec![];
    let mut anterior: Option<bool> = None;
    for (t, v) in serie {
        if v && anterior == Some(false) && t >= de && t <= ate {
            subidas.push(t);
        }
        anterior = Some(v);
    }
    if subidas.len() < 3 {
        return Err(format!(
            "{nome} não pisca: {} subida(s) no tempo observado",
            subidas.len()
        ));
    }
    let dt = (subidas[subidas.len() - 1] - subidas[0]) as f64 / 1e9;
    let medida = (subidas.len() - 1) as f64 / dt;
    let erro = (medida - frequencia_hz).abs() / frequencia_hz;
    if erro <= tolerancia {
        Ok(format!(
            "{nome} pisca a {} Hz (pedido {} Hz)",
            num(medida),
            num(frequencia_hz)
        ))
    } else {
        Err(format!(
            "{nome} pisca a {} Hz; o roteiro pede {} Hz (± {}%)",
            num(medida),
            num(frequencia_hz),
            (tolerancia * 100.0).round()
        ))
    }
}

fn placa_do(lab: &Laboratorio, disp: &str) -> Result<&'static TipoPlaca, String> {
    lab.dispositivo(disp)
        .and_then(|d| placa_de(&d.tipo))
        .ok_or_else(|| format!("'{disp}' não é um microcontrolador com bancada"))
}

/// Peça de dois pinos vista como aresta entre dois nós elétricos.
struct Aresta {
    id: String,
    tipo: String,
    /// Nó do primeiro pino (anodo do LED) e do segundo.
    a: String,
    b: String,
}

fn checar_ligacao(
    lab: &Laboratorio,
    disp: &str,
    de: &str,
    ate: &str,
    passando_por: &[String],
    polaridade: bool,
) -> Result<String, String> {
    let placa = placa_do(lab, disp)?;
    let ponto = |s: &str| -> Result<String, String> {
        let (dono, pino) = s.split_once(':').unwrap_or(("placa", s));
        if dono == "placa" {
            let n = placa
                .normalizar(pino)
                .ok_or_else(|| format!("a placa não tem o pino {pino}"))?;
            Ok(no_eletrico(&format!("placa:{n}")))
        } else {
            Ok(no_eletrico(s))
        }
    };
    let (p_de, p_ate) = (ponto(de)?, ponto(ate)?);
    let grupos = nos(lab, disp);
    let mut grupo_de: BTreeMap<&str, &str> = BTreeMap::new();
    for (raiz, membros) in &grupos {
        for m in membros {
            grupo_de.insert(m.as_str(), raiz.as_str());
        }
    }
    let g = |m: &str| {
        grupo_de
            .get(m)
            .map_or_else(|| m.to_string(), |r| r.to_string())
    };
    let (g_de, g_ate) = (g(&p_de), g(&p_ate));
    let arestas: Vec<Aresta> = lab
        .pecas
        .iter()
        .filter(|p| p.dispositivo == disp)
        .filter_map(|p| {
            let t = tipo_peca(&p.tipo)?;
            let [a, b] = t.pinos else { return None };
            Some(Aresta {
                id: p.id.clone(),
                tipo: p.tipo.clone(),
                a: g(&format!("{}:{a}", p.id)),
                b: g(&format!("{}:{b}", p.id)),
            })
        })
        .collect();
    let mut pedido: Vec<String> = passando_por.to_vec();
    pedido.sort();

    if let Some(c) = buscar(&arestas, &g_de, &g_ate, Some(&pedido), polaridade) {
        return Ok(format!("{de} → {} → {ate}", c.join(" → ")));
    }
    if polaridade && buscar(&arestas, &g_de, &g_ate, Some(&pedido), false).is_some() {
        return Err(format!(
            "a ligação de {de} a {ate} existe, mas o LED está invertido (anodo, pino A, vai do \
             lado de {de})"
        ));
    }
    match buscar(&arestas, &g_de, &g_ate, None, false) {
        Some(c) if c.is_empty() => Err(format!("{de} está ligado direto em {ate}")),
        Some(c) => Err(format!(
            "achei {de} → {} → {ate}; o roteiro pede passar por: {}",
            c.join(" → "),
            if pedido.is_empty() {
                "nada".to_string()
            } else {
                passando_por.join(", ")
            }
        )),
        None => Err(format!("não há caminho de {de} até {ate}")),
    }
}

/// Busca um caminho simples (sem repetir nó) de `origem` a `destino` pelas peças. Com
/// `exigir`, o caminho usa exatamente essas peças (por tipo, em qualquer ordem). Devolve os
/// ids das peças no caminho.
fn buscar(
    arestas: &[Aresta],
    origem: &str,
    destino: &str,
    exigir: Option<&[String]>,
    polaridade: bool,
) -> Option<Vec<String>> {
    const MAXIMO: usize = 6;
    /// Teto de passos da busca (EMU-SA-08): com `passando_por` longo num circuito de muitos
    /// caminhos a busca seria exponencial; acima disso, a ligação conta como não encontrada.
    const ORCAMENTO: usize = 100_000;
    #[allow(clippy::too_many_arguments)]
    fn passo(
        arestas: &[Aresta],
        no: &str,
        destino: &str,
        exigir: Option<&[String]>,
        polaridade: bool,
        visitados: &mut Vec<String>,
        usadas: &mut Vec<usize>,
        orcamento: &mut usize,
    ) -> bool {
        if *orcamento == 0 {
            return false;
        }
        *orcamento -= 1;
        if no == destino {
            let ok = match exigir {
                Some(e) => {
                    let mut tipos: Vec<&str> =
                        usadas.iter().map(|&i| arestas[i].tipo.as_str()).collect();
                    tipos.sort();
                    tipos == e.iter().map(String::as_str).collect::<Vec<_>>()
                }
                None => true,
            };
            // um caminho simples não volta ao destino: daqui não sai outro
            return ok;
        }
        let limite = exigir.map_or(MAXIMO, <[String]>::len);
        if usadas.len() >= limite {
            return false;
        }
        for (i, ar) in arestas.iter().enumerate() {
            if usadas.contains(&i) {
                continue;
            }
            if let Some(e) = exigir {
                let ja = usadas
                    .iter()
                    .filter(|&&j| arestas[j].tipo == ar.tipo)
                    .count();
                let pode = e.iter().filter(|t| **t == ar.tipo).count();
                if ja >= pode {
                    continue;
                }
            }
            let proximo = if ar.a == no {
                &ar.b
            } else if ar.b == no {
                // atravessar do segundo pino para o primeiro: LED ao contrário
                if polaridade && ar.tipo == "led" {
                    continue;
                }
                &ar.a
            } else {
                continue;
            };
            if visitados.contains(proximo) {
                continue;
            }
            visitados.push(proximo.clone());
            usadas.push(i);
            if passo(
                arestas, proximo, destino, exigir, polaridade, visitados, usadas, orcamento,
            ) {
                return true;
            }
            usadas.pop();
            visitados.pop();
        }
        false
    }
    let mut visitados = vec![origem.to_string()];
    let mut usadas = vec![];
    let mut orcamento = ORCAMENTO;
    passo(
        arestas,
        origem,
        destino,
        exigir,
        polaridade,
        &mut visitados,
        &mut usadas,
        &mut orcamento,
    )
    .then(|| usadas.iter().map(|&i| arestas[i].id.clone()).collect())
}

#[cfg(test)]
mod testes_limites {
    use super::*;

    /// Auditoria run-2 (EMU-SA-07): o roteiro vem do professor; a duração emulada tem teto.
    #[test]
    fn roteiro_com_duracao_fora_do_teto_e_recusado() {
        let base = include_str!("../../exemplos/aulas/pisca-led-gpio2/roteiro.json");
        assert!(Roteiro::de_json(base).is_ok());
        for d in ["1e12", "-1", "1e400"] {
            let t = base.replace("\"duracao_s\": 3", &format!("\"duracao_s\": {d}"));
            assert!(Roteiro::de_json(&t).is_err(), "duracao_s {d} aceita");
        }
    }

    /// Auditoria run-2 (EMU-SA-08): `passando_por` longo num circuito com muitos caminhos não
    /// trava a correção (k estágios de 2 resistores em paralelo = 2^k caminhos).
    #[test]
    fn busca_de_ligacao_tem_teto() {
        let k = 22;
        let mut arestas = vec![];
        for i in 0..k {
            for j in 0..2 {
                arestas.push(Aresta {
                    id: format!("r{i}_{j}"),
                    tipo: "resistor".into(),
                    a: format!("n{i}"),
                    b: format!("n{}", i + 1),
                });
            }
        }
        // exige um a mais do que existe no caminho: nenhum caminho serve, a busca varre tudo
        let exigir = vec!["resistor".to_string(); k + 1];
        let t = std::time::Instant::now();
        let r = buscar(&arestas, "n0", &format!("n{k}"), Some(&exigir), false);
        assert!(r.is_none());
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "busca levou {:?}",
            t.elapsed()
        );
    }
}
