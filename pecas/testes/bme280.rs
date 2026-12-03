//! BME280 por I2C: fórmulas do datasheet, sequência da biblioteca da Adafruit e tempos.

use crate::comum::MestreI2c;
use pecas::bme280::{Calibracao, CALIBRACAO};
use pecas::{criar, Banco, Bme280, Saida, MS};

#[test]
fn formulas_batem_com_o_exemplo_do_datasheet() {
    // BMP280 (mesmas fórmulas): adc_T = 519888 → 25,08 °C, t_fine = 128422;
    // adc_P = 415148 → 100653,27 Pa
    let (t_fine, t) = CALIBRACAO.temperatura(519_888);
    assert_eq!((t_fine, t), (128_422, 2508));
    let p = CALIBRACAO.pressao(415_148, t_fine) as f64 / 256.0;
    assert!((p - 100_653.27).abs() < 0.5, "{p}");
}

#[test]
fn bytes_da_calibracao_ida_e_volta() {
    let (a, e) = CALIBRACAO.bytes();
    let c = Calibracao::de_bytes(&a, &e);
    assert_eq!(c.t, CALIBRACAO.t);
    assert_eq!(c.p, CALIBRACAO.p);
    assert_eq!(c.h, CALIBRACAO.h);
}

fn montar() -> (Banco, MestreI2c, usize, usize) {
    let mut b = Banco::novo();
    let s = b.adicionar_peca(criar("bme280").unwrap());
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    let sdo = b.criar_rede(false);
    b.ligar(scl, s, "SCL");
    b.ligar(sda, s, "SDA");
    b.ligar(sdo, s, "SDO");
    let m = MestreI2c::novo(&mut b, scl, sda);
    (b, m, s, sdo)
}

fn status(b: &mut Banco, m: &MestreI2c) -> u8 {
    m.escrever_e_ler(b, 0x76, &[0xF3], 1)[0]
}

/// Lê os dados e compensa como a biblioteca faz: (°C, hPa, %).
fn ler(b: &mut Banco, m: &MestreI2c) -> (f64, f64, f64) {
    let a: [u8; 26] = m.escrever_e_ler(b, 0x76, &[0x88], 26).try_into().unwrap();
    let e: [u8; 7] = m.escrever_e_ler(b, 0x76, &[0xE1], 7).try_into().unwrap();
    let c = Calibracao::de_bytes(&a, &e);
    let d = m.escrever_e_ler(b, 0x76, &[0xF7], 8);
    let v20 =
        |i: usize| (i64::from(d[i]) << 12) | (i64::from(d[i + 1]) << 4) | i64::from(d[i + 2] >> 4);
    let (adc_p, adc_t) = (v20(0), v20(3));
    let adc_h = (i64::from(d[6]) << 8) | i64::from(d[7]);
    let (t_fine, t) = c.temperatura(adc_t);
    (
        t as f64 / 100.0,
        c.pressao(adc_p, t_fine) as f64 / 256.0 / 100.0,
        c.umidade(adc_h, t_fine) as f64 / 1024.0,
    )
}

#[test]
fn id_reset_e_copia_da_nvm() {
    let (mut b, m, _, _) = montar();
    assert_eq!(m.escrever_e_ler(&mut b, 0x76, &[0xD0], 1), vec![0x60]);
    b.avancar(5 * MS);
    assert!(m.escrever_tudo(&mut b, 0x76, &[0xE0, 0xB6]));
    assert_eq!(status(&mut b, &m) & 1, 1, "im_update logo depois do reset");
    b.avancar(2 * MS);
    assert_eq!(status(&mut b, &m) & 1, 0, "NVM copiada em 2 ms");
}

#[test]
fn modo_forcado_mede_em_8_ms_e_devolve_as_propriedades() {
    let (mut b, m, s, _) = montar();
    b.definir_propriedade(s, "temperatura", 21.37).unwrap();
    b.definir_propriedade(s, "pressao", 935.5).unwrap();
    b.definir_propriedade(s, "umidade", 63.2).unwrap();
    b.avancar(5 * MS);
    // antes de medir: valores de reset (0x80000) não dão a temperatura certa
    assert_ne!(m.escrever_e_ler(&mut b, 0x76, &[0xFA], 1), vec![0x00]);
    // ctrl_hum = x1; ctrl_meas = T x1, P x1, modo forçado (como takeForcedMeasurement)
    assert!(m.escrever_tudo(&mut b, 0x76, &[0xF2, 0x01, 0xF4, 0x25]));
    let t0 = b.agora();
    let medida = b.peca_como::<Bme280>(s).unwrap().tempo_medida();
    assert_eq!(medida, 8 * MS, "1 + 2·1 + (2·1 + 0,5) + (2·1 + 0,5) ms");
    assert_eq!(status(&mut b, &m) & 0x08, 0x08, "medindo");
    b.rodar_ate(t0 + 7 * MS);
    assert_eq!(status(&mut b, &m) & 0x08, 0x08, "ainda medindo em 7 ms");
    b.rodar_ate(t0 + 8 * MS);
    assert_eq!(status(&mut b, &m) & 0x08, 0, "pronto em 8 ms");
    let (t, p, h) = ler(&mut b, &m);
    assert!((t - 21.37).abs() < 0.011, "{t}");
    assert!((p - 935.5).abs() < 0.01, "{p}");
    assert!((h - 63.2).abs() < 0.01, "{h}");
    // voltou a dormir: modo 00
    assert_eq!(m.escrever_e_ler(&mut b, 0x76, &[0xF4], 1)[0] & 3, 0);
}

#[test]
fn faixa_inteira_cabe_nos_adcs() {
    for (t, p, h) in [
        (-40.0, 300.0, 0.0),
        (85.0, 1100.0, 100.0),
        (0.0, 1013.25, 12.5),
    ] {
        let (mut b, m, s, _) = montar();
        b.definir_propriedade(s, "temperatura", t).unwrap();
        b.definir_propriedade(s, "pressao", p).unwrap();
        b.definir_propriedade(s, "umidade", h).unwrap();
        // modo normal com sobreamostragem x16 em tudo
        m.escrever_tudo(&mut b, 0x76, &[0xF2, 0x05, 0xF4, 0xB7]);
        b.avancar(120 * MS);
        let (lt, lp, lh) = ler(&mut b, &m);
        assert!((lt - t).abs() < 0.011, "{lt} vs {t}");
        assert!((lp - p).abs() < 0.01, "{lp} vs {p}");
        assert!((lh - h).abs() < 0.01, "{lh} vs {h}");
    }
}

#[test]
fn sdo_alto_muda_o_endereco_para_0x77() {
    let (mut b, m, s, sdo) = montar();
    b.mcu_dirigir(sdo, Saida::Alto);
    assert_eq!(b.peca_como::<Bme280>(s).unwrap().endereco(), 0x77);
    assert_eq!(m.escrever_e_ler(&mut b, 0x77, &[0xD0], 1), vec![0x60]);
}
