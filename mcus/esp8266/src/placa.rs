//! Placas com ESP8266: o que muda entre elas é o tamanho da flash, o LED e os pinos expostos.
//!
//! Rótulos e LEDs conferidos com as variantes do núcleo Arduino ESP8266 (`variants/nodemcu`,
//! `variants/d1_mini`, `variants/generic`, `pins_arduino.h`): fatos, nenhum código copiado.

use nucleo::PlacaInfo;

/// Uma placa com ESP8266.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placa {
    /// Identificador da linha de comando (`--placa nodemcu`).
    pub id: &'static str,
    pub nome: &'static str,
    pub flash_bytes: usize,
    /// GPIO do LED da placa (`LED_BUILTIN`); acende em nível baixo.
    pub led: u8,
    /// Rótulo impresso na placa → GPIO. `A0` é a entrada analógica (ainda não emulada).
    pub pinos: &'static [(&'static str, u8)],
}

const PINOS_D: &[(&str, u8)] = &[
    ("D0", 16),
    ("D1", 5),
    ("D2", 4),
    ("D3", 0),
    ("D4", 2),
    ("D5", 14),
    ("D6", 12),
    ("D7", 13),
    ("D8", 15),
    ("RX", 3),
    ("TX", 1),
];

pub const NODEMCU: Placa = Placa {
    id: "nodemcu",
    nome: "NodeMCU 1.0 (ESP-12E, 4 MB de flash)",
    flash_bytes: 4 << 20,
    led: 2,
    pinos: PINOS_D,
};

pub const D1_MINI: Placa = Placa {
    id: "d1-mini",
    nome: "Wemos/LOLIN D1 mini (ESP-12F, 4 MB de flash)",
    flash_bytes: 4 << 20,
    led: 2,
    pinos: PINOS_D,
};

pub const ESP01: Placa = Placa {
    id: "esp-01",
    nome: "ESP-01 (1 MB de flash)",
    flash_bytes: 1 << 20,
    led: 1,
    pinos: &[("GPIO0", 0), ("GPIO2", 2), ("TX", 1), ("RX", 3)],
};

pub const PLACAS: &[Placa] = &[NODEMCU, D1_MINI, ESP01];

impl Placa {
    /// Acha pelo id (aceita maiúsculas, `_` e apelidos comuns).
    pub fn por_id(id: &str) -> Option<Placa> {
        let n = id.to_ascii_lowercase().replace(['_', ' '], "-");
        let n = match n.as_str() {
            "nodemcuv2" | "nodemcu-v2" | "nodemcu-1.0" | "esp12e" | "esp-12e" => "nodemcu",
            "d1mini" | "wemos-d1-mini" | "d1-mini-r2" | "lolin-d1-mini" => "d1-mini",
            "esp01" | "esp-01s" | "esp01s" | "esp01-1m" => "esp-01",
            outro => outro,
        };
        PLACAS.iter().copied().find(|p| p.id == n)
    }

    /// GPIO de um rótulo da placa (`D4` → 2); aceita também `GPIOn` e o número puro.
    pub fn gpio(&self, rotulo: &str) -> Option<u8> {
        let r = rotulo.to_ascii_uppercase();
        if let Some(&(_, g)) = self.pinos.iter().find(|(n, _)| *n == r) {
            return Some(g);
        }
        let num = r.strip_prefix("GPIO").unwrap_or(&r);
        num.parse().ok().filter(|&g: &u8| g <= 16)
    }

    pub fn info(&self) -> PlacaInfo {
        PlacaInfo {
            id: self.id,
            nome: self.nome,
            flash_bytes: self.flash_bytes,
            psram_bytes: 0,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn placas_e_rotulos() {
        assert_eq!(Placa::por_id("NodeMCU"), Some(NODEMCU));
        assert_eq!(Placa::por_id("d1_mini"), Some(D1_MINI));
        assert_eq!(Placa::por_id("esp01"), Some(ESP01));
        assert_eq!(Placa::por_id("uno"), None);
        assert_eq!(NODEMCU.gpio("d4"), Some(2));
        assert_eq!(D1_MINI.gpio("D0"), Some(16));
        assert_eq!(ESP01.gpio("GPIO2"), Some(2));
        assert_eq!(ESP01.gpio("D4"), None);
        assert_eq!(NODEMCU.gpio("17"), None);
        assert_eq!(ESP01.flash_bytes, 1 << 20);
    }
}
