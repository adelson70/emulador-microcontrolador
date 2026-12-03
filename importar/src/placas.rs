//! Placas citadas em projetos de outros serviços (FQBN do Arduino CLI, `board` do PlatformIO) →
//! família de chip e se o catálogo do emulador já tem equivalente.
//!
//! Hoje só o ESP32 DevKit V1 existe no catálogo. As outras famílias entram nas fases 6 a 8
//! (ESP8266, AVR, RP2040): até lá o importador diz o que é a placa e recusa com um erro claro.

/// Placa de origem, já classificada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacaOrigem {
    /// Como veio no projeto (`esp32:esp32:esp32doit-devkit-v1`, `esp32dev`…).
    pub id: String,
    /// `ESP32`, `ESP32-S3`, `ESP8266`, `AVR`, `RP2040` ou `desconhecida`.
    pub familia: &'static str,
    /// Tem equivalente no catálogo (ESP32 DevKit V1)?
    pub suportada: bool,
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
    let mk = |familia, suportada, nota: Option<&str>| PlacaOrigem {
        id: placa.trim().to_string(),
        familia,
        suportada,
        nota: nota.map(str::to_string),
    };
    // Outros chips da Espressif (S2, S3, C3, C6, H2, P4): núcleo diferente, ainda não existe.
    if b.starts_with("esp32") {
        let resto = b.trim_start_matches("esp32").trim_start_matches(['-', '_']);
        let mut cs = resto.chars();
        if let (Some(a), Some(n)) = (cs.next(), cs.next()) {
            if "schp".contains(a) && n.is_ascii_digit() {
                let familia = match a {
                    's' if n == '2' => "ESP32-S2",
                    's' => "ESP32-S3",
                    'c' => "ESP32-C3/C6",
                    'h' => "ESP32-H2",
                    _ => "ESP32-P4",
                };
                return mk(familia, false, None);
            }
        }
    }
    if plat.contains("esp8266") || plat.contains("espressif8266") {
        return mk("ESP8266", false, None);
    }
    if ["esp01", "esp12", "nodemcuv2", "d1_mini", "huzzah"]
        .iter()
        .any(|p| b.starts_with(p))
    {
        return mk("ESP8266", false, None);
    }
    if plat.contains("rp2040") || plat.contains("raspberrypi") || plat.contains("mbed_rp2040") {
        return mk("RP2040", false, None);
    }
    let espressif = plat.contains("esp32") || plat.contains("espressif");
    if !espressif && (b.starts_with("pico") || b.starts_with("rpipico") || b.contains("rp2040")) {
        return mk("RP2040", false, None);
    }
    if plat.contains("avr") || plat.contains("atmel") {
        return mk("AVR", false, None);
    }
    if !espressif
        && ["uno", "nano", "mega", "leonardo", "micro", "atmega", "pro"]
            .iter()
            .any(|p| b.starts_with(p))
    {
        return mk("AVR", false, None);
    }
    if espressif || b.starts_with("esp32") || b.starts_with("pico32") {
        if DEVKIT_V1.contains(&b.as_str()) {
            return mk("ESP32", true, None);
        }
        return mk(
            "ESP32",
            true,
            Some(
                "placa ESP32 tratada como ESP32 DevKit V1 (30 pinos): a pinagem pode ser diferente",
            ),
        );
    }
    mk("desconhecida", false, None)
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
        assert!(!p.suportada);
        assert_eq!(p.familia, "ESP32-S3");
        assert_eq!(de_fqbn("arduino:avr:uno").familia, "AVR");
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
            "ESP32-C3/C6"
        );
        assert_eq!(classificar("atmelavr", "uno").familia, "AVR");
        assert_eq!(classificar("espressif8266", "nodemcuv2").familia, "ESP8266");
        assert_eq!(classificar("raspberrypi", "pico").familia, "RP2040");
        assert_eq!(classificar("espressif32", "pico32").familia, "ESP32");
        let p = classificar("espressif32", "esp32cam");
        assert!(p.suportada && p.nota.is_some());
    }
}
