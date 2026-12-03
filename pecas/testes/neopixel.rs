use pecas::{criar, Banco, EstadoVisual, NeoPixel, Saida, US};

fn montar(pixels: usize) -> (Banco, usize, usize) {
    let mut b = Banco::novo();
    let n = b.adicionar_peca(criar("neopixel").unwrap());
    b.definir_propriedade(n, "pixels", pixels as f64).unwrap();
    let din = b.criar_rede(false);
    b.ligar(din, n, "DIN");
    b.mcu_dirigir(din, Saida::Baixo);
    (b, n, din)
}

/// Um bit com os tempos do datasheet do WS2812B: 0 = 0,4 µs alto + 0,85 µs baixo;
/// 1 = 0,8 µs alto + 0,45 µs baixo.
fn bit(b: &mut Banco, din: usize, valor: bool) {
    b.mcu_dirigir(din, Saida::Alto);
    b.avancar(if valor { 800 } else { 400 });
    b.mcu_dirigir(din, Saida::Baixo);
    b.avancar(if valor { 450 } else { 850 });
}

fn pixel(b: &mut Banco, din: usize, [r, g, bl]: [u8; 3]) {
    for byte in [g, r, bl] {
        for i in (0..8).rev() {
            bit(b, din, byte >> i & 1 != 0);
        }
    }
}

fn reset(b: &mut Banco) {
    b.avancar(60 * US);
}

fn cores(b: &Banco, n: usize) -> Vec<[u8; 3]> {
    b.peca_como::<NeoPixel>(n).unwrap().cores().to_vec()
}

#[test]
fn um_pixel_recebe_a_cor_so_depois_do_reset() {
    let (mut b, n, din) = montar(1);
    pixel(&mut b, din, [255, 128, 7]);
    assert_eq!(cores(&b, n), vec![[0, 0, 0]], "sem reset ainda não vale");
    reset(&mut b);
    assert_eq!(cores(&b, n), vec![[255, 128, 7]]);
    assert_eq!(b.peca_como::<NeoPixel>(n).unwrap().latches(), 1);
    assert_eq!(
        b.peca(n).estado_visual(),
        EstadoVisual::Cores(vec![[255, 128, 7]])
    );
}

#[test]
fn tira_de_tres_pixels_e_atualizacao_seguinte() {
    let (mut b, n, din) = montar(3);
    for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        pixel(&mut b, din, c);
    }
    reset(&mut b);
    assert_eq!(cores(&b, n), vec![[255, 0, 0], [0, 255, 0], [0, 0, 255]]);
    for c in [[1, 2, 3], [4, 5, 6], [7, 8, 9]] {
        pixel(&mut b, din, c);
    }
    reset(&mut b);
    assert_eq!(cores(&b, n), vec![[1, 2, 3], [4, 5, 6], [7, 8, 9]]);
    assert_eq!(b.peca_como::<NeoPixel>(n).unwrap().latches(), 2);
}

#[test]
fn pausa_curta_entre_pixels_nao_faz_reset() {
    let (mut b, n, din) = montar(2);
    pixel(&mut b, din, [10, 20, 30]);
    b.avancar(30 * US); // menos de 50 µs: ainda é a mesma remessa
    pixel(&mut b, din, [40, 50, 60]);
    reset(&mut b);
    assert_eq!(cores(&b, n), vec![[10, 20, 30], [40, 50, 60]]);
}

#[test]
fn tolera_variacao_de_tempo_dentro_da_folga_do_datasheet() {
    // 0: 220–380 ns; 1: 580–1000 ns (WS2812B); o limite de decisão é 600 ns
    let (mut b, n, din) = montar(1);
    for alto in [300u64, 350, 650, 900] {
        b.mcu_dirigir(din, Saida::Alto);
        b.avancar(alto);
        b.mcu_dirigir(din, Saida::Baixo);
        b.avancar(700);
    }
    for _ in 0..20 {
        bit(&mut b, din, false);
    }
    reset(&mut b);
    // 0,0,1,1 seguidos de 20 zeros: G = 0b0011_0000 = 0x30
    assert_eq!(cores(&b, n), vec![[0, 0x30, 0]]);
}

#[test]
fn bits_alem_dos_pixels_sao_ignorados() {
    let (mut b, n, din) = montar(1);
    pixel(&mut b, din, [1, 2, 3]);
    pixel(&mut b, din, [9, 9, 9]); // iria para o DOUT da tira
    reset(&mut b);
    assert_eq!(cores(&b, n), vec![[1, 2, 3]]);
}
