//! Modelo de placa do laboratório: o `none` do esp32sim (nenhum dispositivo na placa) mais duas
//! filas para a bancada:
//!
//! - quadros WS2812 que o RMT transmitiu, já em bits (o esp32sim decodifica os símbolos): acendem
//!   o LED RGB das DevKits e as NeoPixels ligadas ao pino;
//! - bytes das UART1/UART2 (a UART0 já sai pelo console). Só com `uarts = true`, porque
//!   `uses_uart_pins` liga a decodificação de rotas no barramento e, no clássico, desliga o salto
//!   do tempo ocioso ([`crate::ocioso`]). O `Esp32` liga sob demanda (primeiro `uart_ler(1|2)`).

use std::sync::{Arc, Mutex};

/// Filas compartilhadas entre o modelo de placa (dentro do barramento) e o `Esp32`.
#[derive(Default)]
pub(crate) struct Filas {
    pub(crate) rmt: Mutex<Vec<(u8, Vec<bool>)>>,
    /// `(porta, byte)` das UARTs 1 e 2.
    pub(crate) uart: Mutex<Vec<(u8, u8)>>,
}

pub(crate) type Fila = Arc<Filas>;

/// Quadros RMT guardados no máximo entre duas leituras (o resto é descartado).
const MAXIMO_QUADROS: usize = 256;
/// Bytes de UART1/2 guardados no máximo entre duas leituras.
const MAXIMO_UART: usize = 64 * 1024;

pub(crate) struct PlacaRmt {
    pub(crate) filas: Fila,
    pub(crate) uarts: bool,
}

fn travar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl esp_soc::BoardModel for PlacaRmt {
    fn name(&self) -> &'static str {
        "none"
    }

    fn uses_gpio_edges(&self) -> bool {
        false
    }

    fn uses_uart_pins(&self) -> bool {
        self.uarts
    }

    fn rmt_frame(&mut self, pin: u8, bits: &[bool]) {
        let mut f = travar(&self.filas.rmt);
        if f.len() < MAXIMO_QUADROS {
            f.push((pin, bits.to_vec()));
        }
    }

    fn uart_tx(&mut self, _cycle: u64, route: esp_soc::uart::UartRoute, byte: u8) {
        if !(1..=2).contains(&route.port) {
            return;
        }
        let mut f = travar(&self.filas.uart);
        if f.len() < MAXIMO_UART {
            f.push((route.port as u8, byte));
        }
    }
}

impl Filas {
    pub(crate) fn tirar_rmt(&self) -> Vec<(u8, Vec<bool>)> {
        std::mem::take(&mut *travar(&self.rmt))
    }

    pub(crate) fn tirar_uart(&self) -> Vec<(u8, u8)> {
        std::mem::take(&mut *travar(&self.uart))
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
