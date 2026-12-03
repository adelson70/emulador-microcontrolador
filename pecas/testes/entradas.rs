//! Toque do ESP32, encoder KY-040 e teclado 4x4.

use pecas::entradas::numero_tecla;
use pecas::{criar, Analogico, Banco, Nivel, Peca, Saida, Teclado, Touch, MS, US};

#[test]
fn touch_cai_ao_tocar_como_o_touchread() {
    let mut t = Touch::novo();
    assert_eq!(t.leitura_esp32(), 75, "solto: 1500 / 20 pF");
    assert_eq!(t.analogico(), Some(Analogico::Picofarads(20.0)));
    t.definir_propriedade(0, "tocado", 1.0, &mut vec![])
        .unwrap();
    assert_eq!(t.leitura_esp32(), 15, "tocado: 1500 / 100 pF");
    // limiar típico do touchAttachInterrupt (40): só dispara com o dedo
    t.definir_propriedade(0, "tocado", 0.2, &mut vec![])
        .unwrap();
    assert!(
        t.leitura_esp32() > 40,
        "dedo longe ainda não passa do limiar"
    );
    t.definir_propriedade(0, "tocado", 0.6, &mut vec![])
        .unwrap();
    assert!(t.leitura_esp32() < 40);
    // valor capacitivo ajustável
    t.definir_propriedade(0, "capacitancia_pf", 50.0, &mut vec![])
        .unwrap();
    t.definir_propriedade(0, "tocado", 0.0, &mut vec![])
        .unwrap();
    assert_eq!(t.leitura_esp32(), 30);
}

fn encoder() -> (Banco, usize, usize, usize, usize) {
    let mut b = Banco::novo();
    let e = b.adicionar_peca(criar("encoder-ky040").unwrap());
    let clk = b.criar_rede(false);
    let dt = b.criar_rede(false);
    let sw = b.criar_rede(true); // INPUT_PULLUP
    b.ligar(clk, e, "CLK");
    b.ligar(dt, e, "DT");
    b.ligar(sw, e, "SW");
    b.avancar(MS);
    (b, e, clk, dt, sw)
}

/// Como os exemplos do Arduino: na descida de CLK, DT != CLK = horário.
fn contar(b: &Banco, clk: usize, dt: usize, desde: u64) -> i32 {
    b.historico(clk)
        .iter()
        .filter(|(t, n)| *t >= desde && *n == Nivel::Baixo)
        .map(|(t, _)| if b.nivel_em(dt, *t).alto() { 1 } else { -1 })
        .sum()
}

#[test]
fn encoder_repousa_em_alto_e_gira_em_quadratura() {
    let (mut b, e, clk, dt, _) = encoder();
    assert_eq!(b.nivel(clk), Nivel::Alto);
    assert_eq!(b.nivel(dt), Nivel::Alto);
    let t0 = b.agora();
    b.definir_propriedade(e, "posicao", 5.0).unwrap();
    b.avancar(20 * MS);
    assert_eq!(contar(&b, clk, dt, t0), 5);
    // um quarto de passo_ms (2 ms) entre CLK↓ e DT↓
    let clk_desce = b.historico(clk).iter().find(|(t, _)| *t >= t0).unwrap().0;
    let dt_desce = b.historico(dt).iter().find(|(t, _)| *t >= t0).unwrap().0;
    assert_eq!(dt_desce - clk_desce, 500 * US);
    let t1 = b.agora();
    b.definir_propriedade(e, "posicao", 2.0).unwrap();
    b.avancar(20 * MS);
    assert_eq!(contar(&b, clk, dt, t1), -3);
    assert_eq!(b.nivel(clk), Nivel::Alto, "termina em repouso");
}

#[test]
fn encoder_botao_puxa_sw_para_baixo() {
    let (mut b, e, _, _, sw) = encoder();
    assert_eq!(b.nivel(sw), Nivel::Alto);
    b.definir_propriedade(e, "pressionado", 1.0).unwrap();
    assert_eq!(b.nivel(sw), Nivel::Baixo);
    b.definir_propriedade(e, "pressionado", 0.0).unwrap();
    assert_eq!(b.nivel(sw), Nivel::Alto);
}

/// Varredura como a biblioteca Keypad: uma coluna em baixo por vez, linhas com pull-up.
fn varrer(b: &mut Banco, linhas: &[usize; 4], colunas: &[usize; 4]) -> Vec<char> {
    const L: [char; 16] = [
        '1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D',
    ];
    let mut achadas = vec![];
    for (c, col) in colunas.iter().enumerate() {
        b.mcu_dirigir(*col, Saida::Baixo);
        b.avancar(10 * US);
        for (l, lin) in linhas.iter().enumerate() {
            if b.nivel(*lin) == Nivel::Baixo {
                achadas.push(L[l * 4 + c]);
            }
        }
        b.mcu_dirigir(*col, Saida::Solto);
        b.avancar(10 * US);
    }
    achadas
}

#[test]
fn teclado_fecha_o_contato_da_linha_com_a_coluna() {
    let mut b = Banco::novo();
    let k = b.adicionar_peca(criar("teclado-4x4").unwrap());
    let linhas = [0; 4].map(|_| b.criar_rede(true));
    let colunas = [0; 4].map(|_| b.criar_rede(false));
    for i in 0..4 {
        b.ligar(linhas[i], k, &format!("R{}", i + 1));
        b.ligar(colunas[i], k, &format!("C{}", i + 1));
    }
    assert!(varrer(&mut b, &linhas, &colunas).is_empty());
    for c in ['5', 'D', '*', '1'] {
        b.definir_propriedade(k, "tecla", f64::from(numero_tecla(c).unwrap()))
            .unwrap();
        assert_eq!(varrer(&mut b, &linhas, &colunas), vec![c]);
        assert_eq!(b.peca_como::<Teclado>(k).unwrap().tecla(), Some(c));
    }
    b.definir_propriedade(k, "tecla", 0.0).unwrap();
    assert!(varrer(&mut b, &linhas, &colunas).is_empty());
}
