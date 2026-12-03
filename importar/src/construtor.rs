//! Ajudantes comuns dos importadores: tudo é criado pelos mesmos comandos da interface e do MCP
//! (`laboratorio::aplicar`), então a validação é a mesma.

use crate::ArquivoCodigo;
use laboratorio::{aplicar, Comando, Laboratorio};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub fn cmd(v: Value) -> Result<Comando, String> {
    serde_json::from_value(v).map_err(|e| format!("comando interno inválido: {e}"))
}

/// Acrescenta o aviso se ainda não existe.
pub fn avisar(avisos: &mut Vec<String>, m: String) {
    if !avisos.contains(&m) {
        avisos.push(m);
    }
}

/// Cria um ESP32 DevKit V1 novo e devolve o id.
pub fn criar_esp(lab: &mut Laboratorio, nome: Option<&str>) -> Result<String, String> {
    criar_placa(lab, "esp32-devkit-v1", nome)
}

/// Cria um microcontrolador do catálogo (`arduino-uno`, `esp32-s3-devkitc-1`…) e devolve o id.
pub fn criar_placa(
    lab: &mut Laboratorio,
    tipo: &str,
    nome: Option<&str>,
) -> Result<String, String> {
    let mut d = json!({"acao": "dispositivo_adicionar", "tipo": tipo});
    if let Some(n) = nome.filter(|n| !n.trim().is_empty()) {
        d["nome"] = json!(n);
    }
    let r = aplicar(lab, cmd(d)?)?;
    r.dados["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "dispositivo criado sem id".to_string())
}

/// Cria uma peça. Se o encaixe for recusado, a peça fica solta e o motivo vira aviso.
/// Devolve o id e quantas pernas ficaram encaixadas.
#[allow(clippy::too_many_arguments)]
pub fn criar_peca(
    lab: &mut Laboratorio,
    disp: &str,
    tipo: &str,
    propriedades: &Map<String, Value>,
    encaixe: Option<&BTreeMap<String, String>>,
    rotacao: i32,
    origem: &str,
    avisos: &mut Vec<String>,
) -> Result<(String, usize), String> {
    let mut pedido = json!({
        "acao": "peca_adicionar", "dispositivo": disp, "tipo": tipo, "propriedades": propriedades,
    });
    if rotacao != 0 {
        pedido["rotacao"] = json!(rotacao);
    }
    if let Some(e) = encaixe.filter(|e| !e.is_empty()) {
        pedido["encaixe"] = json!(e);
    }
    let tinha = encaixe.map_or(0, BTreeMap::len);
    let r = match aplicar(lab, cmd(pedido.clone())?) {
        Ok(r) => r,
        Err(e) if tinha > 0 => {
            avisar(
                avisos,
                format!("{origem}: encaixe na protoboard recusado ({e}); a peça ficou solta"),
            );
            pedido.as_object_mut().unwrap().remove("encaixe");
            let r = aplicar(lab, cmd(pedido)?)?;
            let id = r.dados["id"].as_str().unwrap_or_default().to_string();
            return Ok((id, 0));
        }
        Err(e) => return Err(format!("{origem}: {e}")),
    };
    let id = r.dados["id"].as_str().unwrap_or_default().to_string();
    Ok((id, tinha))
}

/// Liga um fio; erro vira aviso. Devolve se o fio foi criado.
pub fn ligar(
    lab: &mut Laboratorio,
    disp: &str,
    de: &str,
    para: &str,
    cor: Option<&str>,
    avisos: &mut Vec<String>,
) -> bool {
    let mut pedido = json!({"acao": "fio_ligar", "dispositivo": disp, "de": de, "para": para});
    if let Some(c) = cor {
        pedido["cor"] = json!(c);
    }
    let Ok(c) = cmd(pedido) else { return false };
    match aplicar(lab, c) {
        Ok(_) => true,
        Err(e) => {
            avisar(avisos, format!("fio {de} → {para} não criado: {e}"));
            false
        }
    }
}

pub fn resumo_codigo(codigo: &[(String, String)]) -> Vec<ArquivoCodigo> {
    codigo
        .iter()
        .map(|(arquivo, texto)| ArquivoCodigo {
            arquivo: arquivo.clone(),
            linhas: texto.lines().count(),
            bytes: texto.len(),
        })
        .collect()
}

/// Importação de um projeto que é só código (Arduino IDE, PlatformIO): cria um ESP32 vazio
/// (sem peças nem fios) e informa placa, framework, bibliotecas e arquivos de código.
/// Placa sem equivalente no catálogo (ESP8266, ESP32-S2/H2/P4, Leonardo…) é recusada com erro
/// claro: ligar o código a outro chip enganaria.
#[allow(clippy::too_many_arguments)]
pub fn projeto_de_codigo(
    lab: &mut Laboratorio,
    formato: &'static str,
    nome: Option<&str>,
    placa: Option<crate::placas::PlacaOrigem>,
    framework: Option<String>,
    codigo: &[(String, String)],
    bibliotecas: Vec<String>,
    mut avisos: Vec<String>,
) -> Result<crate::Relatorio, String> {
    let mut placa_txt = None;
    match &placa {
        Some(p) if !p.suportada => {
            return Err(format!(
                "a placa '{}' ({}) não existe no catálogo do emulador (há ESP32 DevKit V1, ESP32-S3/C3/C6, \
                 Arduino Uno e Mega e Raspberry Pi Pico). {} arquivo(s) de código lido(s); nada foi importado.",
                p.id,
                p.familia,
                codigo.len()
            ));
        }
        Some(p) => {
            placa_txt = Some(format!("{} ({})", p.id, p.familia));
            if let Some(n) = &p.nota {
                avisar(&mut avisos, format!("{}: {n}", p.id));
            }
        }
        None => avisar(
            &mut avisos,
            "o projeto não informa a placa; assumido ESP32 DevKit V1".into(),
        ),
    }
    if codigo.is_empty() {
        avisar(&mut avisos, "nenhum arquivo de código encontrado".into());
    }
    avisar(
        &mut avisos,
        "projeto só de código: o microcontrolador foi criado sem peças nem fios; monte a bancada com peca_adicionar e fio_ligar".into(),
    );
    let tipo = placa
        .as_ref()
        .and_then(|p| p.dispositivo)
        .unwrap_or("esp32-devkit-v1");
    let disp = criar_placa(lab, tipo, nome)?;
    Ok(crate::Relatorio {
        formato,
        dispositivo: disp,
        pecas: vec![],
        fios: 0,
        encaixes: 0,
        nao_importadas: vec![],
        avisos,
        codigo: resumo_codigo(codigo),
        bibliotecas,
        placa: placa_txt,
        framework,
    })
}
