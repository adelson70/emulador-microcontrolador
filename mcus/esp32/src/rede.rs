//! Gancho de rede do ESP32: tira os quadros Ethernet do Wi-Fi emulado e devolve os da rede virtual.
//!
//! O esp32sim emula o rádio 802.11 do chip e traz um AP virtual dentro da máquina (associação,
//! WPA2, conversão 802.11 <-> Ethernet). No modo "relé" (`set_ethernet_relay`) ele deixa de usar a
//! rede interna dele (10.0.2.0/24 fixa) e entrega os quadros Ethernet ao hospedeiro: aqui, ao
//! crate `rede` (switch, DHCP, NAT, ESP-NOW...). Este módulo é só a ponte entre os dois.
//!
//! ```ignore
//! let mut esp = Esp32::novo(Chip::Esp32);
//! esp.rede_ligar("laboratorio")?;                  // AP virtual no chip, em modo relé
//! // a cada fatia de simulação:
//! for q in esp.rede_quadros_enviados() { rede.enviar(porta, &q, agora_us); }
//! while let Some(q) = rede.receber(porta) { let _ = esp.rede_receber_quadro(&q); }
//! ```
//!
//! Não coberto aqui (ver `docs/progresso/f3-rede.md`): o ESP-NOW do firmware real (o esp32sim
//! ainda não emite os quadros de ação) e a troca de BSSID/SSID depois de ligado.

use crate::{Esp32, Maquina};
use esp_soc::wifi::ApConfig;
use esp_soc::SocBus;

impl Esp32 {
    /// Liga o AP virtual do esp32sim com o `ssid` (rede aberta) e põe o chip em modo relé: os
    /// quadros Ethernet saem por `rede_quadros_enviados` e entram por `rede_receber_quadro`.
    pub fn rede_ligar(&mut self, ssid: &str) -> Result<(), String> {
        self.rede_ligar_com(&format!("ssid={ssid}"))
    }

    /// Como `rede_ligar`, com a configuração completa do esp32sim (`ssid=..,psk=..,chan=..`).
    pub fn rede_ligar_com(&mut self, config: &str) -> Result<(), String> {
        let cfg = ApConfig::parse(config)?;
        match &mut self.maquina {
            Maquina::Classico(m) => {
                m.bus.attach_wifi(cfg, None)?;
                m.bus.set_ethernet_relay(true)
            }
            Maquina::S3(m) => {
                m.bus.attach_wifi(cfg, None)?;
                m.bus.set_ethernet_relay(true)
            }
        }
    }

    /// Quadros Ethernet (sem FCS) que o firmware enviou desde a última chamada.
    pub fn rede_quadros_enviados(&mut self) -> Vec<Vec<u8>> {
        match &mut self.maquina {
            Maquina::Classico(m) => m.bus.take_ethernet_frames(),
            Maquina::S3(m) => m.bus.take_ethernet_frames(),
        }
    }

    /// Entrega um quadro Ethernet da rede ao firmware (fila de até 64 quadros, 14 a 1518 bytes).
    /// A entrega ao firmware segue o ritmo do rádio emulado (não verificado com firmware real).
    pub fn rede_receber_quadro(&mut self, quadro: &[u8]) -> Result<(), String> {
        match &mut self.maquina {
            Maquina::Classico(m) => m.bus.receive_ethernet_frame(quadro),
            Maquina::S3(m) => m.bus.receive_ethernet_frame(quadro),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Chip;

    #[test]
    fn liga_o_rele_nos_dois_chips_e_recusa_config_torta() {
        for chip in [Chip::Esp32, Chip::Esp32S3] {
            let mut esp = Esp32::novo(chip);
            esp.rede_ligar("lab").unwrap();
            assert!(esp.rede_quadros_enviados().is_empty());
            // Quadro curto demais é recusado; um normal entra na fila do chip.
            assert!(esp.rede_receber_quadro(&[0u8; 10]).is_err());
            assert!(esp.rede_receber_quadro(&[0u8; 60]).is_ok());
            assert!(esp.rede_ligar_com("nada=1").is_err());
        }
    }
}
