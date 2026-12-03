use pecas::{criar, Banco, Buzzer, EstadoVisual, Saida, MS, US};

fn tom(b: &mut Banco, rede: usize, hz: f64, ciclos: u32) {
    let periodo_us = (1e6 / hz).round() as u64;
    for _ in 0..ciclos {
        b.mcu_dirigir(rede, Saida::Alto);
        b.avancar(periodo_us / 2 * US);
        b.mcu_dirigir(rede, Saida::Baixo);
        b.avancar((periodo_us - periodo_us / 2) * US);
    }
}

fn montar(ativo: bool) -> (Banco, usize, usize) {
    let mut b = Banco::novo();
    let z = b.adicionar_peca(criar("buzzer").unwrap());
    let r = b.criar_rede(false);
    b.ligar(r, z, "+");
    if ativo {
        b.definir_propriedade(z, "ativo", 1.0).unwrap();
    }
    (b, z, r)
}

fn freq(b: &Banco, z: usize) -> f64 {
    b.peca_como::<Buzzer>(z).unwrap().frequencia()
}

#[test]
fn passivo_mede_a_frequencia_do_tone() {
    for hz in [262.0, 440.0, 1000.0, 4000.0] {
        let (mut b, z, r) = montar(false);
        tom(&mut b, r, hz, 20);
        assert!(
            (freq(&b, z) - hz).abs() < hz * 0.01,
            "{hz} Hz → {}",
            freq(&b, z)
        );
        assert_eq!(
            b.peca(z).estado_visual(),
            EstadoVisual::Frequencia(freq(&b, z))
        );
    }
}

#[test]
fn passivo_fica_mudo_quando_o_pwm_para() {
    let (mut b, z, r) = montar(false);
    tom(&mut b, r, 440.0, 10);
    assert!(freq(&b, z) > 400.0);
    b.avancar(100 * MS);
    assert_eq!(freq(&b, z), 0.0);
    // volta a tocar e muda de nota
    tom(&mut b, r, 880.0, 10);
    assert!((freq(&b, z) - 880.0).abs() < 10.0);
}

#[test]
fn ativo_apita_enquanto_o_pino_esta_alto() {
    let (mut b, z, r) = montar(true);
    assert_eq!(freq(&b, z), 0.0);
    b.mcu_dirigir(r, Saida::Alto);
    assert_eq!(freq(&b, z), 2300.0);
    b.definir_propriedade(z, "frequencia_ativo", 3000.0)
        .unwrap();
    assert_eq!(freq(&b, z), 3000.0);
    b.mcu_dirigir(r, Saida::Baixo);
    assert_eq!(freq(&b, z), 0.0);
}
