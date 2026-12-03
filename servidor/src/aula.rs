//! Modo aula e gravação de sessão no servidor (Fase 5, [O5] [O8]), sobre o crate `sessao`.
//!
//! Ações (mesmo caminho para a interface e para o MCP, como as de rede):
//!
//! - `aula_abrir {caminho | roteiro}`: carrega o roteiro (JSON do formato
//!   `emulador-microcontrolador/aula`) e devolve o enunciado e as checagens.
//! - `aula_corrigir {firmware?}`: corrige. Com firmware (o do pedido, ou o último
//!   `firmware_carregar` do dispositivo da aula), roda `duracao_s` no relógio emulado
//!   (determinístico) e confere também serial e pisca; sem firmware, só a montagem.
//! - `aula_fechar`.
//! - `sessao_gravar`: começa a anotar os comandos com o tempo emulado.
//! - `sessao_parar {nome?}`: para, refaz a sessão no relógio emulado (assim a reprodução dá
//!   sempre igual) e salva `<pasta do usuário>/sessoes/<nome>.sessao.json`.
//! - `sessao_reproduzir {caminho}`: reproduz e diz se deu igual (ou a primeira diferença).
//!
//! O crate externo `sessao` é chamado como `::sessao` porque o servidor tem o módulo
//! `crate::sessao` (segredo da API local).

use crate::App;
use ::sessao::{
    corrigir, corrigir_executando, reproduzir, FabricaArquivos, Gravacao, Relatorio, Roteiro,
};
use laboratorio::Laboratorio;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Ações tratadas aqui.
pub(crate) const ACOES: &[&str] = &[
    "aula_abrir",
    "aula_corrigir",
    "aula_fechar",
    "sessao_gravar",
    "sessao_parar",
    "sessao_reproduzir",
];

/// Comandos que não entram na gravação: os desta lista, os de rede (o `Ensaio` não tem rede) e
/// os que só leem.
const FORA_DA_GRAVACAO: &[&str] = &[
    "estado",
    "serial_ler",
    "serial_esperar",
    "pino_ler",
    "tela",
    "catalogo",
    "laboratorio_exportar",
    "laboratorio_salvar",
];

/// Maior roteiro ou gravação aceito (8 MiB).
const MAXIMO_ARQUIVO: u64 = 8 * 1024 * 1024;
/// Passo de observação da gravação (1 ms emulado).
const PASSO_NS: u64 = 1_000_000;

/// Estado da aula e da gravação dentro do `App`.
#[derive(Default)]
pub(crate) struct EstadoAula {
    roteiro: Option<Roteiro>,
    gravacao: Option<Gravacao>,
    /// Último `firmware_carregar` de cada dispositivo (para corrigir sem pedir o firmware de
    /// novo).
    firmwares: std::collections::HashMap<String, Value>,
}

fn texto<'a>(v: &'a Value, chave: &str) -> Option<&'a str> {
    v.get(chave).and_then(Value::as_str)
}

fn ler_limitado(caminho: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(caminho)
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    if !meta.is_file() || meta.len() > MAXIMO_ARQUIVO {
        return Err(format!(
            "{} não é um arquivo ou passa de 8 MiB",
            caminho.display()
        ));
    }
    std::fs::read_to_string(caminho)
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))
}

/// Nome de arquivo seguro (letras, números, `-` e `_`).
fn nome_seguro(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    if n.is_empty() {
        "sessao".into()
    } else {
        n
    }
}

fn resumo_roteiro(r: &Roteiro) -> Value {
    json!({
        "titulo": r.titulo,
        "enunciado": r.enunciado,
        "placa": r.placa,
        "duracao_s": r.duracao_s,
        "checagens": r.checagens.iter().map(|c| json!({
            "id": c.id, "descricao": c.descricao, "peso": c.peso,
        })).collect::<Vec<_>>(),
    })
}

fn relatorio_json(r: &Relatorio) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
    v["texto"] = json!(r.texto());
    v
}

/// A gravação feita ao vivo refeita no relógio emulado: a que vai para o arquivo.
fn refazer(g: &Gravacao) -> Gravacao {
    reproduzir(g, FabricaArquivos).gravacao
}

pub(crate) fn pasta_sessoes() -> Result<PathBuf, String> {
    let base = crate::sessao::pasta_do_usuario()?;
    crate::sessao::garantir_pasta_privada(&base)?;
    let p = base.join("sessoes");
    std::fs::create_dir_all(&p).map_err(|e| format!("não consegui criar {}: {e}", p.display()))?;
    Ok(p)
}

impl App {
    /// Maior tempo emulado entre as sessões em execução, em ns (0 sem sessão).
    fn tempo_emulado_ns(&self) -> u64 {
        let ex = self.execucoes_json();
        ex.as_object()
            .map(|m| {
                m.values()
                    .filter_map(|s| s["tempo_s"].as_f64())
                    .fold(0.0f64, f64::max)
            })
            .map(|s| (s * 1e9) as u64)
            .unwrap_or(0)
    }

    /// Anota o comando na gravação (se houver) e guarda o último firmware de cada dispositivo.
    pub(crate) async fn anotar_comando(&self, valor: &Value, rede: bool) {
        let acao = texto(valor, "acao").unwrap_or("");
        if ACOES.contains(&acao) || rede || FORA_DA_GRAVACAO.contains(&acao) {
            return;
        }
        let t = self.tempo_emulado_ns();
        let mut i = self.interno.lock().await;
        if acao == "firmware_carregar" {
            let disp = texto(valor, "dispositivo").unwrap_or("").to_string();
            i.aula.firmwares.insert(disp, valor.clone());
        }
        if let Some(g) = i.aula.gravacao.as_mut() {
            g.registrar_comando(t, valor.clone());
        }
    }

    /// Trata uma ação de aula ou de gravação (`ACOES`). Devolve `(mensagem, dados)`.
    pub(crate) async fn executar_aula(&self, v: Value) -> Result<(String, Value), String> {
        let acao = texto(&v, "acao").unwrap_or("").to_string();
        match acao.as_str() {
            "aula_abrir" => {
                let txt = match (v.get("roteiro"), texto(&v, "caminho")) {
                    (Some(Value::String(s)), _) => s.clone(),
                    (Some(o @ Value::Object(_)), _) => o.to_string(),
                    (_, Some(c)) => ler_limitado(Path::new(c))?,
                    _ => return Err("informe 'caminho' ou 'roteiro'".into()),
                };
                let r = Roteiro::de_json(&txt)?;
                let dados = resumo_roteiro(&r);
                let msg = format!(
                    "aula aberta: {} ({} checagens)",
                    r.titulo,
                    r.checagens.len()
                );
                self.interno.lock().await.aula.roteiro = Some(r);
                Ok((msg, dados))
            }
            "aula_fechar" => {
                self.interno.lock().await.aula.roteiro = None;
                Ok(("aula fechada".into(), json!({})))
            }
            "aula_corrigir" => {
                let (roteiro, lab, guardado) = {
                    let i = self.interno.lock().await;
                    let r = i
                        .aula
                        .roteiro
                        .clone()
                        .ok_or("não há aula aberta: use aula_abrir")?;
                    let lab = i.lab.clone();
                    let disp = r.dispositivo_alvo(&lab);
                    let fw = disp.as_ref().and_then(|d| {
                        i.aula
                            .firmwares
                            .get(d)
                            .or_else(|| i.aula.firmwares.get(""))
                            .cloned()
                    });
                    (r, lab, fw)
                };
                let firmware = match v.get("firmware") {
                    Some(f @ Value::Object(_)) => Some(f.clone()),
                    _ => guardado,
                };
                let rel = corrigir_aula(roteiro, lab, firmware).await?;
                let msg = format!(
                    "{} — nota {} de 100{}",
                    rel.titulo,
                    rel.nota,
                    if rel.aprovado { " (aprovado)" } else { "" }
                );
                Ok((msg, relatorio_json(&rel)))
            }
            "sessao_gravar" => {
                let mut i = self.interno.lock().await;
                if i.aula.gravacao.is_some() {
                    return Err("já está gravando: use sessao_parar".into());
                }
                i.aula.gravacao = Some(Gravacao::nova(i.lab.clone(), PASSO_NS));
                Ok(("gravando a sessão".into(), json!({ "gravando": true })))
            }
            "sessao_parar" => {
                let (g, nome_lab) = {
                    let mut i = self.interno.lock().await;
                    let g = i
                        .aula
                        .gravacao
                        .take()
                        .ok_or("não há gravação em andamento")?;
                    (g, i.lab.nome.clone())
                };
                let nome = nome_seguro(texto(&v, "nome").unwrap_or(&nome_lab));
                let mut g = g;
                g.fim_ns = g.fim_ns.max(self.tempo_emulado_ns());
                let fim = g.fim_ns;
                let entradas = g.entradas.len();
                let refeita = tokio::task::spawn_blocking(move || {
                    let mut r = refazer(&g);
                    r.nome = g.nome;
                    r
                })
                .await
                .map_err(|e| format!("falha ao refazer a sessão: {e}"))?;
                let destino = pasta_sessoes()?.join(format!("{nome}.sessao.json"));
                refeita.salvar(&destino)?;
                Ok((
                    format!("sessão salva em {}", destino.display()),
                    json!({
                        "caminho": destino, "comandos": entradas, "eventos": refeita.eventos.len(),
                        "fim_s": fim as f64 / 1e9,
                    }),
                ))
            }
            "sessao_reproduzir" => {
                let caminho = texto(&v, "caminho").ok_or("informe 'caminho'")?;
                let caminho = resolver_sessao(caminho)?;
                let txt = ler_limitado(&caminho)?;
                let g = Gravacao::de_json(&txt)?;
                let r = tokio::task::spawn_blocking(move || reproduzir(&g, FabricaArquivos))
                    .await
                    .map_err(|e| format!("falha ao reproduzir: {e}"))?;
                let igual = r.igual();
                let msg = if igual {
                    "reprodução igual à gravação".to_string()
                } else {
                    format!(
                        "reprodução diferente: {}",
                        r.divergencia.clone().unwrap_or_default()
                    )
                };
                Ok((
                    msg,
                    json!({
                        "igual": igual, "divergencia": r.divergencia,
                        "eventos": r.gravacao.eventos.len(),
                        "serial": r.gravacao.estado_final.get("serial").cloned().unwrap_or(Value::Null),
                    }),
                ))
            }
            outro => Err(format!("ação desconhecida: {outro}")),
        }
    }
}

/// Caminho dado, ou um nome dentro da pasta de sessões (`aula1` → `.../sessoes/aula1.sessao.json`).
fn resolver_sessao(c: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(c);
    if p.components().count() > 1 || p.extension().is_some() {
        return Ok(p);
    }
    Ok(pasta_sessoes()?.join(format!("{}.sessao.json", nome_seguro(c))))
}

async fn corrigir_aula(
    roteiro: Roteiro,
    lab: Laboratorio,
    firmware: Option<Value>,
) -> Result<Relatorio, String> {
    tokio::task::spawn_blocking(move || match firmware {
        Some(fw) => corrigir_executando(&roteiro, &lab, FabricaArquivos, fw).0,
        None => {
            let mut r = corrigir(&roteiro, &lab, &[]);
            r.avisos
                .push("sem firmware carregado: só a montagem foi conferida".into());
            r
        }
    })
    .await
    .map_err(|e| format!("falha ao corrigir: {e}"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_seguro_tira_caminho() {
        assert_eq!(nome_seguro("../x/y"), "___x_y");
        assert_eq!(nome_seguro(""), "sessao");
        assert_eq!(nome_seguro("aula-1_b"), "aula-1_b");
    }
}
