//! Pasta de sketch do Arduino IDE / Arduino CLI: `<nome>.ino` + abas (`.ino`, `.cpp`, `.h`) e,
//! se houver, `sketch.yaml` (formato público do Arduino CLI: `default_fqbn`, `profiles` com
//! `fqbn` e `libraries`).
//!
//! Um sketch não descreve circuito: a importação cria um ESP32 vazio e informa código, placa e
//! bibliotecas. O código ainda não é guardado (o modelo não tem lugar para firmware até a fase 1).

use crate::construtor::{avisar, projeto_de_codigo};
use crate::placas::{self, PlacaOrigem};
use crate::Relatorio;
use laboratorio::Laboratorio;

/// O que o `sketch.yaml` diz que importa para nós.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SketchYaml {
    pub fqbn: Option<String>,
    pub perfil: Option<String>,
    pub bibliotecas: Vec<String>,
}

fn sem_comentario(l: &str) -> &str {
    match l.find(" #") {
        Some(i) => &l[..i],
        None if l.trim_start().starts_with('#') => "",
        None => l,
    }
}

fn limpar(v: &str) -> String {
    v.trim().trim_matches(['"', '\'']).trim().to_string()
}

/// Leitor mínimo do `sketch.yaml` (só as chaves que usamos; não é um YAML completo).
pub fn ler_yaml(txt: &str) -> SketchYaml {
    struct Perfil {
        nome: String,
        fqbn: Option<String>,
        libs: Vec<String>,
    }
    let mut default_fqbn = None;
    let mut default_perfil = None;
    let mut perfis: Vec<Perfil> = vec![];
    let mut em_perfis = false;
    let mut indent_perfil: Option<usize> = None;
    let mut em_libs: Option<usize> = None;
    for bruta in txt.lines() {
        let l = sem_comentario(bruta).trim_end();
        if l.trim().is_empty() {
            continue;
        }
        let indent = l.len() - l.trim_start().len();
        let t = l.trim_start();
        if indent == 0 {
            em_perfis = t.starts_with("profiles:");
            em_libs = None;
            if let Some(v) = t.strip_prefix("default_fqbn:") {
                default_fqbn = Some(limpar(v)).filter(|s| !s.is_empty());
            } else if let Some(v) = t.strip_prefix("default_profile:") {
                default_perfil = Some(limpar(v)).filter(|s| !s.is_empty());
            }
            continue;
        }
        if !em_perfis {
            continue;
        }
        let ip = *indent_perfil.get_or_insert(indent);
        if indent == ip {
            if let Some(nome) = t.strip_suffix(':') {
                perfis.push(Perfil {
                    nome: limpar(nome),
                    fqbn: None,
                    libs: vec![],
                });
            }
            em_libs = None;
            continue;
        }
        let Some(p) = perfis.last_mut() else { continue };
        if let Some(item) = t.strip_prefix("- ") {
            if em_libs.is_some_and(|i| indent >= i) {
                let item = limpar(item);
                if !item.is_empty() {
                    p.libs.push(item);
                }
            }
            continue;
        }
        if t.starts_with("libraries:") {
            em_libs = Some(indent);
        } else {
            if em_libs.is_some_and(|i| indent <= i) {
                em_libs = None;
            }
            if let Some(v) = t.strip_prefix("fqbn:") {
                p.fqbn = Some(limpar(v)).filter(|s| !s.is_empty());
            }
        }
    }
    let escolhido = match &default_perfil {
        Some(n) => perfis.iter().find(|p| &p.nome == n).or(perfis.first()),
        None => perfis.first(),
    };
    SketchYaml {
        fqbn: escolhido.and_then(|p| p.fqbn.clone()).or(default_fqbn),
        perfil: escolhido.map(|p| p.nome.clone()),
        bibliotecas: escolhido.map(|p| p.libs.clone()).unwrap_or_default(),
    }
}

/// Cabeçalhos do núcleo do Arduino/ESP32 e da biblioteca C padrão (não são "bibliotecas").
const NUCLEO: &[&str] = &[
    "arduino.h",
    "wire.h",
    "spi.h",
    "wifi.h",
    "wificlientsecure.h",
    "wificlient.h",
    "httpclient.h",
    "webserver.h",
    "eeprom.h",
    "preferences.h",
    "ticker.h",
    "update.h",
    "esp_now.h",
    "esp_wifi.h",
    "bluetoothserial.h",
    "stdio.h",
    "stdlib.h",
    "string.h",
    "math.h",
    "stdint.h",
    "stdbool.h",
    "time.h",
    "ctype.h",
    "sd.h",
    "fs.h",
    "spiffs.h",
    "littlefs.h",
    "esp32-hal.h",
    "hardwareserial.h",
];

/// `#include <Foo.h>` que não é do núcleo: indício de biblioteca usada.
pub fn includes_de_bibliotecas(codigo: &[(String, String)]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for (_, texto) in codigo {
        for l in texto.lines() {
            let l = l.trim_start();
            let Some(r) = l.strip_prefix('#') else {
                continue;
            };
            let Some(r) = r.trim_start().strip_prefix("include") else {
                continue;
            };
            let r = r.trim();
            let Some(h) = r.strip_prefix('<').and_then(|r| r.split_once('>')) else {
                continue;
            };
            let h = h.0.trim();
            let baixo = h.to_lowercase();
            if !baixo.ends_with(".h")
                || NUCLEO.contains(&baixo.as_str())
                || baixo.starts_with("esp")
                || baixo.contains('/')
            {
                continue;
            }
            let item = format!("#include <{h}>");
            if !v.contains(&item) {
                v.push(item);
            }
        }
    }
    v
}

pub fn importar(
    lab: &mut Laboratorio,
    codigo: &[(String, String)],
    yaml: Option<&str>,
    nome: Option<&str>,
) -> Result<Relatorio, String> {
    if !codigo
        .iter()
        .any(|(n, _)| n.to_lowercase().ends_with(".ino"))
    {
        return Err("a pasta não tem nenhum arquivo .ino (sketch do Arduino IDE)".into());
    }
    let mut avisos = vec![];
    let mut bibliotecas = vec![];
    let mut placa: Option<PlacaOrigem> = None;
    match yaml {
        Some(y) => {
            let y = ler_yaml(y);
            match &y.fqbn {
                Some(f) => placa = Some(placas::de_fqbn(f)),
                None => avisar(
                    &mut avisos,
                    "sketch.yaml sem fqbn (default_fqbn ou perfil); placa não informada".into(),
                ),
            }
            if let Some(p) = &y.perfil {
                avisar(&mut avisos, format!("perfil '{p}' do sketch.yaml usado"));
            }
            bibliotecas = y.bibliotecas;
        }
        None => avisar(
            &mut avisos,
            "sem sketch.yaml: a placa não foi informada".into(),
        ),
    }
    for i in includes_de_bibliotecas(codigo) {
        if !bibliotecas.contains(&i) {
            bibliotecas.push(i);
        }
    }
    projeto_de_codigo(
        lab,
        "Arduino IDE",
        nome,
        placa,
        Some("arduino".into()),
        codigo,
        bibliotecas,
        avisos,
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    const YAML: &str = r#"
default_fqbn: esp32:esp32:esp32doit-devkit-v1  # placa padrão
default_port: COM3
default_profile: producao
profiles:
  teste:
    fqbn: arduino:avr:uno
    libraries:
      - Servo (1.2.1)
  producao:
    notes: "versão final"
    fqbn: esp32:esp32:esp32
    platforms:
      - platform: esp32:esp32 (2.0.14)
    libraries:
      - Adafruit SSD1306 (2.5.7)
      - "DHT sensor library (1.4.4)"
"#;

    #[test]
    fn le_o_perfil_escolhido() {
        let y = ler_yaml(YAML);
        assert_eq!(y.fqbn.as_deref(), Some("esp32:esp32:esp32"));
        assert_eq!(y.perfil.as_deref(), Some("producao"));
        assert_eq!(
            y.bibliotecas,
            vec!["Adafruit SSD1306 (2.5.7)", "DHT sensor library (1.4.4)"]
        );
    }

    #[test]
    fn so_default_fqbn() {
        let y = ler_yaml("default_fqbn: arduino:avr:uno\n");
        assert_eq!(y.fqbn.as_deref(), Some("arduino:avr:uno"));
        assert!(y.perfil.is_none());
    }

    #[test]
    fn includes() {
        let c = vec![(
            "a.ino".to_string(),
            "#include <Arduino.h>\n#include <WiFi.h>\n#include <PubSubClient.h>\n# include <DHT.h>\n#include \"local.h\"\n#include <esp_sleep.h>\n".to_string(),
        )];
        assert_eq!(
            includes_de_bibliotecas(&c),
            vec!["#include <PubSubClient.h>", "#include <DHT.h>"]
        );
    }
}
