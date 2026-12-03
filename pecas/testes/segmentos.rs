//! Display de 7 segmentos: estático e multiplexado (persistência de 20 ms).

use pecas::segmentos::{caractere, DIGITOS};
use pecas::{criar, Banco, Display7Seg, Saida, MS};

const SEGS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "DP"];

fn montar(id: &str, comuns: &[&str]) -> (Banco, usize, Vec<usize>, Vec<usize>) {
    let mut b = Banco::novo();
    let d = b.adicionar_peca(criar(id).unwrap());
    let segs: Vec<usize> = SEGS
        .iter()
        .map(|s| {
            let r = b.criar_rede(false);
            b.ligar(r, d, s);
            r
        })
        .collect();
    let com: Vec<usize> = comuns
        .iter()
        .map(|s| {
            let r = b.criar_rede(false);
            b.ligar(r, d, s);
            r
        })
        .collect();
    (b, d, segs, com)
}

fn escrever(b: &mut Banco, segs: &[usize], padrao: u8, anodo: bool) {
    for (i, r) in segs.iter().enumerate() {
        let aceso = padrao & (1 << i) != 0;
        b.mcu_dirigir(*r, Saida::de_bit(aceso != anodo));
    }
}

fn texto(b: &Banco, d: usize) -> String {
    b.peca_como::<Display7Seg>(d).unwrap().texto()
}

#[test]
fn tabela_de_caracteres() {
    assert_eq!(caractere(DIGITOS[7]), Some('7'));
    assert_eq!(caractere(DIGITOS[0xB]), Some('B'));
    assert_eq!(caractere(0), Some(' '));
    assert_eq!(caractere(0x40), Some('-'));
    assert_eq!(caractere(0x01), None);
}

#[test]
fn um_digito_catodo_e_anodo_comum() {
    let (mut b, d, segs, com) = montar("display-7seg", &["COM"]);
    b.mcu_dirigir(com[0], Saida::Baixo);
    escrever(&mut b, &segs, DIGITOS[7], false);
    b.avancar(50 * MS);
    assert_eq!(texto(&b, d), "7");

    b.definir_propriedade(d, "anodo_comum", 1.0).unwrap();
    b.mcu_dirigir(com[0], Saida::Alto);
    escrever(&mut b, &segs, DIGITOS[3] | 0x80, true);
    b.avancar(50 * MS);
    assert_eq!(texto(&b, d), "3.");
}

#[test]
fn quatro_digitos_multiplexados_aparecem_juntos() {
    let (mut b, d, segs, digs) = montar("display-7seg-4", &["DIG1", "DIG2", "DIG3", "DIG4"]);
    for r in &digs {
        b.mcu_dirigir(*r, Saida::Alto); // cátodo comum: dígito desligado em alto
    }
    // como a SevSeg: apaga, troca os segmentos, liga o dígito por 4 ms
    for _ in 0..25 {
        for (k, n) in [1u8, 2, 3, 4].iter().enumerate() {
            escrever(&mut b, &segs, DIGITOS[*n as usize], false);
            b.mcu_dirigir(digs[k], Saida::Baixo);
            b.avancar(4 * MS);
            b.mcu_dirigir(digs[k], Saida::Alto);
            escrever(&mut b, &segs, 0, false);
        }
    }
    assert_eq!(texto(&b, d), "1234");
    // parou de varrer: em duas janelas o display apaga
    b.avancar(50 * MS);
    assert_eq!(texto(&b, d), "    ");
}
