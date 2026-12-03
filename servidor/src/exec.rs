//! Execução do firmware no servidor: uma sessão por microcontrolador (crate `execucao`), os
//! comandos `firmware_carregar`, `executar`, `serial_*`… e as mensagens `execucao` do WebSocket.
//!
//! Os comandos de execução não passam pelo `aplicar` do laboratório (que não tem E/S nem
//! threads); o servidor os trata aqui, **fora** do bloqueio do laboratório, porque alguns
//! esperam (serial_esperar, executar com `esperar`).

use crate::App;
use execucao::firmware::ler_firmware;
use execucao::{RedeLaboratorio, Sessao};
use laboratorio::catalogo::{placa_de, TipoPlaca};
use laboratorio::{Comando, Laboratorio};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Sessões de execução por dispositivo e a rede do laboratório que elas compartilham.
#[derive(Default)]
pub struct Sessoes {
    pub mapa: Mutex<HashMap<String, Arc<Sessao>>>,
    ticker: AtomicBool,
    /// A rede do laboratório (uma `rede::Rede` por roteador), ligada às sessões dos ESP32.
    pub rede: Arc<RedeLaboratorio>,
    /// O relógio da rede já foi ligado.
    pub(crate) rede_relogio: AtomicBool,
    /// Sessões pausadas ao ligar o modo Simulação (voltam a rodar ao desligar).
    pub(crate) pausadas_sim: Mutex<Vec<String>>,
}

/// Espera máxima de `executar` com `esperar`.
const ESPERA_EXECUCAO: Duration = Duration::from_secs(900);
const ESPERA_PADRAO_SERIAL: f64 = 10.0;

/// Dispositivos do laboratório que têm microcontrolador.
fn com_placa(lab: &Laboratorio) -> Vec<(String, &'static TipoPlaca)> {
    lab.dispositivos
        .iter()
        .filter_map(|d| placa_de(&d.tipo).map(|p| (d.id.clone(), p)))
        .collect()
}

/// Dispositivo que vai receber o firmware.
fn alvo_do_firmware(
    lab: &Laboratorio,
    pedido: Option<&str>,
) -> Result<(String, &'static TipoPlaca), String> {
    let todos = com_placa(lab);
    match pedido {
        Some(d) => todos.into_iter().find(|(id, _)| id == d).ok_or_else(|| {
            format!("'{d}' não é um microcontrolador do laboratório (ESP32, Arduino Uno ou Pico)")
        }),
        None => match todos.len() {
            1 => Ok(todos.into_iter().next().expect("um item")),
            0 => Err("não há microcontrolador no laboratório: adicione um dispositivo".into()),
            _ => Err(format!(
                "há vários microcontroladores ({}): informe 'dispositivo'",
                todos
                    .iter()
                    .map(|(i, _)| i.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        },
    }
}

/// Lê `nivel` do comando `pino_definir`: `Some(Some(b))` força o nível, `Some(None)` solta.
fn ler_nivel(v: &Value) -> Result<Option<bool>, String> {
    match v {
        Value::Bool(b) => Ok(Some(*b)),
        Value::Number(n) => match n.as_f64() {
            Some(0.0) => Ok(Some(false)),
            Some(1.0) => Ok(Some(true)),
            _ => Err(format!("nivel {v} inválido: use 0 ou 1")),
        },
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "1" | "alto" | "high" | "true" => Ok(Some(true)),
            "0" | "baixo" | "low" | "false" => Ok(Some(false)),
            "solto" | "flutuante" | "z" | "null" => Ok(None),
            _ => Err(format!("nivel '{s}' inválido: use 1, 0 ou solto")),
        },
        _ => Err(format!("nivel {v} inválido: use 1, 0 ou solto")),
    }
}

/// Placa do arduino-cli para o chip da placa do laboratório (sem `fqbn` no pedido).
fn fqbn_padrao(chip: &str) -> Option<&'static str> {
    match chip {
        "atmega328p" => Some("arduino:avr:uno"),
        "atmega2560" => Some("arduino:avr:mega:cpu=atmega2560"),
        "rp2040" => Some("rp2040:rp2040:rpipico"),
        "esp32" => Some("esp32:esp32:esp32"),
        "esp32s3" => Some("esp32:esp32:esp32s3"),
        "esp32c3" => Some("esp32:esp32:esp32c3"),
        "esp32c6" => Some("esp32:esp32:esp32c6"),
        _ => None,
    }
}

fn cauda(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    format!("…{}", s.chars().skip(n - max).collect::<String>())
}

/// De onde vem o firmware de `firmware_carregar`.
#[derive(Default)]
struct Origem {
    caminho: Option<String>,
    base64: Option<String>,
    bootloader: Option<String>,
    particoes: Option<String>,
    nome: Option<String>,
}

/// Maior sketch aceito pelo editor da interface.
const MAXIMO_CODIGO: usize = 1024 * 1024;

/// Grava o código do editor em `<pasta do usuário>/esbocos/esboco_<disp>/esboco_<disp>.ino` e
/// devolve a pasta. O nome só tem letras, números e `_` (regra de nome de sketch do Arduino).
///
/// A pasta do usuário é privada (EMU-SA-04): no Linux, o `/tmp` é de todos e outro usuário
/// poderia plantar um link simbólico ou trocar o `.ino` antes da compilação.
fn gravar_esboco(disp: &str, codigo: &str) -> Result<String, String> {
    gravar_esboco_em(&crate::sessao::pasta_do_usuario()?, disp, codigo)
}

fn gravar_esboco_em(base: &std::path::Path, disp: &str, codigo: &str) -> Result<String, String> {
    if codigo.len() > MAXIMO_CODIGO {
        return Err("código grande demais (máximo 1 MB)".into());
    }
    let limpo: String = disp
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let nome = format!("esboco_{limpo}");
    crate::sessao::garantir_pasta_privada(base)?;
    let pasta = base.join("esbocos").join(&nome);
    std::fs::create_dir_all(&pasta)
        .map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    let arquivo = pasta.join(format!("{nome}.ino"));
    std::fs::write(&arquivo, codigo)
        .map_err(|e| format!("não consegui gravar {}: {e}", arquivo.display()))?;
    Ok(pasta.to_string_lossy().into_owned())
}

#[cfg(test)]
pub(crate) fn gravar_esboco_teste(disp: &str, codigo: &str) -> String {
    gravar_esboco(disp, codigo).unwrap()
}

#[cfg(test)]
pub(crate) fn gravar_esboco_em_teste(
    base: &std::path::Path,
    disp: &str,
    codigo: &str,
) -> Result<String, String> {
    gravar_esboco_em(base, disp, codigo)
}

pub(crate) async fn bloqueante<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("falha interna na execução: {e}"))?
}

impl App {
    fn sessao(&self, disp: &str) -> Option<Arc<Sessao>> {
        self.sessoes.mapa.lock().unwrap().get(disp).cloned()
    }

    /// Sessão pedida; sem pedido, a única que existe.
    fn sessao_de(&self, pedido: Option<&str>) -> Result<(String, Arc<Sessao>), String> {
        let m = self.sessoes.mapa.lock().unwrap();
        match pedido {
            Some(d) => m
                .get(d)
                .map(|s| (d.to_string(), s.clone()))
                .ok_or_else(|| format!("'{d}' não tem firmware carregado: use firmware_carregar")),
            None => match m.len() {
                1 => {
                    let (k, v) = m.iter().next().expect("um item");
                    Ok((k.clone(), v.clone()))
                }
                0 => Err("nenhum firmware carregado: use firmware_carregar (ou compilar)".into()),
                _ => {
                    let mut ids: Vec<&String> = m.keys().collect();
                    ids.sort();
                    Err(format!(
                        "há vários dispositivos em execução ({}): informe 'dispositivo'",
                        ids.iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                }
            },
        }
    }

    /// O único dispositivo com firmware, se houver só um.
    pub(crate) fn dispositivo_unico_em_execucao(&self) -> Option<String> {
        self.sessao_de(None).ok().map(|(d, _)| d)
    }

    /// Para os comandos de execução que mudam algo visível, o alvo que a interface anima
    /// (`controle` = botão da barra de execução, `peca`, `pino` da placa) e o dispositivo pedido.
    /// Leituras (`serial_ler`, `pino_ler`, `tela_capturar`…) não geram evento.
    pub(crate) async fn alvo_execucao(&self, cmd: &Comando) -> Option<(Value, Option<String>)> {
        let controle =
            |id: &str, d: &Option<String>| Some((json!({"tipo":"controle","id":id}), d.clone()));
        match cmd {
            Comando::FirmwareCarregar { dispositivo, .. } => {
                controle("firmware_carregar", dispositivo)
            }
            Comando::Compilar { dispositivo, .. } => controle("compilar", dispositivo),
            Comando::Executar { dispositivo, .. } => controle("executar", dispositivo),
            Comando::Pausar { dispositivo } => controle("pausar", dispositivo),
            Comando::Reiniciar { dispositivo } => controle("reiniciar", dispositivo),
            Comando::SerialEscrever { dispositivo, .. } => controle("serial_escrever", dispositivo),
            Comando::PinoDefinir {
                dispositivo, pino, ..
            } => Some((json!({"tipo":"pino","id":pino}), dispositivo.clone())),
            Comando::PecaAjustar { peca, .. } => {
                let d = self
                    .interno
                    .lock()
                    .await
                    .lab
                    .peca(peca)
                    .map(|p| p.dispositivo.clone());
                Some((json!({"tipo":"peca","id":peca}), d))
            }
            _ => None,
        }
    }

    /// Estado de todas as sessões, por dispositivo.
    pub(crate) fn execucoes_json(&self) -> Value {
        let m = self.sessoes.mapa.lock().unwrap();
        let o: Map<String, Value> = m
            .iter()
            .map(|(k, s)| (k.clone(), s.estado_json()))
            .collect();
        Value::Object(o)
    }

    fn avisar(&self, disp: &str, s: &Sessao) {
        if self.tx.receiver_count() > 0 {
            let _ = self.tx.send(
                json!({"tipo":"execucao","dispositivo":disp,"execucao":s.estado_json()})
                    .to_string(),
            );
        }
    }

    /// Liga o relógio que manda o estado da execução aos clientes (some quando não há sessão).
    fn garantir_relogio(&self) {
        if self.sessoes.ticker.swap(true, Ordering::SeqCst) {
            return;
        }
        let tx = self.tx.clone();
        let sessoes = self.sessoes.clone();
        tokio::spawn(async move {
            let mut vistos: HashMap<String, u64> = HashMap::new();
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let lista: Vec<(String, Arc<Sessao>)> = {
                    let m = sessoes.mapa.lock().unwrap();
                    if m.is_empty() {
                        sessoes.ticker.store(false, Ordering::SeqCst);
                        return;
                    }
                    m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
                };
                vistos.retain(|k, _| lista.iter().any(|(i, _)| i == k));
                if tx.receiver_count() == 0 {
                    continue;
                }
                for (id, s) in lista {
                    let v = s.versao();
                    if vistos.get(&id) != Some(&v) {
                        vistos.insert(id.clone(), v);
                        let _ = tx.send(
                            json!({"tipo":"execucao","dispositivo":id,"execucao":s.estado_json()})
                                .to_string(),
                        );
                    }
                }
            }
        });
    }

    /// O laboratório mudou: as sessões refazem a netlist; a de um dispositivo que sumiu acaba.
    pub(crate) async fn atualizar_sessoes(&self, lab: &Laboratorio) {
        let rede = self.sessoes.rede.clone();
        let lab_rede = lab.clone();
        let _ = bloqueante(move || {
            rede.atualizar(&lab_rede);
            Ok(())
        })
        .await;
        let todas: Vec<(String, Arc<Sessao>)> = {
            let m = self.sessoes.mapa.lock().unwrap();
            m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        if todas.is_empty() {
            return;
        }
        let lab = lab.clone();
        let sumidas: Vec<String> = todas
            .iter()
            .filter(|(id, _)| lab.dispositivo(id).is_none())
            .map(|(id, _)| id.clone())
            .collect();
        let removidas: Vec<Arc<Sessao>> = {
            let mut m = self.sessoes.mapa.lock().unwrap();
            sumidas.iter().filter_map(|id| m.remove(id)).collect()
        };
        let restantes: Vec<(String, Arc<Sessao>)> = todas
            .into_iter()
            .filter(|(id, _)| !sumidas.contains(id))
            .collect();
        let _ = bloqueante(move || {
            drop(removidas);
            for (_, s) in &restantes {
                s.atualizar_laboratorio(&lab)?;
            }
            Ok(())
        })
        .await;
    }

    /// `true` se a peça está na bancada de um dispositivo com firmware carregado.
    pub(crate) async fn peca_em_execucao(&self, peca: &str) -> bool {
        let disp = {
            let i = self.interno.lock().await;
            i.lab.peca(peca).map(|p| p.dispositivo.clone())
        };
        disp.is_some_and(|d| self.sessao(&d).is_some())
    }

    async fn carregar_firmware(
        &self,
        disp: String,
        placa: &'static TipoPlaca,
        lab: Laboratorio,
        origem: Origem,
    ) -> Result<(String, Value), String> {
        self.garantir_rede().await;
        let antiga = self.sessoes.mapa.lock().unwrap().remove(&disp);
        let d2 = disp.clone();
        let rede = self.sessoes.rede.clone();
        let s = bloqueante(move || {
            drop(antiga);
            let fw = ler_firmware(
                placa.familia,
                origem.caminho.as_deref(),
                origem.base64.as_deref(),
                origem.bootloader.as_deref(),
                origem.particoes.as_deref(),
                origem.nome.as_deref(),
            )?;
            Sessao::criar_com_rede(placa, fw, &lab, &d2, Some(rede))
        })
        .await?;
        let s = Arc::new(s);
        self.sessoes
            .mapa
            .lock()
            .unwrap()
            .insert(disp.clone(), s.clone());
        self.garantir_relogio();
        self.avisar(&disp, &s);
        let i = &s.info;
        Ok((
            format!(
                "firmware {} ({} bytes) carregado em {disp} ({}); pausado, use executar",
                i.firmware, i.firmware_bytes, i.chip
            ),
            s.estado_json(),
        ))
    }

    /// Trata um comando de execução. Devolve `(mensagem, dados)`.
    pub(crate) async fn executar_execucao(&self, cmd: Comando) -> Result<(String, Value), String> {
        match cmd {
            Comando::FirmwareCarregar {
                dispositivo,
                caminho,
                base64,
                bootloader,
                particoes,
                nome,
            } => {
                let lab = self.interno.lock().await.lab.clone();
                let (disp, placa) = alvo_do_firmware(&lab, dispositivo.as_deref())?;
                self.carregar_firmware(
                    disp,
                    placa,
                    lab,
                    Origem {
                        caminho,
                        base64,
                        bootloader,
                        particoes,
                        nome,
                    },
                )
                .await
            }
            Comando::Compilar {
                pasta,
                codigo,
                fqbn,
                dispositivo,
                nucleo_versao,
                bibliotecas,
                sem_baixar,
            } => {
                let lab = self.interno.lock().await.lab.clone();
                let alvo = match dispositivo.as_deref() {
                    Some(_) => Some(alvo_do_firmware(&lab, dispositivo.as_deref())?),
                    None => None,
                };
                let pasta = match codigo {
                    Some(c) => {
                        let nome = dispositivo.clone().unwrap_or_else(|| "sketch".into());
                        bloqueante(move || gravar_esboco(&nome, &c)).await?
                    }
                    None if pasta.trim().is_empty() => {
                        return Err("informe 'pasta' (pasta do sketch) ou 'codigo'".into())
                    }
                    None => pasta,
                };
                let fqbn = fqbn.or_else(|| {
                    alvo.as_ref()
                        .and_then(|(_, p)| fqbn_padrao(p.chip))
                        .map(str::to_string)
                });
                let r = bloqueante(move || {
                    let mut p = compilar::Pedido::novo(pasta);
                    p.fqbn = fqbn;
                    p.nucleo_versao = nucleo_versao;
                    p.bibliotecas = bibliotecas.unwrap_or_default();
                    p.permitir_download = !sem_baixar.unwrap_or(false);
                    compilar::compilar(&p, &|m| eprintln!("[compilar] {m}"))
                })
                .await?;
                let mut dados = json!({
                    "sucesso": r.sucesso,
                    "fqbn": r.fqbn,
                    "nucleo": r.nucleo.to_string(),
                    "saida": cauda(&r.saida, 6000),
                    "dicas": r.dicas.iter().map(|d| d.formatar()).collect::<Vec<_>>(),
                    "pasta_saida": r.pasta_saida,
                    "artefatos": r.artefatos.iter().map(|a| json!({
                        "tipo": format!("{:?}", a.tipo).to_lowercase(),
                        "caminho": a.caminho, "bytes": a.tamanho,
                    })).collect::<Vec<_>>(),
                });
                if let Some(u) = r.uso {
                    dados["uso"] = json!({
                        "flash_usada": u.flash_usada, "flash_total": u.flash_total,
                        "ram_usada": u.ram_usada, "ram_total": u.ram_total,
                    });
                }
                if !r.sucesso {
                    return Err(format!("a compilação falhou:\n{}", cauda(&r.saida, 3000)));
                }
                let mut msg = format!("compilado para {} ({})", r.fqbn, r.nucleo);
                if let Some((disp, placa)) = alvo {
                    let pasta = r.pasta_saida.to_string_lossy().into_owned();
                    let (m, estado) = self
                        .carregar_firmware(
                            disp,
                            placa,
                            lab,
                            Origem {
                                caminho: Some(pasta),
                                ..Origem::default()
                            },
                        )
                        .await?;
                    msg = format!("{msg}; {m}");
                    dados["execucao"] = estado;
                }
                Ok((msg, dados))
            }
            Comando::Executar {
                dispositivo,
                velocidade,
                por_segundos,
                esperar,
            } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let espera = esperar.unwrap_or(false) && por_segundos.is_some();
                let s2 = s.clone();
                bloqueante(move || {
                    s2.executar(velocidade, por_segundos)?;
                    if espera {
                        s2.esperar_fim(ESPERA_EXECUCAO)?;
                    }
                    Ok(())
                })
                .await?;
                let e = s.estado_json();
                Ok((
                    format!("{disp}: {}", e["estado"].as_str().unwrap_or("rodando")),
                    e,
                ))
            }
            Comando::Pausar { dispositivo } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let s2 = s.clone();
                bloqueante(move || s2.pausar()).await?;
                Ok((format!("{disp} pausado"), s.estado_json()))
            }
            Comando::Reiniciar { dispositivo } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let s2 = s.clone();
                bloqueante(move || s2.reiniciar()).await?;
                Ok((
                    format!("{disp} reiniciado (pausado: use executar)"),
                    s.estado_json(),
                ))
            }
            Comando::SerialLer {
                dispositivo,
                tudo,
                desde,
                porta,
            } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                if let Some(p) = porta.filter(|p| *p != 0) {
                    // UART1–3: registrada a partir da primeira leitura de cada uma.
                    let s2 = s.clone();
                    let t = tudo.unwrap_or(false);
                    let mut v = bloqueante(move || s2.uart_ler(p, t, desde)).await?;
                    let n = v["texto"].as_str().map_or(0, |x| x.chars().count());
                    v["estado"] = s.estado_json()["estado"].clone();
                    v["porta"] = json!(p);
                    return Ok((format!("{disp}: {n} caracteres da UART{p}"), v));
                }
                if let Some(d) = desde {
                    // Leitura da interface: não move o cursor do MCP.
                    let (texto, fim) = s.serial_desde(d);
                    return Ok((
                        format!("{disp}: {} caracteres da serial", texto.chars().count()),
                        json!({ "texto": texto, "fim": fim, "estado": s.estado_json()["estado"] }),
                    ));
                }
                let texto = s.serial_ler(tudo.unwrap_or(false));
                Ok((
                    format!("{disp}: {} caracteres da serial", texto.chars().count()),
                    json!({ "texto": texto, "estado": s.estado_json()["estado"] }),
                ))
            }
            Comando::SerialEscrever {
                dispositivo,
                texto,
                porta,
            } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let n = texto.len();
                let s2 = s.clone();
                let porta = porta.unwrap_or(0);
                bloqueante(move || s2.serial_escrever(porta, texto.into_bytes())).await?;
                Ok((
                    format!("{disp}: {n} bytes enviados à serial {porta}"),
                    json!({ "bytes": n }),
                ))
            }
            Comando::SerialEsperar {
                dispositivo,
                texto,
                timeout,
                porta,
            } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                if porta.unwrap_or(0) != 0 {
                    return Err("só a serial 0 (UART0 / USB) é registrada".into());
                }
                let t = timeout.unwrap_or(ESPERA_PADRAO_SERIAL);
                if !(t.is_finite() && (0.0..=3600.0).contains(&t)) {
                    return Err("timeout deve ficar entre 0 e 3600 segundos".into());
                }
                let procurado = texto.clone();
                let s2 = s.clone();
                let lido =
                    bloqueante(move || s2.serial_esperar(&procurado, Duration::from_secs_f64(t)))
                        .await?;
                Ok((
                    format!("{disp}: '{texto}' apareceu na serial"),
                    json!({ "encontrado": true, "texto": lido }),
                ))
            }
            Comando::PinoLer { dispositivo, pino } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let s2 = s.clone();
                let v = bloqueante(move || s2.pino_ler(&pino)).await?;
                Ok((
                    format!("{disp}: {}", v["pino"].as_str().unwrap_or("pino")),
                    v,
                ))
            }
            Comando::PinoDefinir {
                dispositivo,
                pino,
                nivel,
                milivolts,
            } => {
                let (disp, s) = self.sessao_de(dispositivo.as_deref())?;
                let nivel = nivel.as_ref().map(ler_nivel).transpose()?;
                let s2 = s.clone();
                let v = bloqueante(move || s2.pino_definir(&pino, nivel, milivolts)).await?;
                Ok((
                    format!(
                        "{disp}: {}",
                        v["mensagem"].as_str().unwrap_or("pino definido")
                    ),
                    v,
                ))
            }
            Comando::PecaAjustar {
                peca,
                propriedade,
                valor,
            } => {
                let disp = {
                    let i = self.interno.lock().await;
                    i.lab
                        .peca(&peca)
                        .map(|p| p.dispositivo.clone())
                        .ok_or_else(|| format!("peça '{peca}' não existe"))?
                };
                let (disp, s) = self.sessao_de(Some(&disp))?;
                let s2 = s.clone();
                let v = bloqueante(move || s2.peca_ajustar(&peca, &propriedade, valor)).await?;
                Ok((
                    format!(
                        "{disp}: {}",
                        v["mensagem"].as_str().unwrap_or("peça ajustada")
                    ),
                    v,
                ))
            }
            Comando::TelaCapturar {
                peca,
                dispositivo,
                formato,
            } => {
                let disp = match (&dispositivo, &peca) {
                    (Some(d), _) => Some(d.clone()),
                    (None, Some(p)) => self
                        .interno
                        .lock()
                        .await
                        .lab
                        .peca(p)
                        .map(|p| p.dispositivo.clone()),
                    _ => None,
                };
                let (id, s) = self.sessao_de(disp.as_deref())?;
                let formato = formato.unwrap_or_else(|| "texto".into());
                let s2 = s.clone();
                let v = bloqueante(move || s2.tela(peca.as_deref(), &formato)).await?;
                Ok((format!("{id}: tela capturada"), v))
            }
            Comando::ExecucaoEstado { dispositivo } => {
                if let Some(d) = dispositivo {
                    let (_, s) = self.sessao_de(Some(&d))?;
                    return Ok((format!("estado de {d}"), s.estado_json()));
                }
                let todas = self.execucoes_json();
                Ok((
                    format!(
                        "{} dispositivo(s) com firmware",
                        todas.as_object().map_or(0, Map::len)
                    ),
                    todas,
                ))
            }
            _ => Err("comando não é de execução".into()),
        }
    }
}
