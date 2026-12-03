use crate::comum::esperar_nivel;
use pecas::{criar, Banco, Nivel, Saida, MS, US};

fn montar(distancia: f64) -> (Banco, usize, usize, usize) {
    let mut b = Banco::novo();
    let s = b.adicionar_peca(criar("hc-sr04").unwrap());
    let trig = b.criar_rede(false);
    let echo = b.criar_rede(false);
    b.ligar(trig, s, "TRIG");
    b.ligar(echo, s, "ECHO");
    b.definir_propriedade(s, "distancia_cm", distancia).unwrap();
    (b, s, trig, echo)
}

/// `pulseIn(ECHO, HIGH)` depois de um TRIG de 10 µs; devolve a largura em µs.
fn medir(b: &mut Banco, trig: usize, echo: usize) -> Option<f64> {
    b.mcu_dirigir(trig, Saida::Baixo);
    b.avancar(2 * US);
    b.mcu_dirigir(trig, Saida::Alto);
    b.avancar(10 * US);
    b.mcu_dirigir(trig, Saida::Baixo);
    let t0 = b.agora();
    b.avancar(60 * MS);
    let subida = esperar_nivel(b, echo, t0, Nivel::Alto, 1000)?;
    let descida = esperar_nivel(b, echo, subida, Nivel::Baixo, 50_000)?;
    Some((descida - subida) as f64 / US as f64)
}

#[test]
fn eco_proporcional_a_distancia() {
    for cm in [10.0, 100.0, 250.0] {
        let (mut b, _, trig, echo) = montar(cm);
        let us = medir(&mut b, trig, echo).expect("sem eco");
        let lido = us / 58.0; // fórmula do datasheet
        assert!(
            (lido - cm).abs() < cm * 0.01 + 0.2,
            "{cm} cm → {us} µs → {lido} cm"
        );
    }
}

#[test]
fn eco_comeca_depois_da_rajada_de_ultrassom() {
    let (mut b, _, trig, echo) = montar(30.0);
    b.mcu_dirigir(trig, Saida::Alto);
    b.avancar(10 * US);
    b.mcu_dirigir(trig, Saida::Baixo);
    let t0 = b.agora();
    b.avancar(20 * MS);
    let subida = esperar_nivel(&b, echo, t0 + US, Nivel::Alto, 2000).unwrap();
    assert!(
        (subida - t0) / US >= 150,
        "eco cedo demais: {} µs",
        (subida - t0) / US
    );
}

#[test]
fn trigger_curto_e_ignorado() {
    let (mut b, _, trig, echo) = montar(50.0);
    b.mcu_dirigir(trig, Saida::Alto);
    b.avancar(4 * US);
    b.mcu_dirigir(trig, Saida::Baixo);
    b.avancar(50 * MS);
    assert_eq!(b.historico(echo).len(), 1, "não deveria haver eco");
}

#[test]
fn sem_obstaculo_o_eco_dura_38_ms() {
    let (mut b, _, trig, echo) = montar(500.0);
    let us = medir(&mut b, trig, echo).unwrap();
    assert!((37_900.0..=38_100.0).contains(&us), "{us} µs");
}

#[test]
fn muito_perto_vale_2_cm() {
    let (mut b, _, trig, echo) = montar(0.0);
    let us = medir(&mut b, trig, echo).unwrap();
    assert!((us / 58.0 - 2.0).abs() < 0.1);
}
