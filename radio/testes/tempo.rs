use radio::tempo::*;

#[test]
fn lora_sf7_bate_com_a_formula_do_datasheet() {
    // SF7, 125 kHz, 4/5, preâmbulo 8, cabeçalho explícito, CRC, 10 bytes:
    // Tsym = 1,024 ms; 12,25 símbolos de preâmbulo + 28 de carga = 41,216 ms.
    let p = PacoteLora {
        sf: 7,
        largura_hz: 125_000,
        taxa_codigo: 1,
        preambulo: 8,
        cabecalho_implicito: false,
        crc: true,
        otimizar_taxa_baixa: false,
        tamanho: 10,
    };
    assert_eq!(tempo_no_ar_lora(&p), 41_216_000);
}

#[test]
fn lora_sf12_com_otimizacao_de_taxa_baixa() {
    // SF12, 125 kHz, LDRO: Tsym = 32,768 ms; 12,25 + 18 símbolos = 991,232 ms.
    let p = PacoteLora {
        sf: 12,
        largura_hz: 125_000,
        taxa_codigo: 1,
        preambulo: 8,
        cabecalho_implicito: false,
        crc: true,
        otimizar_taxa_baixa: true,
        tamanho: 10,
    };
    assert_eq!(tempo_no_ar_lora(&p), 991_232_000);
    assert_eq!(simbolo_lora(12, 125_000), 32_768_000);
}

#[test]
fn nrf24_e_ble() {
    // 1 Mbps, endereço de 5 bytes, 32 bytes, CRC de 2: 8 + 40 + 9 + 256 + 16 = 329 bits.
    assert_eq!(tempo_no_ar_nrf24(1_000_000, 5, 32, 2), 329_000);
    // 2 Mbps: preâmbulo de 2 bytes; 337 bits a 0,5 µs.
    assert_eq!(tempo_no_ar_nrf24(2_000_000, 5, 32, 2), 168_500);
    // ACK vazio a 1 Mbps: 8 + 40 + 9 + 16 = 73 µs.
    assert_eq!(tempo_no_ar_nrf24(1_000_000, 5, 0, 2), 73_000);
    // anúncio BLE com 31 bytes de dados: 47 bytes a 1 µs/bit.
    assert_eq!(tempo_no_ar_ble(31), 376_000);
}
