//! Motores de passo: 28BYJ-48 (ULN2003) e A4988, com os tempos do datasheet.

use pecas::{criar, Banco, Motor28byj48, Saida, A4988, MS, US};

// ------------------------------------------------------------------- 28BYJ-48 + ULN2003

fn byj() -> (Banco, usize, [usize; 4]) {
    let mut b = Banco::novo();
    let m = b.adicionar_peca(criar("motor-passo-28byj48").unwrap());
    let redes = [0; 4].map(|_| b.criar_rede(false));
    for (i, r) in redes.iter().enumerate() {
        b.ligar(*r, m, &format!("IN{}", i + 1));
    }
    (b, m, redes)
}

/// Escreve um padrão (bit 0 = IN1) pino a pino, 1 µs entre eles (como digitalWrite).
fn padrao(b: &mut Banco, redes: &[usize; 4], ordem: [usize; 4], bits: u8) {
    for i in ordem {
        b.mcu_dirigir(redes[i], Saida::de_bit(bits & (1 << i) != 0));
        b.avancar(US);
    }
}

fn graus(b: &Banco, m: usize) -> f64 {
    b.peca_como::<Motor28byj48>(m).unwrap().angulo()
}

#[test]
fn passo_completo_da_biblioteca_stepper_da_uma_volta_em_2048_passos() {
    let (mut b, m, redes) = byj();
    // Stepper(2048, IN1, IN3, IN2, IN4): sequência 1010, 0110, 0101, 1001 nos pinos
    // (IN1, IN3, IN2, IN4) = bobinas AB, BC, CD, DA
    let seq = [0b0011u8, 0b0110, 0b1100, 0b1001];
    let ordem = [0, 2, 1, 3];
    for k in 0..=2048 {
        padrao(&mut b, &redes, ordem, seq[k % 4]);
        b.avancar(2 * MS); // 500 passos/s ≈ 14,6 rpm
    }
    let m_ = b.peca_como::<Motor28byj48>(m).unwrap();
    assert_eq!(m_.perdidos(), 0);
    assert_eq!(m_.meios_passos(), 4096, "o primeiro padrão só posiciona");
    assert!((graus(&b, m) - 360.0).abs() < 1e-9);
}

#[test]
fn meio_passo_ao_contrario_da_uma_volta_em_4096() {
    let (mut b, m, redes) = byj();
    let seq = [
        0b0001u8, 0b0011, 0b0010, 0b0110, 0b0100, 0b1100, 0b1000, 0b1001,
    ];
    for k in 0..=4096usize {
        padrao(&mut b, &redes, [0, 1, 2, 3], seq[(8 - k % 8) % 8]);
        b.avancar(2 * MS);
    }
    assert!((graus(&b, m) + 360.0).abs() < 1e-9, "{}", graus(&b, m));
}

#[test]
fn passo_rapido_demais_e_perdido() {
    let (mut b, m, redes) = byj();
    let seq = [0b0011u8, 0b0110, 0b1100, 0b1001];
    for k in 0..100 {
        padrao(&mut b, &redes, [0, 1, 2, 3], seq[k % 4]);
        b.avancar(MS); // 1000 passos/s > 900 Hz do datasheet
    }
    let m_ = b.peca_como::<Motor28byj48>(m).unwrap();
    // o rotor fica parado: 3 de cada 4 padrões são passos perdidos (no 4º ele já está lá)
    assert!(m_.perdidos() >= 70, "{}", m_.perdidos());
    assert!(m_.meios_passos() <= 2, "só o primeiro passo anda");
}

// -------------------------------------------------------------------------------- A4988

struct Driver {
    b: Banco,
    d: usize,
    step: usize,
    dir: usize,
    ms: [usize; 3],
    slp: usize,
    en: usize,
}

fn a4988() -> Driver {
    let mut b = Banco::novo();
    let d = b.adicionar_peca(criar("a4988").unwrap());
    let r = |b: &mut Banco, p: &str| {
        let n = b.criar_rede(false);
        b.ligar(n, d, p);
        n
    };
    let step = r(&mut b, "STEP");
    let dir = r(&mut b, "DIR");
    let ms = [r(&mut b, "MS1"), r(&mut b, "MS2"), r(&mut b, "MS3")];
    let slp = r(&mut b, "SLP");
    let en = r(&mut b, "EN");
    b.mcu_dirigir(slp, Saida::Alto);
    b.avancar(2 * MS);
    Driver {
        b,
        d,
        step,
        dir,
        ms,
        slp,
        en,
    }
}

impl Driver {
    fn pulso(&mut self, alto_ns: u64, baixo_ns: u64) {
        self.b.mcu_dirigir(self.step, Saida::Alto);
        self.b.avancar(alto_ns);
        self.b.mcu_dirigir(self.step, Saida::Baixo);
        self.b.avancar(baixo_ns);
    }
    fn chip(&self) -> &A4988 {
        self.b.peca_como::<A4988>(self.d).unwrap()
    }
}

#[test]
fn passo_inteiro_200_pulsos_uma_volta() {
    let mut d = a4988();
    d.b.mcu_dirigir(d.dir, Saida::Alto);
    d.b.avancar(US);
    for _ in 0..200 {
        d.pulso(2 * US, 998 * US);
    }
    assert!((d.chip().angulo() - 360.0).abs() < 1e-9);
    assert_eq!(d.chip().passos(), 200);
}

#[test]
fn micropasso_pelos_pinos_ms() {
    // MS1 MS2 MS3 → divisor
    for (bits, div) in [
        (0b000u8, 1u32),
        (0b001, 2),
        (0b010, 4),
        (0b011, 8),
        (0b111, 16),
    ] {
        let mut d = a4988();
        for i in 0..3 {
            d.b.mcu_dirigir(d.ms[i], Saida::de_bit(bits & (1 << i) != 0));
        }
        d.b.avancar(US);
        for _ in 0..(200 * div) {
            d.pulso(US, US);
        }
        // DIR baixo = sentido negativo
        assert!(
            (d.chip().angulo() + 360.0).abs() < 1e-9,
            "divisor {div}: {}",
            d.chip().angulo()
        );
    }
}

#[test]
fn pulso_mais_curto_que_1_us_nao_conta() {
    let mut d = a4988();
    d.pulso(500, 2 * US);
    d.pulso(999, 2 * US);
    assert_eq!(d.chip().passos(), 0);
    assert_eq!(d.chip().ignorados(), 2);
    d.pulso(US, 2 * US);
    assert_eq!(d.chip().passos(), 1);
}

#[test]
fn dir_precisa_de_200_ns_de_setup() {
    let mut d = a4988();
    // DIR muda 100 ns antes da subida: ainda vale o anterior (baixo)
    d.b.mcu_dirigir(d.dir, Saida::Alto);
    d.b.avancar(100);
    d.pulso(2 * US, 2 * US);
    assert_eq!(d.chip().posicao_16(), -16);
    // com 200 ns já vale
    d.b.mcu_dirigir(d.dir, Saida::Baixo);
    d.b.avancar(US);
    d.b.mcu_dirigir(d.dir, Saida::Alto);
    d.b.avancar(200);
    d.pulso(2 * US, 2 * US);
    assert_eq!(d.chip().posicao_16(), 0);
}

#[test]
fn sleep_espera_1_ms_ao_acordar_e_enable_alto_segura_o_eixo() {
    let mut d = a4988();
    d.b.mcu_dirigir(d.slp, Saida::Baixo);
    d.b.avancar(10 * US);
    d.pulso(2 * US, 2 * US);
    d.b.mcu_dirigir(d.slp, Saida::Alto);
    d.b.avancar(500 * US);
    d.pulso(2 * US, 2 * US);
    assert_eq!(d.chip().posicao_16(), 0, "dormindo e acordando: ignora");
    d.b.avancar(MS);
    d.pulso(2 * US, 2 * US);
    assert_eq!(d.chip().posicao_16(), -16);
    d.b.mcu_dirigir(d.en, Saida::Alto);
    d.b.avancar(US);
    d.pulso(2 * US, 2 * US);
    assert_eq!(d.chip().posicao_16(), -16, "EN alto: saídas desligadas");
}
