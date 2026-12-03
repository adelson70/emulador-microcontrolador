//! Canal de rádio: frequência e modulação. Dois rádios só se entendem no mesmo canal.

/// Modulação (e o que mais o receptor precisa casar para entender o quadro).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Modulacao {
    /// LoRa (SX127x): fator de espalhamento, largura de banda e palavra de sincronismo.
    Lora {
        sf: u8,
        largura_hz: u32,
        palavra_sync: u8,
    },
    /// GFSK do nRF24L01+ (Enhanced ShockBurst), na taxa dada.
    Gfsk { taxa_bps: u32 },
    /// BLE 1M (anúncio e varredura).
    Ble1M,
}

/// Canal: frequência central em Hz + modulação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Canal {
    pub frequencia_hz: u64,
    pub modulacao: Modulacao,
}

impl Canal {
    pub fn lora(frequencia_hz: u64, sf: u8, largura_hz: u32, palavra_sync: u8) -> Self {
        Canal {
            frequencia_hz,
            modulacao: Modulacao::Lora {
                sf,
                largura_hz,
                palavra_sync,
            },
        }
    }

    /// Canal `n` do nRF24 (2400 + n MHz) na taxa dada (250 k, 1 M ou 2 Mbps).
    pub fn nrf24(n: u8, taxa_bps: u32) -> Self {
        Canal {
            frequencia_hz: (2400 + n as u64) * 1_000_000,
            modulacao: Modulacao::Gfsk { taxa_bps },
        }
    }

    /// Canal de anúncio BLE (37, 38 ou 39; outro número vira 37).
    pub fn ble_anuncio(n: u8) -> Self {
        let mhz = match n {
            38 => 2426,
            39 => 2480,
            _ => 2402,
        };
        Canal {
            frequencia_hz: mhz * 1_000_000,
            modulacao: Modulacao::Ble1M,
        }
    }

    /// Largura de banda ocupada (Hz), usada no ruído térmico.
    pub fn largura_hz(&self) -> f64 {
        match self.modulacao {
            Modulacao::Lora { largura_hz, .. } => largura_hz as f64,
            Modulacao::Gfsk { taxa_bps } => (taxa_bps as f64).max(250_000.0) * 2.0,
            Modulacao::Ble1M => 2_000_000.0,
        }
    }

    /// Sensibilidade típica do receptor (dBm), dos datasheets.
    ///
    /// - SX1276 a 125 kHz: SF6 −118, SF7 −123, SF8 −126, SF9 −129, SF10 −132, SF11 −134,5,
    ///   SF12 −137 dBm; outras larguras: ±10·log10(BW/125 kHz).
    /// - nRF24L01+: 250 kbps −94, 1 Mbps −85, 2 Mbps −82 dBm.
    /// - BLE 1M: −94 dBm (ESP32: −97; usamos o valor comum).
    pub fn sensibilidade_dbm(&self) -> f64 {
        match self.modulacao {
            Modulacao::Lora { sf, largura_hz, .. } => {
                let base = match sf {
                    ..=6 => -118.0,
                    7 => -123.0,
                    8 => -126.0,
                    9 => -129.0,
                    10 => -132.0,
                    11 => -134.5,
                    _ => -137.0,
                };
                base + 10.0 * (largura_hz.max(1) as f64 / 125_000.0).log10()
            }
            Modulacao::Gfsk { taxa_bps } => match taxa_bps {
                ..=250_000 => -94.0,
                250_001..=1_000_000 => -85.0,
                _ => -82.0,
            },
            Modulacao::Ble1M => -94.0,
        }
    }

    /// Duas transmissões nestes canais se atrapalham? Mesma frequência e mesma família de
    /// modulação; no LoRa, só com o mesmo SF e a mesma largura (SFs diferentes são quase
    /// ortogonais). A palavra de sincronismo e a taxa do GFSK não protegem: atrapalham igual.
    pub fn interfere(&self, outro: &Canal) -> bool {
        if self.frequencia_hz != outro.frequencia_hz {
            return false;
        }
        match (self.modulacao, outro.modulacao) {
            (
                Modulacao::Lora {
                    sf: a,
                    largura_hz: la,
                    ..
                },
                Modulacao::Lora {
                    sf: b,
                    largura_hz: lb,
                    ..
                },
            ) => a == b && la == lb,
            (Modulacao::Gfsk { .. }, Modulacao::Gfsk { .. })
            | (Modulacao::Ble1M, Modulacao::Ble1M)
            | (Modulacao::Gfsk { .. }, Modulacao::Ble1M)
            | (Modulacao::Ble1M, Modulacao::Gfsk { .. }) => true,
            _ => false,
        }
    }
}
