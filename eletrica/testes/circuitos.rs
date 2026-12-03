//! Circuitos de referência do solver elétrico (D6): contas conferidas à mão.

use eletrica::{
    sensores, Aviso, Circuito, Cor, EstadoTransistor, Id, Limites, ModoPino, Nivel, No, Rebote,
};

fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Fonte de `volts` num nó novo.
fn fonte(c: &mut Circuito, volts: f64) -> No {
    let n = c.no();
    c.fonte(n, volts);
    n
}

#[test]
fn divisor_de_tensao() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    c.resistor(v, meio, 10_000.0);
    c.resistor(meio, No::GND, 10_000.0);
    assert!(c.resolver());
    assert!(perto(c.tensao(meio), 1.65, 1e-6));
    // 20 kΩ -> 3,3 V / 20 kΩ = 165 µA
    assert!(c.avisos().is_empty());
}

#[test]
fn divisor_desigual() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 5.0);
    let meio = c.no();
    let r1 = c.resistor(v, meio, 1_000.0);
    c.resistor(meio, No::GND, 4_000.0);
    c.resolver();
    assert!(perto(c.tensao(meio), 4.0, 1e-6));
    assert!(perto(c.corrente(r1), 1e-3, 1e-9));
}

#[test]
fn led_com_220_ohms_em_3v3_acende_com_5_a_6_ma() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    c.resistor(v, meio, 220.0);
    let led = c.led(meio, No::GND, Cor::Vermelho);
    c.resolver();
    let ma = c.corrente(led) * 1000.0;
    assert!((5.0..=6.0).contains(&ma), "corrente {ma} mA");
    assert!(c.led_aceso(led));
    assert!(c.brilho_led(led) > 0.4);
    assert!(c.avisos().is_empty());
}

#[test]
fn led_pelo_pino_do_microcontrolador() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    let meio = c.no();
    c.resistor(gpio, meio, 220.0);
    let led = c.led(meio, No::GND, Cor::Verde);

    c.definir_modo(pino, ModoPino::Saida(false));
    c.resolver();
    assert!(!c.led_aceso(led));
    assert_eq!(c.brilho_led(led), 0.0);

    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert!(c.led_aceso(led));
    let ma = c.corrente(led) * 1000.0;
    assert!((4.0..=6.0).contains(&ma), "corrente {ma} mA"); // Verde: Vf 2,2 V
    assert!(perto(c.corrente(pino), c.corrente(led), 1e-6));
    assert!(c.avisos().is_empty());
}

#[test]
fn led_ligado_ao_contrario_nao_acende() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    c.resistor(v, meio, 220.0);
    let led = c.led(No::GND, meio, Cor::Vermelho); // catodo para o lado positivo
    c.resolver();
    assert!(!c.led_aceso(led));
    assert!(perto(c.tensao(meio), 3.3, 1e-3));
}

#[test]
fn led_azul_nao_acende_com_pouca_tensao() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 2.5);
    let meio = c.no();
    c.resistor(v, meio, 100.0);
    let led = c.led(meio, No::GND, Cor::Azul); // Vf 3,0 V > 2,5 V
    c.resolver();
    assert!(!c.led_aceso(led));
}

#[test]
fn led_sem_resistor_gera_sobrecorrente() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let led = c.led(v, No::GND, Cor::Vermelho);
    c.resolver();
    assert!(c.corrente(led) > 0.1);
    assert!(c
        .avisos()
        .iter()
        .any(|a| matches!(a, Aviso::SobrecorrenteLed { led: l, .. } if *l == led)));
    assert_eq!(
        c.avisos()
            .iter()
            .find(|a| a.nivel() == "erro")
            .map(Aviso::nivel),
        Some("erro")
    );
}

#[test]
fn led_sem_resistor_direto_no_pino_estoura_o_limite_de_40_ma() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.led(gpio, No::GND, Cor::Vermelho);
    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert!(c.corrente(pino) > 0.040, "{} A", c.corrente(pino));
    assert!(c
        .avisos()
        .iter()
        .any(|a| matches!(a, Aviso::SobrecorrentePino { pino: p, .. } if *p == pino)));
}

#[test]
fn botao_com_pull_up_le_1_solto_e_0_apertado() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.definir_modo(pino, ModoPino::EntradaPullUp);
    let botao = c.botao(gpio, No::GND, Rebote::NENHUM);

    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Alto);
    assert!(perto(c.tensao(gpio), 3.3, 1e-3));

    c.botao_pressionar(botao, 1_000);
    assert!(c.resolver());
    assert_eq!(c.nivel_pino(pino), Nivel::Baixo);
    assert!(c.tensao(gpio) < 0.01);

    c.botao_soltar(botao, 2_000);
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Alto);
}

#[test]
fn botao_com_rebote_oscila_e_assenta() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.definir_modo(pino, ModoPino::EntradaPullUp);
    let botao = c.botao(gpio, No::GND, Rebote::TIPICO);
    c.resolver();

    // Registra cada mudança de nível que o firmware veria.
    let mut mudancas: Vec<(u64, Nivel)> = Vec::new();
    let t_aperto = 10_000;
    c.botao_pressionar(botao, t_aperto);
    c.resolver_com(|_, n| mudancas.push((t_aperto, n)));
    while let Some(t) = c.proximo_evento_us() {
        assert!(c.avancar_ate(t));
        c.resolver_com(|id: Id, n| {
            assert_eq!(id, pino);
            mudancas.push((t, n))
        });
    }
    let niveis: Vec<Nivel> = mudancas.iter().map(|m| m.1).collect();
    // 5 trocas: baixo, alto, baixo, alto, baixo.
    assert_eq!(
        niveis,
        [
            Nivel::Baixo,
            Nivel::Alto,
            Nivel::Baixo,
            Nivel::Alto,
            Nivel::Baixo
        ]
    );
    assert!(mudancas.windows(2).all(|j| j[0].0 <= j[1].0));
    assert!(
        mudancas.last().unwrap().0 <= t_aperto + 2_002,
        "rebote dura ~2 ms"
    );
    assert_eq!(c.nivel_pino(pino), Nivel::Baixo);
    assert!(c.botao_fechado(botao));

    // Sem eventos pendentes, nada para recalcular.
    assert_eq!(c.proximo_evento_us(), None);
    assert!(!c.resolver());
}

#[test]
fn botao_com_pull_down_e_3v3() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.definir_modo(pino, ModoPino::EntradaPullDown);
    let botao = c.botao(v, gpio, Rebote::NENHUM);
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Baixo);
    c.botao_pressionar(botao, 5);
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Alto);
}

#[test]
fn entrada_sem_pull_e_flutuante() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.definir_modo(pino, ModoPino::Entrada);
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Flutuante);
    assert!(c.flutuante(gpio));
    assert!(c
        .avisos()
        .iter()
        .any(|a| matches!(a, Aviso::EntradaFlutuante { .. })));
    // Alta impedância não reclama.
    c.definir_modo(pino, ModoPino::AltaImpedancia);
    c.resolver();
    assert!(c.avisos().is_empty());
}

#[test]
fn transistor_npn_chaveando_led() {
    let mut c = Circuito::novo();
    let v5 = fonte(&mut c, 5.0);
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    let base = c.no();
    c.resistor(gpio, base, 1_000.0);
    let anodo = c.no();
    c.resistor(v5, anodo, 220.0);
    let coletor = c.no();
    let led = c.led(anodo, coletor, Cor::Vermelho);
    let q = c.npn(coletor, base, No::GND);

    c.definir_modo(pino, ModoPino::Saida(false));
    c.resolver();
    assert_eq!(c.estado_transistor(q), EstadoTransistor::Corte);
    assert!(!c.led_aceso(led));

    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert_eq!(c.estado_transistor(q), EstadoTransistor::Saturado);
    assert!(c.led_aceso(led));
    let ma = c.corrente(led) * 1000.0;
    assert!((11.0..=13.5).contains(&ma), "corrente {ma} mA"); // (5-2-0,2)/226 ≈ 12,4 mA
    assert!(c.tensao(coletor) < 0.4, "Vce saturado");
    // O pino só aciona a base (~2,5 mA), bem abaixo do limite.
    assert!(c.corrente(pino) < 0.004);
    assert!(c.avisos().is_empty(), "{:?}", c.avisos());

    c.definir_modo(pino, ModoPino::Saida(false));
    c.resolver();
    assert!(!c.led_aceso(led));
}

#[test]
fn transistor_com_base_fraca_fica_na_regiao_ativa() {
    let mut c = Circuito::novo();
    let v5 = fonte(&mut c, 5.0);
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    let base = c.no();
    c.resistor(gpio, base, 100_000.0); // Ib ≈ 26 µA -> Ic ≈ 2,6 mA
    let coletor = c.no();
    c.resistor(v5, coletor, 220.0);
    let q = c.npn(coletor, base, No::GND);
    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert_eq!(c.estado_transistor(q), EstadoTransistor::Ativo);
    let ic = c.corrente(q) * 1000.0;
    assert!((2.4..=2.8).contains(&ic), "Ic {ic} mA");
    assert!(perto(c.tensao(coletor), 5.0 - 220.0 * c.corrente(q), 0.01));
}

#[test]
fn mosfet_n_chaveando_led() {
    let mut c = Circuito::novo();
    let v5 = fonte(&mut c, 5.0);
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    let anodo = c.no();
    c.resistor(v5, anodo, 220.0);
    let dreno = c.no();
    let led = c.led(anodo, dreno, Cor::Amarelo);
    let q = c.nmos(dreno, gpio, No::GND, 2.0, 0.05);

    c.definir_modo(pino, ModoPino::Saida(false));
    c.resolver();
    assert!(!c.mosfet_ligado(q));
    assert!(!c.led_aceso(led));

    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert!(c.mosfet_ligado(q));
    assert!(c.led_aceso(led));
    // (5 - 2,1) / (220 + 5 + 0,05) ≈ 12,9 mA; a porta não consome corrente.
    assert!(perto(c.corrente(led), 2.9 / 225.05, 1e-4));
    assert!(c.corrente(pino).abs() < 1e-6);

    // Porta solta: desligado.
    c.definir_modo(pino, ModoPino::AltaImpedancia);
    c.resolver();
    assert!(!c.mosfet_ligado(q));
}

#[test]
fn potenciometro_no_adc_e_proporcional() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let cursor = c.no();
    let pot = c.potenciometro(v, cursor, No::GND, 10_000.0, 0.0);
    for (pos, esperado) in [(0.0, 0.0), (0.25, 0.825), (0.5, 1.65), (1.0, 3.3)] {
        c.definir_posicao(pot, pos);
        c.resolver();
        // GND está no terminal "b": pos 0 = cursor em `a` (3,3 V); invertido para a conta.
        assert!(perto(c.tensao(cursor), 3.3 - esperado, 1e-6), "pos {pos}");
    }
    // Ajuste as pontas para que 0 = GND: a em GND, b em 3V3.
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let cursor = c.no();
    let pot = c.potenciometro(No::GND, cursor, v, 10_000.0, 0.0);
    let mut anterior = -1.0;
    for pos in [0.0, 0.1, 0.25, 0.5, 0.75, 1.0] {
        c.definir_posicao(pot, pos);
        c.resolver();
        let t = c.tensao(cursor);
        assert!(perto(t, 3.3 * pos, 1e-6), "pos {pos}: {t}");
        assert!(t > anterior);
        anterior = t;
        // ADC de 12 bits: contagem proporcional (±1 por arredondamento).
        let esperado = pos * 4095.0;
        assert!(
            (f64::from(c.adc(cursor, 12, 3.3)) - esperado).abs() <= 1.0,
            "pos {pos}"
        );
    }
    assert_eq!(c.adc(cursor, 12, 3.3), 4095);
}

#[test]
fn potenciometro_carregado_pelo_adc_de_alta_impedancia_quase_nao_muda() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let cursor = c.no();
    let pino = c.pino(cursor, 3.3);
    c.definir_modo(pino, ModoPino::Entrada);
    c.potenciometro(No::GND, cursor, v, 10_000.0, 0.5);
    c.resolver();
    assert!(perto(c.tensao(cursor), 1.65, 1e-4));
    assert_eq!(c.nivel_pino(pino), Nivel::Indefinido, "no meio da faixa");
}

#[test]
fn ldr_e_ntc_como_resistor_variavel() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    let ldr = c.ldr(v, meio, 10.0); // 10 kΩ
    c.resistor(meio, No::GND, 10_000.0);
    c.resolver();
    assert!(perto(c.tensao(meio), 1.65, 1e-3));
    assert!(c.definir_lux(ldr, 1000.0));
    c.resolver();
    assert!(
        c.tensao(meio) > 2.5,
        "com luz o LDR cai de resistência e o nó sobe"
    );

    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    let ntc = c.ntc(meio, No::GND, 25.0);
    c.resistor(v, meio, 10_000.0);
    c.resolver();
    assert!(perto(c.tensao(meio), 1.65, 1e-2));
    c.definir_temperatura(ntc, 60.0);
    c.resolver();
    assert!(c.tensao(meio) < 0.8, "quente: NTC cai, nó desce");
    assert!(!c.definir_lux(ntc, 5.0), "NTC não aceita lux");
    assert!(perto(sensores::ntc_ohms(25.0), 10_000.0, 1.0));
}

#[test]
fn curto_3v3_gnd_e_detectado() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    c.fio(v, No::GND);
    c.resolver();
    let curto = c.avisos().iter().find_map(|a| match a {
        Aviso::Curto {
            tensao_a, tensao_b, ..
        } => Some((*tensao_a, *tensao_b)),
        _ => None,
    });
    let (a, b) = curto.expect("curto detectado");
    assert!(perto(a.max(b), 3.3, 1e-9) && perto(a.min(b), 0.0, 1e-9));
    assert_eq!(c.avisos()[0].nivel(), "erro");
    assert!(c.avisos()[0].mensagem().contains("Curto"));
}

#[test]
fn curto_3v3_com_5v_e_resistor_minusculo() {
    // Dois trilhos diferentes unidos por fio.
    let mut c = Circuito::novo();
    let a = fonte(&mut c, 3.3);
    let b = fonte(&mut c, 5.0);
    c.fio(a, b);
    c.resolver();
    assert!(c.avisos().iter().any(|x| matches!(x, Aviso::Curto { .. })));

    // Resistor de 10 mΩ entre 3V3 e GND: sem conflito de fontes, mas a fonte estoura.
    let mut c = Circuito::novo();
    let v = c.no();
    let f = c.fonte(v, 3.3);
    c.resistor(v, No::GND, 0.01);
    c.resolver();
    assert!(c.corrente(f) > 300.0);
    assert!(c
        .avisos()
        .iter()
        .any(|x| matches!(x, Aviso::SobrecorrenteFonte { fonte, .. } if *fonte == f)));
}

#[test]
fn saida_em_curto_com_gnd_e_saidas_em_conflito() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.fio(gpio, No::GND);
    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert!(perto(c.corrente(pino), 3.3 / 25.0, 1e-6)); // 132 mA
    assert!(c
        .avisos()
        .iter()
        .any(|a| matches!(a, Aviso::SobrecorrentePino { .. })));

    // Duas saídas opostas no mesmo nó: ~66 mA cada.
    let mut c = Circuito::novo();
    let n = c.no();
    let p1 = c.pino(n, 3.3);
    let p2 = c.pino(n, 3.3);
    c.definir_modo(p1, ModoPino::Saida(true));
    c.definir_modo(p2, ModoPino::Saida(false));
    c.resolver();
    assert!(perto(c.tensao(n), 1.65, 1e-6));
    assert_eq!(c.nivel_pino(p1), Nivel::Indefinido);
    assert_eq!(
        c.avisos()
            .iter()
            .filter(|a| matches!(a, Aviso::SobrecorrentePino { .. }))
            .count(),
        2
    );
}

#[test]
fn cinco_volts_em_pino_de_3v3_avisa() {
    let mut c = Circuito::novo();
    let v5 = fonte(&mut c, 5.0);
    let pino = c.pino(v5, 3.3);
    c.definir_modo(pino, ModoPino::Entrada);
    c.resolver();
    assert!(c
        .avisos()
        .iter()
        .any(|a| matches!(a, Aviso::TensaoExcessiva { tensao, .. } if *tensao > 4.9)));
}

#[test]
fn dreno_aberto_com_pull_up_externo() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let linha = c.no();
    c.resistor(v, linha, 4_700.0);
    let pino = c.pino(linha, 3.3);
    c.definir_modo(pino, ModoPino::SaidaDrenoAberto(true));
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Alto);
    c.definir_modo(pino, ModoPino::SaidaDrenoAberto(false));
    c.resolver();
    assert_eq!(c.nivel_pino(pino), Nivel::Baixo);
    assert!(c.avisos().is_empty());
}

#[test]
fn so_recalcula_quando_algo_muda() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.resistor(gpio, No::GND, 1_000.0);
    assert!(c.sujo());
    assert!(c.resolver());
    assert!(!c.sujo());
    assert!(!c.resolver(), "nada mudou");
    assert!(
        !c.definir_modo(pino, ModoPino::AltaImpedancia),
        "mesmo modo não suja"
    );
    assert!(!c.resolver());
    assert!(c.definir_modo(pino, ModoPino::Saida(true)));
    assert!(c.resolver());
}

#[test]
fn callback_avisa_so_os_pinos_que_mudaram_de_nivel() {
    let mut c = Circuito::novo();
    let n1 = c.no();
    let n2 = c.no();
    let saida = c.pino(n1, 3.3);
    let entrada = c.pino(n2, 3.3);
    c.fio(n1, n2);
    c.definir_modo(entrada, ModoPino::Entrada);
    c.definir_modo(saida, ModoPino::Saida(true));
    let mut eventos = Vec::new();
    c.resolver_com(|id, n| eventos.push((id, n)));
    assert!(eventos.contains(&(entrada, Nivel::Alto)));
    assert!(eventos.contains(&(saida, Nivel::Alto)));
    eventos.clear();
    c.definir_modo(saida, ModoPino::Saida(true));
    c.resolver_com(|id, n| eventos.push((id, n)));
    assert!(eventos.is_empty());
    c.definir_modo(saida, ModoPino::Saida(false));
    c.resolver_com(|id, n| eventos.push((id, n)));
    assert_eq!(eventos.len(), 2);
    assert!(eventos.iter().all(|e| e.1 == Nivel::Baixo));
}

#[test]
fn remover_elemento_refaz_o_circuito() {
    let mut c = Circuito::novo();
    let v = fonte(&mut c, 3.3);
    let meio = c.no();
    c.resistor(v, meio, 1_000.0);
    let r2 = c.resistor(meio, No::GND, 1_000.0);
    c.resolver();
    assert!(perto(c.tensao(meio), 1.65, 1e-6));
    c.remover(r2);
    c.resolver();
    assert!(perto(c.tensao(meio), 3.3, 1e-3)); // sem carga
                                               // Fio removido separa os nós de novo.
    let f = c.fio(meio, No::GND);
    c.resolver();
    assert!(c.tensao(meio).abs() < 1e-6, "fio leva o nó a GND");
    c.remover(f);
    c.resolver();
    assert!(perto(c.tensao(meio), 3.3, 1e-3));
    assert!(c.avisos().is_empty());
}

#[test]
fn limites_sao_configuraveis() {
    let mut c = Circuito::novo();
    let gpio = c.no();
    let pino = c.pino(gpio, 3.3);
    c.resistor(gpio, No::GND, 100.0); // 33 mA
    c.definir_modo(pino, ModoPino::Saida(true));
    c.resolver();
    assert!(c.avisos().is_empty());
    c.definir_limites(Limites {
        pino_a: 0.020,
        ..Limites::default()
    });
    c.resolver();
    assert_eq!(c.avisos().len(), 1);
}
