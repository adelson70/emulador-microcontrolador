use pecas::{criar, Banco, Saida, Servo, MS, US};

fn pulso(b: &mut Banco, rede: usize, largura_us: u64) {
    b.mcu_dirigir(rede, Saida::Alto);
    b.avancar(largura_us * US);
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(20 * MS - largura_us * US); // período de 20 ms
}

fn montar() -> (Banco, usize, usize) {
    let mut b = Banco::novo();
    let s = b.adicionar_peca(criar("servo").unwrap());
    let r = b.criar_rede(false);
    b.ligar(r, s, "PWM");
    (b, s, r)
}

fn angulo(b: &Banco, s: usize) -> f64 {
    b.peca_como::<Servo>(s).unwrap().angulo()
}

#[test]
fn um_e_meio_ms_e_noventa_graus() {
    let (mut b, s, r) = montar();
    pulso(&mut b, r, 1500);
    assert!((angulo(&b, s) - 90.0).abs() < 0.01);
}

#[test]
fn extremos_do_datasheet() {
    let (mut b, s, r) = montar();
    pulso(&mut b, r, 1000);
    assert!(angulo(&b, s).abs() < 0.01);
    pulso(&mut b, r, 2000);
    assert!((angulo(&b, s) - 180.0).abs() < 0.01);
    pulso(&mut b, r, 1250);
    assert!((angulo(&b, s) - 45.0).abs() < 0.01);
}

#[test]
fn varios_pulsos_seguem_o_ultimo_e_estado_visual_acompanha() {
    let (mut b, s, r) = montar();
    for us in [1000, 1200, 1800] {
        for _ in 0..3 {
            pulso(&mut b, r, us);
        }
    }
    assert!((angulo(&b, s) - 144.0).abs() < 0.01);
    assert_eq!(
        b.peca(s).estado_visual(),
        pecas::EstadoVisual::Angulo(angulo(&b, s))
    );
}

#[test]
fn pulso_absurdo_e_ignorado_e_extremos_sao_limitados() {
    let (mut b, s, r) = montar();
    pulso(&mut b, r, 1500);
    pulso(&mut b, r, 100); // curto demais
    assert!((angulo(&b, s) - 90.0).abs() < 0.01);
    pulso(&mut b, r, 2500); // longo mas válido: limita em 180°
    assert_eq!(angulo(&b, s), 180.0);
}

#[test]
fn faixa_da_biblioteca_servo_do_arduino() {
    let (mut b, s, r) = montar();
    b.definir_propriedade(s, "min_us", 544.0).unwrap();
    b.definir_propriedade(s, "max_us", 2400.0).unwrap();
    pulso(&mut b, r, 1472); // Servo.write(90) = 544 + 90 * (2400-544)/180
    assert!((angulo(&b, s) - 90.0).abs() < 0.1);
}
