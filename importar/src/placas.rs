//! Placas citadas em projetos de outros serviços (FQBN do Arduino CLI, `board` do PlatformIO) →
//! família de chip e se o catálogo do emulador já tem equivalente.
//!
//! O catálogo tem ESP32 DevKit V1, ESP32-S3/C3/C6 DevKit, Arduino Uno e Mega e Raspberry Pi
//! Pico (`dispositivo`). Placa sem equivalente (ESP8266, ESP32-S2/H2/P4, Leonardo…) é recusada
//! com um erro claro.

/// Placa de origem, já classificada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacaOrigem {
    /// Como veio no projeto (`esp32:esp32:esp32doit-devkit-v1`, `esp32dev`…).
    pub id: String,
    /// `ESP32`, `ESP32-S3`, `ESP8266`, `AVR`, `RP2040` ou `desconhecida`.
    pub familia: &'static str,
    /// Tem equivalente no catálogo?
    pub suportada: bool,
    /// Tipo do dispositivo do catálogo que recebe o projeto (`esp32-devkit-v1`, `arduino-uno`…).
    pub dispositivo: Option<&'static str>,
    /// Diferença que o usuário precisa saber (vira aviso).
    pub nota: Option<String>,
}

const DEVKIT_V1: &[&str] = &[
    "esp32",
    "esp32dev",
    "esp32doit-devkit-v1",
    "esp32-devkitlipo",
    "nodemcu-32s",
    "az-delivery-devkit-v4",
    "esp-wrover-kit",
    "esp32-wrover-kit",
];

/// Classifica pela plataforma (`esp32`, `espressif32`, `arduino:avr`…) e pelo id da placa.
pub fn classificar(plataforma: &str, placa: &str) -> PlacaOrigem {
    let plat = plataforma.trim().to_lowercase();
    let b = placa.trim().to_lowercase();
    let mk = |familia, dispositivo: Option<&'static str>, nota: Option<&str>| PlacaOrigem {
        id: placa.trim().to_string(),
        familia,
        suportada: dispositivo.is_some(),
        dispositivo,
        nota: nota.map(str::to_string),
    };
    // Outros chips da Espressif: S3, C3 e C6 têm DevKit no catálogo; S2, H2 e P4 não.
    if b.starts_with("esp32") {
        let resto = b.trim_start_matches("esp32").trim_start_matches(['-', '_']);
        let mut cs = resto.chars();
        if let (Some(a), Some(n)) = (cs.next(), cs.next()) {
            if "schp".contains(a) && n.is_ascii_digit() {
                let (familia, disp) = match (a, n) {
                    ('s', '2') => ("ESP32-S2", None),
                    ('s', _) => ("ESP32-S3", Some("esp32-s3-devkitc-1")),
                    ('c', '3') => ("ESP32-C3", Some("esp32-c3-devkitm-1")),
                    ('c', '6') => ("ESP32-C6", Some("esp32-c6-devkitc-1")),
                    ('c', _) => ("ESP32-C2/C5", None),
                    ('h', _) => ("ESP32-H2", None),
                    _ => ("ESP32-P4", None),
                };
                let nota = disp.and_then(|d| {
                    (!b.contains("devkit")).then_some(match d {
                        "esp32-s3-devkitc-1" => {
                            "placa tratada como ESP32-S3-DevKitC-1: a pinagem pode ser diferente"
                        }
                        "esp32-c3-devkitm-1" => {
                            "placa tratada como ESP32-C3-DevKitM-1: a pinagem pode ser diferente"
                        }
                        _ => "placa tratada como ESP32-C6-DevKitC-1: a pinagem pode ser diferente",
                    })
                });
                return mk(familia, disp, nota);
            }
        }
    }
    if plat.contains("esp8266") || plat.contains("espressif8266") {
        return mk("ESP8266", None, None);
    }
    if ["esp01", "esp12", "nodemcuv2", "d1_mini", "huzzah"]
        .iter()
        .any(|p| b.starts_with(p))
    {
        return mk("ESP8266", None, None);
    }
    let pico = |b: &str| {
        let nota = (b.contains("picow") || b.contains("pico_w") || b.contains("pico-w"))
            .then_some("Pico W tratado como Pico: o Wi-Fi (CYW43) não é emulado");
        mk("RP2040", Some("raspberry-pi-pico"), nota)
    };
    if plat.contains("rp2040") || plat.contains("raspberrypi") || plat.contains("mbed_rp2040") {
        return pico(&b);
    }
    let espressif = plat.contains("esp32") || plat.contains("espressif");
    if !espressif && (b.starts_with("pico") || b.starts_with("rpipico") || b.contains("rp2040")) {
        return pico(&b);
    }
    let avr = |b: &str| {
        if b.starts_with("mega") || b.contains("2560") {
            mk("AVR", Some("arduino-mega"), None)
        } else if b.starts_with("leonardo") || b.starts_with("micro") || b.contains("32u4") {
            mk("AVR", None, None)
        } else if b.starts_with("uno") || b.is_empty() {
            mk("AVR", Some("arduino-uno"), None)
        } else {
            mk(
                "AVR",
                Some("arduino-uno"),
                Some(
                    "placa AVR tratada como Arduino Uno (ATmega328P): a pinagem pode ser diferente",
                ),
            )
        }
    };
    if plat.contains("avr") || plat.contains("atmel") {
        return avr(&b);
    }
    if !espressif
        && ["uno", "nano", "mega", "leonardo", "micro", "atmega", "pro"]
            .iter()
            .any(|p| b.starts_with(p))
    {
        return avr(&b);
    }
    if espressif || b.starts_with("esp32") || b.starts_with("pico32") {
        if DEVKIT_V1.contains(&b.as_str()) {
            return mk("ESP32", Some("esp32-devkit-v1"), None);
        }
        return mk(
            "ESP32",
            Some("esp32-devkit-v1"),
            Some(
                "placa ESP32 tratada como ESP32 DevKit V1 (30 pinos): a pinagem pode ser diferente",
            ),
        );
    }
    mk("desconhecida", None, None)
}

/// FQBN do Arduino CLI (`fabricante:arquitetura:placa[:opções]`).
pub fn de_fqbn(fqbn: &str) -> PlacaOrigem {
    let mut partes = fqbn.trim().split(':');
    let fab = partes.next().unwrap_or("");
    let arq = partes.next().unwrap_or("");
    let placa = partes.next().unwrap_or("");
    let mut p = classificar(&format!("{fab}:{arq}"), placa);
    p.id = fqbn.trim().to_string();
    p
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fqbn() {
        let p = de_fqbn("esp32:esp32:esp32doit-devkit-v1");
        assert!(p.suportada && p.nota.is_none() && p.familia == "ESP32");
        let p = de_fqbn("esp32:esp32:esp32:PSRAM=disabled");
        assert!(p.suportada && p.nota.is_none(), "{p:?}");
        let p = de_fqbn("esp32:esp32:esp32s3");
        assert_eq!(p.dispositivo, Some("esp32-s3-devkitc-1"));
        assert_eq!(p.familia, "ESP32-S3");
        assert!(!de_fqbn("esp32:esp32:esp32s2").suportada);
        assert_eq!(de_fqbn("arduino:avr:uno").familia, "AVR");
        assert_eq!(de_fqbn("arduino:avr:uno").dispositivo, Some("arduino-uno"));
        assert_eq!(
            de_fqbn("arduino:avr:mega:cpu=atmega2560").dispositivo,
            Some("arduino-mega")
        );
        assert!(de_fqbn("arduino:avr:nano").nota.is_some());
        assert!(!de_fqbn("arduino:avr:leonardo").suportada);
        assert_eq!(
            de_fqbn("rp2040:rp2040:rpipico").dispositivo,
            Some("raspberry-pi-pico")
        );
        assert_eq!(
            de_fqbn("esp32:esp32:esp32c6").dispositivo,
            Some("esp32-c6-devkitc-1")
        );
        assert_eq!(de_fqbn("esp8266:esp8266:nodemcuv2").familia, "ESP8266");
        assert_eq!(de_fqbn("rp2040:rp2040:rpipico").familia, "RP2040");
        assert_eq!(de_fqbn("x:y:z").familia, "desconhecida");
        let p = de_fqbn("esp32:esp32:lolin32");
        assert!(p.suportada && p.nota.is_some());
    }

    #[test]
    fn placas_do_platformio() {
        assert!(classificar("espressif32", "esp32dev").suportada);
        assert_eq!(
            classificar("espressif32", "esp32-s3-devkitc-1").familia,
            "ESP32-S3"
        );
        assert_eq!(
            classificar("espressif32", "esp32-c3-devkitm-1").familia,
            "ESP32-C3"
        );
        assert!(classificar("espressif32", "esp32-c3-devkitm-1")
            .nota
            .is_none());
        assert!(classificar("espressif32", "esp32-s3-box").nota.is_some());
        assert_eq!(classificar("atmelavr", "uno").familia, "AVR");
        assert_eq!(classificar("espressif8266", "nodemcuv2").familia, "ESP8266");
        assert_eq!(classificar("raspberrypi", "pico").familia, "RP2040");
        assert_eq!(classificar("espressif32", "pico32").familia, "ESP32");
        let p = classificar("espressif32", "esp32cam");
        assert!(p.suportada && p.nota.is_some());
    }
}
