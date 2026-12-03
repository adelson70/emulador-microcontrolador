//! UART genérica (terminal) e GPS NMEA, com tempo de bit = 1/baud.

use crate::comum::{mcu_uart_enviar, mcu_uart_ler};
use pecas::gps::checksum_nmea;
use pecas::{criar, Banco, EstadoVisual, Gps, Nivel, Peca, Uart, MS, S};

fn terminal(baud: f64) -> (Banco, usize, usize, usize) {
    let mut b = Banco::novo();
    let u = b.adicionar_peca(criar("uart").unwrap());
    let tx = b.criar_rede(false);
    let rx = b.criar_rede(false);
    b.ligar(tx, u, "TX");
    b.ligar(rx, u, "RX");
    b.definir_propriedade(u, "baud", baud).unwrap();
    b.mcu_dirigir(rx, pecas::Saida::Alto); // TX do chip ocioso
    b.avancar(MS);
    (b, u, tx, rx)
}

#[test]
fn terminal_recebe_o_que_o_chip_manda() {
    for baud in [9600.0, 115200.0, 1_000_000.0] {
        let (mut b, u, _, rx) = terminal(baud);
        mcu_uart_enviar(&mut b, rx, baud, b"Oi, mundo!\r\nlinha 2\n");
        b.avancar(MS);
        let t = b.peca_como::<Uart>(u).unwrap();
        assert_eq!(t.texto(), "Oi, mundo!\r\nlinha 2\n", "{baud}");
        assert_eq!(t.erros_de_quadro(), 0);
        assert_eq!(
            t.estado_visual(),
            EstadoVisual::Texto(vec!["Oi, mundo!".into(), "linha 2".into()])
        );
    }
}

#[test]
fn baud_errado_da_erro_de_quadro() {
    let (mut b, u, _, rx) = terminal(115200.0);
    mcu_uart_enviar(&mut b, rx, 9600.0, b"\x00");
    b.avancar(MS);
    assert!(b.peca_como::<Uart>(u).unwrap().erros_de_quadro() > 0);
}

#[test]
fn terminal_manda_para_o_chip_com_o_tempo_de_bit_certo() {
    let (mut b, u, tx, _) = terminal(9600.0);
    assert_eq!(b.nivel(tx), Nivel::Alto, "ocioso em alto");
    let t0 = b.agora();
    let mut saidas = vec![];
    b.peca_como_mut::<Uart>(u)
        .unwrap()
        .enviar(t0, b"AT\r\n", &mut saidas);
    b.entregar(u, saidas);
    b.avancar(10 * MS);
    assert_eq!(mcu_uart_ler(&b, tx, 9600.0, t0, b.agora()), b"AT\r\n");
    // 'A' = 0x41 (LSB primeiro): start 0, depois 1 → a primeira subida vem 1 bit depois
    let h: Vec<_> = b.historico(tx).iter().filter(|(t, _)| *t >= t0).collect();
    assert_eq!(h[0].0, t0);
    assert_eq!(h[1].0 - t0, 104_167, "1/9600 s");
    // pela propriedade também
    b.definir_propriedade(u, "enviar_byte", f64::from(0x55u8))
        .unwrap();
    let t1 = b.agora();
    b.avancar(5 * MS);
    assert_eq!(mcu_uart_ler(&b, tx, 9600.0, t1, b.agora()), vec![0x55]);
}

#[test]
fn gps_manda_rmc_e_gga_uma_vez_por_segundo() {
    let mut b = Banco::novo();
    let g = b.adicionar_peca(criar("gps-neo6m").unwrap());
    let tx = b.criar_rede(false);
    b.ligar(tx, g, "TX");
    b.avancar(2 * S + 500 * MS);
    assert_eq!(b.peca_como::<Gps>(g).unwrap().rajadas(), 2);
    // a primeira rajada começa exatamente em 1 s
    let primeira = b
        .historico(tx)
        .iter()
        .find(|(t, n)| *t > 0 && *n == Nivel::Baixo)
        .unwrap()
        .0;
    assert_eq!(primeira, S);
    let bytes = mcu_uart_ler(&b, tx, 9600.0, 1, b.agora());
    let texto = String::from_utf8(bytes).unwrap();
    let frases: Vec<&str> = texto.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(frases.len(), 4, "{texto}");
    for f in &frases {
        let (corpo, cs) = f[1..].split_once('*').unwrap();
        assert_eq!(
            u8::from_str_radix(cs, 16).unwrap(),
            checksum_nmea(corpo),
            "{f}"
        );
    }
    assert!(
        frases[0]
            .starts_with("$GPRMC,000001.00,A,2840.65000,S,04922.18200,W,0.000,0.00,010126,,,A*"),
        "{}",
        frases[0]
    );
    assert!(frases[1].starts_with("$GPGGA,000001.00,2840.65000,S,04922.18200,W,1,08,1.00,46.0,M"));
    assert!(frases[2].starts_with("$GPRMC,000002.00,A,"));
    // a rajada a 9600 cabe folgada no segundo
    let ultima = b.historico(tx).last().unwrap().0;
    assert!(ultima < 2 * S + 200 * MS);
}

#[test]
fn gps_sem_fixo_e_velocidade_em_nos() {
    let mut g = Gps::novo();
    let mut s = vec![];
    g.definir_propriedade(0, "velocidade_kmh", 18.52, &mut s)
        .unwrap();
    g.definir_propriedade(0, "curso", 90.0, &mut s).unwrap();
    assert!(g.frases_em(3661).contains("010101.00"));
    assert!(
        g.frases_em(0).contains(",10.000,90.00,"),
        "18,52 km/h = 10 nós"
    );
    g.definir_propriedade(0, "fixo", 0.0, &mut s).unwrap();
    let f = g.frases_em(5);
    assert!(f.starts_with("$GPRMC,000005.00,V,,,,,,,010126,,,N*"), "{f}");
    assert!(f.contains("$GPGGA,000005.00,,,,,0,"));
}
