use pecas::{criar, Analogico, Ldr, Ntc, Peca, Potenciometro};

fn ohms(p: &dyn Peca) -> f64 {
    match p.analogico() {
        Some(Analogico::Ohms(r)) => r,
        outro => panic!("esperava ohms, veio {outro:?}"),
    }
}

fn definir(p: &mut dyn Peca, nome: &str, v: f64) {
    p.definir_propriedade(0, nome, v, &mut vec![]).unwrap();
}

#[test]
fn ldr_vale_rl10_a_10_lux_e_cai_com_a_luz() {
    let mut p = criar("ldr").unwrap();
    definir(p.as_mut(), "lux", 10.0);
    assert!((ohms(p.as_ref()) - 50_000.0).abs() < 1.0);
    let mut anterior = f64::MAX;
    for lux in [1.0, 10.0, 100.0, 1000.0, 10_000.0] {
        definir(p.as_mut(), "lux", lux);
        let r = ohms(p.as_ref());
        assert!(r < anterior, "{lux} lux: {r} Ω não é menor que {anterior}");
        anterior = r;
    }
    // 100 lux com gama 0,7: 50 kΩ · (10/100)^0,7 ≈ 9,98 kΩ
    definir(p.as_mut(), "lux", 100.0);
    assert!((ohms(p.as_ref()) - 9_976.0).abs() < 50.0);
}

#[test]
fn ldr_padrao_de_300_lux_e_estado_acessivel_pelo_tipo() {
    let p = Ldr::novo();
    assert_eq!(p.propriedade("lux"), Some(300.0));
    // 50 kΩ · (10/300)^0,7 ≈ 4,6 kΩ
    assert!((p.ohms() - 4_620.0).abs() < 50.0, "{}", p.ohms());
}

#[test]
fn ntc_vale_r25_a_25_graus_e_segue_o_modelo_beta() {
    let mut p = criar("ntc").unwrap();
    assert!((ohms(p.as_ref()) - 10_000.0).abs() < 0.01);
    definir(p.as_mut(), "temperatura", 0.0);
    // 10 kΩ · exp(3950 · (1/273,15 − 1/298,15)) ≈ 33,6 kΩ; a 100 °C ≈ 0,70 kΩ
    assert!(
        (ohms(p.as_ref()) - 33_620.0).abs() < 100.0,
        "{}",
        ohms(p.as_ref())
    );
    definir(p.as_mut(), "temperatura", 100.0);
    assert!(
        (ohms(p.as_ref()) - 697.5).abs() < 5.0,
        "{}",
        ohms(p.as_ref())
    );
}

#[test]
fn ntc_em_divisor_com_10k_da_a_temperatura_de_volta() {
    // o firmware lê o ADC e inverte a equação beta: tem que achar de novo a temperatura
    let mut p = Ntc::novo();
    for graus in [-10.0, 5.0, 25.0, 60.0, 90.0] {
        p.definir_propriedade(0, "temperatura", graus, &mut vec![])
            .unwrap();
        let r = p.ohms();
        let razao = 10_000.0 / (10_000.0 + r); // tensão no resistor de 10 kΩ ÷ VCC
        let r_lido = 10_000.0 * (1.0 - razao) / razao;
        let t = 1.0 / (1.0 / 298.15 + (r_lido / 10_000.0).ln() / 3950.0) - 273.15;
        assert!((t - graus).abs() < 0.01, "{graus} → {t}");
    }
}

#[test]
fn potenciometro_da_razao_e_trechos() {
    let mut p = Potenciometro::novo();
    assert_eq!(p.analogico(), Some(Analogico::Razao(0.5)));
    p.definir_propriedade(0, "posicao", 0.25, &mut vec![])
        .unwrap();
    p.definir_propriedade(0, "ohms", 20_000.0, &mut vec![])
        .unwrap();
    assert_eq!(p.analogico(), Some(Analogico::Razao(0.25)));
    let (a, b) = p.trechos();
    assert!((a - 5_000.0).abs() < 1e-9 && (b - 15_000.0).abs() < 1e-9);
}

#[test]
fn valores_fora_da_faixa_sao_recusados() {
    let mut ldr = criar("ldr").unwrap();
    assert!(ldr.definir_propriedade(0, "lux", 0.0, &mut vec![]).is_err());
    assert!(ldr
        .definir_propriedade(0, "lux", f64::INFINITY, &mut vec![])
        .is_err());
    let mut pot = criar("potenciometro").unwrap();
    assert!(pot
        .definir_propriedade(0, "posicao", 1.5, &mut vec![])
        .is_err());
    let mut ntc = criar("ntc").unwrap();
    assert!(ntc
        .definir_propriedade(0, "temperatura", 200.0, &mut vec![])
        .is_err());
    assert!(ntc.definir_propriedade(0, "cor", 1.0, &mut vec![]).is_err());
}
