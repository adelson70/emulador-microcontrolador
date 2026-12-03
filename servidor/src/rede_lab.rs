//! A rede do laboratório no servidor: o relógio da rede, a mensagem `rede` do WebSocket e os
//! comandos `rede_estado`, `rede_publicar`, `eventos` e `simulacao` (modo Simulação estilo Packet
//! Tracer, D14).
//!
//! Esses comandos não são variantes de `laboratorio::Comando`: leem o estado da rede em execução
//! ou abrem portas no PC (`rede_publicar`, que de propósito não vai para o arquivo: abrir um
//! projeto não abre porta). O servidor os reconhece pelo `acao` antes de ler o comando do
//! laboratório. `rede_wifi` muda a montagem e virou comando do laboratório (desfaz e salva).
//! O caminho é o mesmo para a interface e para o MCP (`POST /api/comando`).

use crate::App;
use execucao::rede_lab::Transporte;
use execucao::{EstadoSessao, Sessao};
use rede::{protocolo_de_nome, Alcance, Protocolo};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Ações tratadas aqui.
pub(crate) const ACOES: &[&str] = &[
    "rede_estado",
    "rede_captura",
    "rede_publicar",
    "eventos",
    "simulacao",
];

/// De quanto em quanto tempo o relógio do PC move a rede sem sessão.
const TIQUE: Duration = Duration::from_millis(5);
/// De quanto em quanto tempo os eventos novos vão para a interface.
const AVISO: Duration = Duration::from_millis(100);
/// Quantos eventos por mensagem `rede`.
const EVENTOS_POR_MENSAGEM: usize = 200;
/// Janela de tempo emulado do passo da Simulação.
const JANELA_US: u64 = 1_000;

fn ler_protocolos(v: &Value) -> Result<Option<Vec<Protocolo>>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() || s == "todos" => Ok(None),
        Value::String(s) => s
            .split(',')
            .map(|p| protocolo_de_nome(p).ok_or_else(|| format!("protocolo desconhecido: {p}")))
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Value::Array(a) => a
            .iter()
            .map(|p| {
                p.as_str()
                    .and_then(protocolo_de_nome)
                    .ok_or_else(|| format!("protocolo desconhecido: {p}"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        _ => Err("protocolos: use uma lista (ex.: [\"mqtt\",\"http\"])".into()),
    }
}

fn texto<'a>(v: &'a Value, chave: &str) -> Option<&'a str> {
    v.get(chave).and_then(Value::as_str)
}

impl App {
    /// Monta a rede pelo laboratório atual e liga o relógio dela (uma vez).
    pub(crate) async fn garantir_rede(&self) {
        if self.sessoes.rede_relogio.swap(true, Ordering::SeqCst) {
            return;
        }
        let lab = self.interno.lock().await.lab.clone();
        self.sessoes.rede.atualizar(&lab);
        let rede = self.sessoes.rede.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut ultimo_aviso = tokio::time::Instant::now();
            let mut visto = rede.ultimo_evento();
            let mut sim_visto = (false, 0usize);
            loop {
                tokio::time::sleep(TIQUE).await;
                let r = rede.clone();
                if tokio::task::spawn_blocking(move || r.tique())
                    .await
                    .is_err()
                {
                    return;
                }
                if ultimo_aviso.elapsed() < AVISO {
                    continue;
                }
                ultimo_aviso = tokio::time::Instant::now();
                if tx.receiver_count() == 0 {
                    visto = rede.ultimo_evento();
                    continue;
                }
                let ultimo = rede.ultimo_evento();
                let sim = (rede.simulacao_ativa(), rede.simulacao_retidos());
                if ultimo == visto && sim == sim_visto {
                    continue;
                }
                let ev = rede.eventos(visto, EVENTOS_POR_MENSAGEM, None, None);
                visto = ev["ultimo_id"].as_u64().unwrap_or(ultimo);
                sim_visto = sim;
                let msg = json!({
                    "tipo": "rede",
                    "eventos": ev["eventos"],
                    "simulacao": rede.simulacao_json(50),
                });
                let _ = tx.send(msg.to_string());
            }
        });
    }

    fn sessoes_todas(&self) -> Vec<(String, Arc<Sessao>)> {
        let m = self.sessoes.mapa.lock().unwrap();
        let mut v: Vec<(String, Arc<Sessao>)> =
            m.iter().map(|(k, s)| (k.clone(), s.clone())).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Trata um comando de rede (`ACOES`). Devolve `(mensagem, dados)`.
    pub(crate) async fn executar_rede(&self, v: Value) -> Result<(String, Value), String> {
        let acao = texto(&v, "acao").unwrap_or("").to_string();
        let rede = self.sessoes.rede.clone();
        match acao.as_str() {
            "rede_estado" => Ok(("estado da rede do laboratório".into(), rede.estado_json())),
            "rede_publicar" => {
                let disp = texto(&v, "dispositivo")
                    .ok_or("informe 'dispositivo'")?
                    .to_string();
                let porta = v.get("porta").and_then(Value::as_u64).unwrap_or(80);
                let porta_pc = v.get("porta_pc").and_then(Value::as_u64).unwrap_or(0);
                if porta == 0 || porta > 65535 || porta_pc > 65535 {
                    return Err("porta fora de 1–65535".into());
                }
                let transporte = match texto(&v, "protocolo").unwrap_or("tcp") {
                    "tcp" => Transporte::Tcp,
                    "udp" => Transporte::Udp,
                    p => return Err(format!("protocolo '{p}': use tcp ou udp")),
                };
                if v.get("remover").and_then(Value::as_bool) == Some(true) {
                    let fechou = rede.despublicar(&disp, porta as u16, transporte);
                    return if fechou {
                        Ok((
                            format!("{disp}:{porta} não está mais publicada"),
                            rede.estado_json()["publicacoes"].clone(),
                        ))
                    } else {
                        Err(format!("{disp}:{porta} não estava publicada"))
                    };
                }
                let alcance = match texto(&v, "alcance").unwrap_or("local") {
                    "local" => Alcance::Local,
                    "lan" => Alcance::Lan,
                    a => return Err(format!("alcance '{a}': use local ou lan")),
                };
                let aberta =
                    rede.publicar(&disp, porta as u16, porta_pc as u16, transporte, alcance)?;
                let host = if alcance == Alcance::Lan {
                    rede::Rede::ip_da_lan()
                        .map(|i| i.to_string())
                        .unwrap_or_else(|| "IP-do-PC".into())
                } else {
                    "127.0.0.1".into()
                };
                let url =
                    (transporte == Transporte::Tcp).then(|| format!("http://{host}:{aberta}/"));
                Ok((
                    format!(
                        "{disp}:{porta} publicada em {host}:{aberta}{}",
                        url.as_ref().map(|u| format!(" ({u})")).unwrap_or_default()
                    ),
                    json!({ "dispositivo": disp, "porta": porta, "porta_pc": aberta,
                            "protocolo": transporte.texto(), "url": url }),
                ))
            }
            "eventos" => {
                let desde = v.get("desde").and_then(Value::as_u64).unwrap_or(0);
                let limite = v
                    .get("limite")
                    .and_then(Value::as_u64)
                    .unwrap_or(100)
                    .clamp(1, 1000) as usize;
                let protocolos = ler_protocolos(v.get("protocolos").unwrap_or(&Value::Null))?;
                let disp = texto(&v, "dispositivo");
                let mut dados = rede.eventos(desde, limite, protocolos.as_deref(), disp);
                dados["simulacao"] = rede.simulacao_json(20);
                let n = dados["eventos"].as_array().map_or(0, Vec::len);
                Ok((
                    format!(
                        "{n} evento(s) de rede; continue com desde={}",
                        dados["ultimo_id"]
                    ),
                    dados,
                ))
            }
            "rede_captura" => {
                // Liga/desliga a captura e, com `exportar` ou `caminho`, devolve o `.pcap`.
                if let Some(l) = v.get("ligar").and_then(Value::as_bool) {
                    let r2 = rede.clone();
                    crate::exec::bloqueante(move || {
                        r2.captura_ligar(l);
                        Ok(())
                    })
                    .await?;
                }
                let mut dados = rede.captura_json();
                let caminho = texto(&v, "caminho").filter(|c| !c.trim().is_empty());
                let exportar = v.get("exportar").and_then(Value::as_bool) == Some(true);
                let mut msg = format!(
                    "captura {}: {} quadro(s), {} KiB",
                    if dados["ligada"] == true {
                        "ligada"
                    } else {
                        "desligada"
                    },
                    dados["quadros"],
                    dados["bytes"].as_u64().unwrap_or(0).div_ceil(1024)
                );
                if exportar || caminho.is_some() {
                    let pcap = rede.captura_pcap();
                    if let Some(c) = caminho {
                        let mut destino = std::path::PathBuf::from(c);
                        if destino.is_dir() {
                            destino.push("rede.pcap");
                        } else if destino.extension().and_then(|e| e.to_str()) != Some("pcap") {
                            destino.set_extension("pcap");
                        }
                        tokio::fs::write(&destino, &pcap).await.map_err(|e| {
                            format!("não consegui gravar {}: {e}", destino.display())
                        })?;
                        msg += &format!(". Gravado em {} (abre no Wireshark)", destino.display());
                        dados["arquivo"] = json!(destino);
                    }
                    if exportar {
                        dados["base64"] = json!(execucao::base64::codificar(&pcap));
                    }
                }
                Ok((msg, dados))
            }
            "simulacao" => self.simulacao(v).await,
            outro => Err(format!("comando de rede desconhecido: {outro}")),
        }
    }

    /// `simulacao`: liga/desliga, filtro e passos.
    async fn simulacao(&self, v: Value) -> Result<(String, Value), String> {
        let rede = self.sessoes.rede.clone();
        let mut partes = Vec::new();
        if let Some(p) = v.get("protocolos") {
            let filtro = ler_protocolos(p)?;
            partes.push(match &filtro {
                None => "filtro: todos os protocolos".to_string(),
                Some(f) => format!(
                    "filtro: {}",
                    f.iter().map(|p| p.nome()).collect::<Vec<_>>().join(", ")
                ),
            });
            rede.simulacao_filtro(filtro);
        }
        match v.get("ligar").and_then(Value::as_bool) {
            Some(true) if !rede.simulacao_ativa() => {
                // O relógio para: quem estava rodando pausa e volta ao sair da Simulação.
                let todas = self.sessoes_todas();
                let r2 = rede.clone();
                let filtro = rede.filtro();
                let pausadas = crate::exec::bloqueante(move || {
                    let mut pausadas = Vec::new();
                    r2.simulacao_ligar(filtro);
                    for (id, s) in todas {
                        if s.estado() == EstadoSessao::Rodando {
                            s.pausar()?;
                            pausadas.push(id);
                        }
                    }
                    Ok(pausadas)
                })
                .await?;
                *self.sessoes.pausadas_sim.lock().unwrap() = pausadas;
                partes.insert(0, "modo Simulação ligado: relógio parado".into());
            }
            Some(false) if rede.simulacao_ativa() => {
                let voltar: Vec<String> =
                    std::mem::take(&mut *self.sessoes.pausadas_sim.lock().unwrap());
                let sessoes: Vec<Arc<Sessao>> = self
                    .sessoes_todas()
                    .into_iter()
                    .filter(|(id, _)| voltar.contains(id))
                    .map(|(_, s)| s)
                    .collect();
                let r2 = rede.clone();
                let soltos = crate::exec::bloqueante(move || {
                    let n = r2.simulacao_desligar();
                    for s in sessoes {
                        let _ = s.executar(None, None);
                    }
                    Ok(n)
                })
                .await?;
                partes.insert(
                    0,
                    format!("modo Tempo real: {soltos} pacote(s) retido(s) entregue(s)"),
                );
            }
            _ => {}
        }
        let mut entregues = Vec::new();
        if let Some(n) = v.get("passos").and_then(Value::as_u64) {
            if !rede.simulacao_ativa() {
                return Err("o modo Simulação está desligado: use simulacao com ligar=true".into());
            }
            let n = n.clamp(1, 100);
            let ate_ms = v
                .get("ate_ms")
                .and_then(Value::as_f64)
                .unwrap_or(2000.0)
                .clamp(1.0, 60_000.0);
            let sessoes: Vec<Arc<Sessao>> =
                self.sessoes_todas().into_iter().map(|(_, s)| s).collect();
            let r2 = rede.clone();
            entregues = crate::exec::bloqueante(move || {
                let mut saida = Vec::new();
                for _ in 0..n {
                    let limite_us = (ate_ms * 1000.0) as u64;
                    let mut andou = 0u64;
                    while r2.simulacao_retidos() == 0 && andou < limite_us {
                        let vivas: Vec<&Arc<Sessao>> = sessoes
                            .iter()
                            .filter(|s| !matches!(s.estado(), EstadoSessao::Parado(_)))
                            .collect();
                        if vivas.is_empty() {
                            r2.avancar_todas(JANELA_US);
                        }
                        for s in vivas {
                            s.executar(None, Some(JANELA_US as f64 / 1e6))?;
                            s.esperar_fim(Duration::from_secs(30))?;
                        }
                        andou += JANELA_US;
                    }
                    match r2.simulacao_passo() {
                        Some(ev) => saida.push(ev),
                        None => break,
                    }
                }
                Ok(saida)
            })
            .await?;
            partes.push(format!(
                "{} passo(s){}",
                entregues.len(),
                if (entregues.len() as u64) < n {
                    format!(" (nenhum pacote em {ate_ms:.0} ms de tempo emulado)")
                } else {
                    String::new()
                }
            ));
        }
        let mut dados = rede.simulacao_json(20);
        dados["passos"] = json!(entregues);
        if partes.is_empty() {
            partes.push(if rede.simulacao_ativa() {
                format!(
                    "modo Simulação: {} pacote(s) retido(s)",
                    rede.simulacao_retidos()
                )
            } else {
                "modo Tempo real".into()
            });
        }
        let _ = self.tx.send(
            json!({ "tipo": "rede", "eventos": [], "simulacao": rede.simulacao_json(50) })
                .to_string(),
        );
        Ok((partes.join("; "), dados))
    }
}
