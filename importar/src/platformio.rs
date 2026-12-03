//! PlatformIO: `platformio.ini` (formato INI documentado) + `src/` e `include/`.
//!
//! Lê `[platformio] default_envs`, o ambiente escolhido (`[env:nome]`, com `[env]` comum e
//! `extends`), `platform`, `board`, `framework` e `lib_deps` (inclusive `${secao.chave}`).
//! Um projeto PlatformIO não descreve circuito: a importação cria um ESP32 vazio e informa código,
//! placa, framework e bibliotecas.

use crate::construtor::{avisar, projeto_de_codigo};
use crate::placas;
use crate::Relatorio;
use laboratorio::Laboratorio;
use std::collections::BTreeMap;

type Secao = BTreeMap<String, String>;

/// Seções do INI na ordem em que aparecem. Valores de várias linhas são juntados com `\n`.
pub fn ler_ini(txt: &str) -> Vec<(String, Secao)> {
    let mut v: Vec<(String, Secao)> = vec![];
    let mut ultima: Option<String> = None;
    for bruta in txt.lines() {
        let t = bruta.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            v.push((t[1..t.len() - 1].trim().to_string(), Secao::new()));
            ultima = None;
            continue;
        }
        let Some((_, sec)) = v.last_mut() else {
            continue;
        };
        let continuacao = bruta.starts_with([' ', '\t']);
        if continuacao {
            if let Some(k) = &ultima {
                let e = sec.entry(k.clone()).or_default();
                if !e.is_empty() {
                    e.push('\n');
                }
                e.push_str(t);
                continue;
            }
        }
        let sep = t.find(['=', ':']);
        if let Some(i) = sep {
            let k = t[..i].trim().to_string();
            sec.insert(k.clone(), t[i + 1..].trim().to_string());
            ultima = Some(k);
        }
    }
    v
}

fn secao<'a>(ini: &'a [(String, Secao)], nome: &str) -> Option<&'a Secao> {
    ini.iter().find(|(n, _)| n == nome).map(|(_, s)| s)
}

/// Valor de `chave` no ambiente: ele mesmo, depois `extends`, depois `[env]`.
fn valor(ini: &[(String, Secao)], amb: &str, chave: &str, fundo: u32) -> Option<String> {
    if fundo > 6 {
        return None;
    }
    let s = secao(ini, amb)?;
    if let Some(v) = s.get(chave) {
        return Some(v.clone());
    }
    if let Some(ext) = s.get("extends") {
        for e in ext
            .split([',', '\n'])
            .map(str::trim)
            .filter(|e| !e.is_empty())
        {
            if let Some(v) = valor(ini, e, chave, fundo + 1) {
                return Some(v);
            }
        }
    }
    if amb != "env" {
        if let Some(v) = secao(ini, "env").and_then(|s| s.get(chave)) {
            return Some(v.clone());
        }
    }
    None
}

/// Troca `${secao.chave}` pelo valor (uma passada por nível, até 4 níveis).
fn expandir(ini: &[(String, Secao)], texto: &str, nivel: u32) -> String {
    if nivel > 4 || !texto.contains("${") {
        return texto.to_string();
    }
    let mut saida = String::new();
    let mut resto = texto;
    while let Some(i) = resto.find("${") {
        saida.push_str(&resto[..i]);
        let Some(f) = resto[i..].find('}') else {
            saida.push_str(&resto[i..]);
            resto = "";
            break;
        };
        let ref_ = &resto[i + 2..i + f];
        let sub = ref_
            .rsplit_once('.')
            .and_then(|(sec, chave)| valor(ini, sec, chave, 0))
            .map(|v| expandir(ini, &v, nivel + 1));
        if let Some(s) = sub {
            saida.push_str(&s);
        }
        resto = &resto[i + f + 1..];
    }
    saida.push_str(resto);
    saida
}

fn lista(v: &str) -> Vec<String> {
    let un_linha = !v.contains('\n');
    v.split(['\n'])
        .flat_map(|l| {
            if un_linha {
                l.split(',').map(str::to_string).collect::<Vec<_>>()
            } else {
                vec![l.to_string()]
            }
        })
        .map(|l| {
            let l = l.split(" ;").next().unwrap_or("").trim().to_string();
            l.split(" #").next().unwrap_or("").trim().to_string()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn importar(
    lab: &mut Laboratorio,
    ini_txt: &str,
    codigo: &[(String, String)],
    nome: Option<&str>,
) -> Result<Relatorio, String> {
    let ini = ler_ini(ini_txt);
    let envs: Vec<&str> = ini
        .iter()
        .filter_map(|(n, _)| n.strip_prefix("env:").map(str::trim))
        .collect();
    if envs.is_empty() {
        return Err("o platformio.ini não tem nenhum ambiente ([env:nome])".into());
    }
    let mut avisos = vec![];
    let padrao = secao(&ini, "platformio")
        .and_then(|s| s.get("default_envs"))
        .and_then(|v| lista(v).into_iter().next());
    let escolhido = match padrao {
        Some(p) if envs.contains(&p.as_str()) => p,
        Some(p) => {
            avisar(
                &mut avisos,
                format!(
                    "default_envs cita '{p}', que não existe; usado '{}'",
                    envs[0]
                ),
            );
            envs[0].to_string()
        }
        None => envs[0].to_string(),
    };
    if envs.len() > 1 {
        avisar(
            &mut avisos,
            format!(
                "o platformio.ini tem {} ambientes ({}); importado '{escolhido}'",
                envs.len(),
                envs.join(", ")
            ),
        );
    }
    let amb = format!("env:{escolhido}");
    let pega = |k: &str| valor(&ini, &amb, k, 0).map(|v| expandir(&ini, &v, 0));
    let plataforma = pega("platform").unwrap_or_default();
    let plataforma_nome = plataforma
        .split('@')
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let placa = pega("board").filter(|b| !b.trim().is_empty());
    let frameworks = pega("framework").map(|f| lista(&f)).unwrap_or_default();
    let mut bibliotecas = vec![];
    for l in pega("lib_deps").map(|v| lista(&v)).unwrap_or_default() {
        if !bibliotecas.contains(&l) {
            bibliotecas.push(l);
        }
    }
    let placa = match placa {
        Some(b) => Some(placas::classificar(&plataforma_nome, &b)),
        None => {
            avisar(
                &mut avisos,
                format!("o ambiente '{escolhido}' não tem 'board'; placa não informada"),
            );
            None
        }
    };
    if frameworks.iter().any(|f| f == "espidf") {
        avisar(
            &mut avisos,
            "framework espidf: o código é C do ESP-IDF; o firmware só roda a partir da fase 1"
                .into(),
        );
    }
    if frameworks.is_empty() {
        avisar(
            &mut avisos,
            format!("o ambiente '{escolhido}' não tem 'framework'"),
        );
    }
    projeto_de_codigo(
        lab,
        "PlatformIO",
        nome,
        placa,
        (!frameworks.is_empty()).then(|| frameworks.join(", ")),
        codigo,
        bibliotecas,
        avisos,
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    const INI: &str = r#"
; projeto de teste
[platformio]
default_envs = placa

[common]
lib_deps =
    knolleary/PubSubClient@^2.8
    adafruit/Adafruit SSD1306 ; display

[env]
framework = arduino
monitor_speed = 115200

[env:placa]
platform = espressif32@6.5.0
board = esp32dev
lib_deps =
    ${common.lib_deps}
    bblanchon/ArduinoJson@^7

[env:uno]
platform = atmelavr
board = uno
"#;

    #[test]
    fn escolhe_default_envs_e_expande() {
        let mut lab = Laboratorio::novo("t");
        let codigo = vec![("src/main.cpp".to_string(), "void setup(){}\n".to_string())];
        let r = importar(&mut lab, INI, &codigo, Some("meu")).unwrap();
        assert_eq!(r.placa.as_deref(), Some("esp32dev (ESP32)"));
        assert_eq!(r.framework.as_deref(), Some("arduino"));
        assert_eq!(
            r.bibliotecas,
            vec![
                "knolleary/PubSubClient@^2.8",
                "adafruit/Adafruit SSD1306",
                "bblanchon/ArduinoJson@^7"
            ]
        );
        assert_eq!(r.codigo.len(), 1);
        assert!(
            r.avisos.iter().any(|a| a.contains("2 ambientes")),
            "{:?}",
            r.avisos
        );
        assert_eq!(lab.dispositivo("esp32-1").unwrap().nome, "meu");
    }

    #[test]
    fn placa_sem_equivalente_e_recusada_sem_mudar_o_laboratorio() {
        let ini = "[env:d1]\nplatform = espressif8266\nboard = nodemcuv2\nframework = arduino\n";
        let mut lab = Laboratorio::novo("t");
        let e = importar(&mut lab, ini, &[], None).unwrap_err();
        assert!(e.contains("ESP8266"), "{e}");
        assert!(lab.dispositivos.is_empty());
    }

    #[test]
    fn placa_avr_vira_arduino_uno() {
        let ini = INI.replace("default_envs = placa", "default_envs = uno");
        let mut lab = Laboratorio::novo("t");
        let r = importar(&mut lab, &ini, &[], None).unwrap();
        assert_eq!(lab.dispositivo(&r.dispositivo).unwrap().tipo, "arduino-uno");
    }

    #[test]
    fn extends_e_continuacao() {
        let ini = "[env:a]\nplatform = espressif32\nboard = esp32dev\nframework = arduino\n\n[env:b]\nextends = env:a\nboard = esp32-s3-devkitc-1\n";
        let v = ler_ini(ini);
        assert_eq!(
            valor(&v, "env:b", "framework", 0).as_deref(),
            Some("arduino")
        );
        assert_eq!(
            valor(&v, "env:b", "board", 0).as_deref(),
            Some("esp32-s3-devkitc-1")
        );
    }

    #[test]
    fn sem_ambiente() {
        let mut lab = Laboratorio::novo("t");
        assert!(importar(&mut lab, "[platformio]\n", &[], None).is_err());
    }
}
