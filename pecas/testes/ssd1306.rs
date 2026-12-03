use crate::comum::MestreI2c;
use pecas::{criar, Banco, EstadoVisual, Ssd1306};

/// Colunas 5x7 dos caracteres do teste (bit 0 = linha de cima), como nas fontes de matriz de
/// pontos clássicas.
const O: [u8; 5] = [0x3E, 0x41, 0x41, 0x41, 0x3E];
const L: [u8; 5] = [0x00, 0x41, 0x7F, 0x40, 0x00];
const A: [u8; 5] = [0x20, 0x54, 0x54, 0x54, 0x78];

fn montar() -> (Banco, MestreI2c, usize) {
    let mut b = Banco::novo();
    let d = b.adicionar_peca(criar("ssd1306").unwrap());
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    b.ligar(scl, d, "SCL");
    b.ligar(sda, d, "SDA");
    let m = MestreI2c::novo(&mut b, scl, sda);
    (b, m, d)
}

fn comandos(b: &mut Banco, m: &MestreI2c, cmds: &[u8]) {
    let mut v = vec![0x00];
    v.extend_from_slice(cmds);
    assert!(m.escrever_tudo(b, 0x3C, &v), "sem ACK");
}

fn dados(b: &mut Banco, m: &MestreI2c, bytes: &[u8]) {
    // a biblioteca Wire do Arduino manda no máximo 30 bytes de dado por transação
    for parte in bytes.chunks(16) {
        let mut v = vec![0x40];
        v.extend_from_slice(parte);
        assert!(m.escrever_tudo(b, 0x3C, &v), "sem ACK");
    }
}

/// Sequência de inicialização da biblioteca Adafruit_SSD1306 para 128x64.
const INICIALIZACAO: &[u8] = &[
    0xAE, 0xD5, 0x80, 0xA8, 0x3F, 0xD3, 0x00, 0x40, 0x8D, 0x14, 0x20, 0x00, 0xA1, 0xC8, 0xDA, 0x12,
    0x81, 0xCF, 0xD9, 0xF1, 0xDB, 0x40, 0xA4, 0xA6, 0xAF,
];

fn tela(b: &Banco, d: usize) -> &Ssd1306 {
    b.peca_como::<Ssd1306>(d).unwrap()
}

#[test]
fn escreve_ola_e_confere_os_pixels() {
    let (mut b, m, d) = montar();
    comandos(&mut b, &m, INICIALIZACAO);
    assert!(tela(&b, d).ligado());
    // janela inteira, modo horizontal: a escrita começa em (0,0)
    comandos(&mut b, &m, &[0x21, 0, 127, 0x22, 0, 7]);
    let mut pagina0 = Vec::new();
    for g in [&O, &L, &A] {
        pagina0.extend_from_slice(g);
        pagina0.push(0); // espaço entre letras
    }
    pagina0.resize(128, 0);
    dados(&mut b, &m, &pagina0);
    dados(&mut b, &m, &[0u8; 128 * 7]);

    let t = tela(&b, d);
    assert_eq!(t.bytes_escritos(), 1024);
    // cada pixel das três letras bate com a matriz da fonte
    for (i, g) in [&O, &L, &A].iter().enumerate() {
        for (c, col) in g.iter().enumerate() {
            for linha in 0..8 {
                let esperado = col >> linha & 1 != 0;
                assert_eq!(
                    t.pixel(i * 6 + c, linha),
                    esperado,
                    "letra {i}, coluna {c}, linha {linha}"
                );
            }
        }
    }
    let arte = t.para_ascii();
    let linhas: Vec<&str> = arte.lines().take(8).collect();
    let esperado = [
        ".###...##.........",
        "#...#...#.........",
        "#...#...#....###..",
        "#...#...#.......#.",
        "#...#...#....####.",
        "#...#...#...#...#.",
        ".###...###...####.",
        "..................",
    ];
    for (y, e) in esperado.iter().enumerate() {
        assert_eq!(&linhas[y][..18], *e, "linha {y}");
    }
    // o resto da tela está apagado
    assert!(arte.lines().skip(8).all(|l| !l.contains('#')));
}

#[test]
fn bits_e_png_representam_a_mesma_imagem() {
    let (mut b, m, d) = montar();
    comandos(&mut b, &m, INICIALIZACAO);
    comandos(&mut b, &m, &[0x21, 0, 4, 0x22, 0, 0]);
    dados(&mut b, &m, &O);
    let t = tela(&b, d);
    let bits = t.bits();
    assert_eq!(bits.len(), 1024);
    assert_eq!(bits[0], 0b0111_0000, "linha 0 do O: .###.");
    assert_eq!(bits[16], 0b1000_1000, "linha 1 do O: #...#");
    match b.peca(d).estado_visual() {
        EstadoVisual::Bits {
            largura,
            altura,
            dados,
        } => {
            assert_eq!((largura, altura), (128, 64));
            assert_eq!(dados, bits);
        }
        outro => panic!("{outro:?}"),
    }
    let png = t.para_png(2);
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 256);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 128);
    assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
}

#[test]
fn modo_de_pagina_posiciona_coluna_e_pagina() {
    let (mut b, m, d) = montar();
    comandos(&mut b, &m, &[0xAF, 0x20, 0x02]);
    // página 3, coluna 0x25 = 37 (baixo 5, alto 2)
    comandos(&mut b, &m, &[0xB3, 0x05, 0x12]);
    dados(&mut b, &m, &[0xFF, 0x01]);
    let t = tela(&b, d);
    assert_eq!(t.gddram()[3 * 128 + 37], 0xFF);
    assert_eq!(t.gddram()[3 * 128 + 38], 0x01);
    assert!(t.pixel(37, 24) && t.pixel(37, 31) && t.pixel(38, 24) && !t.pixel(38, 25));
}

#[test]
fn modo_horizontal_quebra_a_linha_na_janela() {
    let (mut b, m, d) = montar();
    comandos(&mut b, &m, &[0xAF, 0x20, 0x00, 0x21, 10, 12, 0x22, 1, 2]);
    dados(&mut b, &m, &[1, 2, 3, 4, 5, 6, 7]);
    let g = tela(&b, d).gddram();
    assert_eq!(&g[256 + 10..256 + 13], &[4, 5, 6]);
    // o sétimo byte dá a volta para o início da janela e sobrescreve o primeiro
    assert_eq!(&g[128 + 10..128 + 13], &[7, 2, 3]);
}

#[test]
fn inverter_apagar_e_contraste() {
    let (mut b, m, d) = montar();
    comandos(&mut b, &m, &[0xAF, 0x81, 0x20]);
    assert_eq!(tela(&b, d).contraste(), 0x20);
    comandos(&mut b, &m, &[0x21, 0, 0, 0x22, 0, 0]);
    dados(&mut b, &m, &[0x01]);
    assert!(tela(&b, d).pixel(0, 0) && !tela(&b, d).pixel(0, 1));
    comandos(&mut b, &m, &[0xA7]);
    assert!(!tela(&b, d).pixel(0, 0) && tela(&b, d).pixel(0, 1) && tela(&b, d).invertido());
    comandos(&mut b, &m, &[0xA6, 0xAE]);
    assert!(!tela(&b, d).ligado() && !tela(&b, d).pixel(0, 0));
}

#[test]
fn endereco_alternativo_0x3d_e_nack_para_outros() {
    let (mut b, m, d) = montar();
    assert!(
        !m.escrever_tudo(&mut b, 0x3D, &[0x00, 0xAF]),
        "0x3D não é deste módulo"
    );
    assert!(!tela(&b, d).ligado());
    b.definir_propriedade(d, "endereco", 61.0).unwrap();
    assert!(m.escrever_tudo(&mut b, 0x3D, &[0x00, 0xAF]));
    assert!(tela(&b, d).ligado());
}

#[test]
fn byte_de_controle_com_bit_co_alterna_comando_e_dado() {
    let (mut b, m, d) = montar();
    // Co=1: cada par (controle, byte) escolhe de novo; 0x80 = comando, 0xC0 = dado
    assert!(m.escrever_tudo(
        &mut b,
        0x3C,
        &[0x80, 0xAF, 0xC0, 0xAA, 0x80, 0xB1, 0xC0, 0x55]
    ));
    let t = tela(&b, d);
    assert!(t.ligado());
    assert_eq!(t.gddram()[0], 0xAA);
    assert_eq!(t.gddram()[128 + 1], 0x55);
}
