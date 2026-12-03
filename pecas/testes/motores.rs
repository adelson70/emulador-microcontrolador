//! L298N e motor DC: tabela do datasheet, atraso de 2 µs, PWM → rotação média.

use pecas::motores::ATRASO_L298N;
use pecas::{criar, Banco, L298n, MotorDc, Nivel, Saida, MS, US};

struct Ponte {
    b: Banco,
    l: usize,
    m: usize,
    ena: usize,
    in1: usize,
    in2: usize,
    out1: usize,
}

fn montar(com_jumper: bool) -> Ponte {
    let mut b = Banco::novo();
    let l = b.adicionar_peca(criar("l298n").unwrap());
    let m = b.adicionar_peca(criar("motor-dc").unwrap());
    let [ena, in1, in2, out1, out2] = [0; 5].map(|_| b.criar_rede(false));
    b.ligar(ena, l, "ENA");
    b.ligar(in1, l, "IN1");
    b.ligar(in2, l, "IN2");
    b.ligar(out1, l, "OUT1");
    b.ligar(out2, l, "OUT2");
    b.ligar(out1, m, "M1");
    b.ligar(out2, m, "M2");
    b.definir_propriedade(l, "jumper_ena", f64::from(u8::from(com_jumper)))
        .unwrap();
    b.mcu_dirigir(in1, Saida::Baixo);
    b.mcu_dirigir(in2, Saida::Baixo);
    b.mcu_dirigir(ena, Saida::Baixo);
    b.avancar(MS);
    Ponte {
        b,
        l,
        m,
        ena,
        in1,
        in2,
        out1,
    }
}

#[test]
fn saida_segue_a_entrada_2_us_depois() {
    let mut p = montar(true);
    let t0 = p.b.agora();
    p.b.mcu_dirigir(p.in1, Saida::Alto);
    p.b.avancar(US);
    assert_eq!(p.b.nivel(p.out1), Nivel::Baixo, "ainda no atraso");
    p.b.avancar(2 * US);
    assert_eq!(p.b.nivel(p.out1), Nivel::Alto);
    let (t, _) = *p.b.historico(p.out1).last().unwrap();
    assert_eq!(t - t0, ATRASO_L298N);
}

#[test]
fn tabela_do_datasheet_frente_re_freio_e_livre() {
    let mut p = montar(false);
    let s = |p: &Ponte| p.b.peca_como::<L298n>(p.l).unwrap().saidas();
    // EN baixo: saídas soltas (motor livre)
    p.b.mcu_dirigir(p.in1, Saida::Alto);
    p.b.avancar(10 * US);
    assert_eq!(s(&p)[..2], [Saida::Solto, Saida::Solto]);
    // EN alto, IN1 ≠ IN2: gira
    p.b.mcu_dirigir(p.ena, Saida::Alto);
    p.b.avancar(10 * US);
    assert_eq!(s(&p)[..2], [Saida::Alto, Saida::Baixo]);
    p.b.mcu_dirigir(p.in1, Saida::Baixo);
    p.b.mcu_dirigir(p.in2, Saida::Alto);
    p.b.avancar(10 * US);
    assert_eq!(s(&p)[..2], [Saida::Baixo, Saida::Alto]);
    // IN1 = IN2: freio rápido
    p.b.mcu_dirigir(p.in1, Saida::Alto);
    p.b.avancar(10 * US);
    assert_eq!(s(&p)[..2], [Saida::Alto, Saida::Alto]);
    // ponte B não foi tocada: jumper ligado e entradas em baixo = freio em baixo
    assert_eq!(s(&p)[2..], [Saida::Baixo, Saida::Baixo]);
}

/// Rotação agora (o motor só refaz a conta nos eventos e nos tiques de 20 ms).
fn rpm(p: &Ponte) -> f64 {
    p.b.peca_como::<MotorDc>(p.m)
        .unwrap()
        .estado_em(p.b.agora())
        .0
}

#[test]
fn motor_responde_com_a_constante_de_tempo() {
    let mut p = montar(true);
    p.b.mcu_dirigir(p.in1, Saida::Alto);
    let t0 = p.b.agora() + ATRASO_L298N;
    // depois de τ = 50 ms: 1 − e⁻¹ = 63,2 % de 200 rpm
    p.b.rodar_ate(t0 + 50 * MS);
    let r = rpm(&p);
    assert!((r - 200.0 * (1.0 - (-1.0f64).exp())).abs() < 0.5, "{r}");
    // 10 τ: na rotação final
    p.b.rodar_ate(t0 + 500 * MS);
    assert!((rpm(&p) - 200.0).abs() < 0.1);
    // ângulo = ∫ rpm: 360 · (200/60) · (t − τ(1 − e^(−t/τ)))
    let m = p.b.peca_como::<MotorDc>(p.m).unwrap();
    let (_, ang) = m.estado_em(t0 + 500 * MS);
    let esperado = 360.0 * 200.0 / 60.0 * (0.5 - 0.05 * (1.0 - (-10.0f64).exp()));
    assert!((ang - esperado).abs() < 0.5, "{ang} vs {esperado}");
}

#[test]
fn sentido_inverte_com_in2() {
    let mut p = montar(true);
    p.b.mcu_dirigir(p.in2, Saida::Alto);
    p.b.avancar(500 * MS);
    assert!((rpm(&p) + 200.0).abs() < 0.1, "{}", rpm(&p));
    // freio: volta a zero
    p.b.mcu_dirigir(p.in1, Saida::Alto);
    p.b.avancar(500 * MS);
    assert!(rpm(&p).abs() < 0.1);
}

#[test]
fn pwm_no_ena_controla_a_velocidade() {
    for ciclo in [0.25, 0.5, 0.75] {
        let mut p = montar(false);
        p.b.mcu_dirigir(p.in1, Saida::Alto);
        // analogWrite: 1 kHz por 1 s (20 τ)
        let alto = (1000.0 * ciclo) as u64 * US;
        for _ in 0..1000 {
            p.b.mcu_dirigir(p.ena, Saida::Alto);
            p.b.avancar(alto);
            p.b.mcu_dirigir(p.ena, Saida::Baixo);
            p.b.avancar(MS - alto);
        }
        let r = rpm(&p);
        assert!((r - 200.0 * ciclo).abs() < 2.0, "ciclo {ciclo}: {r} rpm");
    }
}
