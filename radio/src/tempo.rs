//! Tempo no ar de cada tipo de quadro (para saber quando a transmissão termina).

use crate::Ns;

/// Parâmetros de um pacote LoRa (SX127x).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PacoteLora {
    pub sf: u8,
    pub largura_hz: u32,
    /// Taxa de codificação: 1 = 4/5 … 4 = 4/8.
    pub taxa_codigo: u8,
    pub preambulo: u16,
    pub cabecalho_implicito: bool,
    pub crc: bool,
    pub otimizar_taxa_baixa: bool,
    pub tamanho: usize,
}

/// Tempo no ar de um pacote LoRa, pela fórmula do datasheet do SX1276 (seção 4.1.1.7).
pub fn tempo_no_ar_lora(p: &PacoteLora) -> Ns {
    let sf = p.sf.clamp(6, 12) as f64;
    let bw = p.largura_hz.max(1) as f64;
    let t_sim = 2f64.powf(sf) / bw; // segundos
    let t_preambulo = (p.preambulo as f64 + 4.25) * t_sim;
    let de = if p.otimizar_taxa_baixa { 1.0 } else { 0.0 };
    let ih = if p.cabecalho_implicito { 1.0 } else { 0.0 };
    let crc = if p.crc { 1.0 } else { 0.0 };
    let cr = p.taxa_codigo.clamp(1, 4) as f64;
    let num = 8.0 * p.tamanho as f64 - 4.0 * sf + 28.0 + 16.0 * crc - 20.0 * ih;
    let den = 4.0 * (sf - 2.0 * de);
    let simbolos = 8.0 + ((num / den).ceil() * (cr + 4.0)).max(0.0);
    let t = t_preambulo + simbolos * t_sim;
    (t * 1e9).round() as Ns
}

/// Duração de um símbolo LoRa (ns).
pub fn simbolo_lora(sf: u8, largura_hz: u32) -> Ns {
    let t = 2f64.powf(sf.clamp(6, 12) as f64) / largura_hz.max(1) as f64;
    (t * 1e9).round() as Ns
}

/// Tempo no ar de um quadro Enhanced ShockBurst do nRF24L01+:
/// preâmbulo (1 byte; 2 a 2 Mbps) + endereço + controle (9 bits) + carga + CRC.
pub fn tempo_no_ar_nrf24(taxa_bps: u32, largura_endereco: usize, carga: usize, crc: usize) -> Ns {
    let preambulo = if taxa_bps >= 2_000_000 { 16 } else { 8 };
    let bits = preambulo + 8 * largura_endereco + 9 + 8 * carga + 8 * crc;
    (bits as u64 * 1_000_000_000).div_ceil(taxa_bps.max(1) as u64)
}

/// Tempo no ar de um anúncio BLE 1M: preâmbulo 1 + endereço de acesso 4 + cabeçalho 2 +
/// AdvA 6 + dados + CRC 3 bytes, a 1 µs por bit.
pub fn tempo_no_ar_ble(dados: usize) -> Ns {
    let bytes = 1 + 4 + 2 + 6 + dados + 3;
    bytes as u64 * 8 * 1_000
}
