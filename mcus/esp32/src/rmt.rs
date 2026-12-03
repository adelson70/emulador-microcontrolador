//! Quadros WS2812 que o RMT do chip transmitiu, já em bits (o esp32sim decodifica os símbolos).
//!
//! S3, C3 e C6 usam o modelo de placa vazio do esp32sim (`NoBoard`); trocamos por este, que só
//! guarda os quadros para a bancada acender o LED RGB da DevKit e as NeoPixels ligadas ao pino.

use std::sync::{Arc, Mutex};

/// Fila compartilhada entre o modelo de placa (dentro do barramento) e o `Esp32`.
pub(crate) type Fila = Arc<Mutex<Vec<(u8, Vec<bool>)>>>;

/// Quadros guardados no máximo entre duas leituras (o resto é descartado).
const MAXIMO: usize = 256;

pub(crate) struct PlacaRmt(pub(crate) Fila);

impl esp_soc::BoardModel for PlacaRmt {
    fn name(&self) -> &'static str {
        "none"
    }

    fn uses_gpio_edges(&self) -> bool {
        false
    }

    fn rmt_frame(&mut self, pin: u8, bits: &[bool]) {
        let mut f = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if f.len() < MAXIMO {
            f.push((pin, bits.to_vec()));
        }
    }
}

/// Bits de um quadro WS2812 (GRB, MSB primeiro) → cores RGB, um item por LED. Bits que não
/// fecham um LED inteiro são ignorados.
pub fn cores_ws2812(bits: &[bool]) -> Vec<[u8; 3]> {
    bits.chunks_exact(24)
        .map(|c| {
            let byte = |i: usize| {
                c[i * 8..i * 8 + 8]
                    .iter()
                    .fold(0u8, |a, &b| (a << 1) | u8::from(b))
            };
            [byte(1), byte(0), byte(2)]
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grb_vira_rgb() {
        let mut bits = vec![];
        for byte in [0x10u8, 0xFF, 0x01] {
            for i in (0..8).rev() {
                bits.push(byte >> i & 1 == 1);
            }
        }
        bits.push(true); // sobra: ignorada
        assert_eq!(cores_ws2812(&bits), vec![[0xFF, 0x10, 0x01]]);
    }
}
