//! DS18B20 por 1-Wire com os tempos do datasheet (mestre da nota de aplicação 126).

use crate::comum::MestreUmFio;
use pecas::umfio::crc8;
use pecas::{criar, Banco, Ds18b20, Nivel, MS, US};

fn montar(n: usize) -> (Banco, MestreUmFio, Vec<usize>) {
    let mut b = Banco::novo();
    let fio = b.criar_rede(true); // pull-up de 4,7 kΩ
    let mut s = vec![];
    for i in 0..n {
        let p = b.adicionar_peca(criar("ds18b20").unwrap());
        b.ligar(fio, p, "DQ");
        b.definir_propriedade(p, "serie", (0x1234 + i * 0x0101_0000) as f64)
            .unwrap();
        s.push(p);
    }
    let m = MestreUmFio::novo(&mut b, fio);
    b.avancar(MS);
    (b, m, s)
}

fn scratchpad(b: &mut Banco, m: &MestreUmFio) -> [u8; 9] {
    let mut s = [0u8; 9];
    for x in s.iter_mut() {
        *x = m.ler(b);
    }
    s
}

#[test]
fn presenca_30_us_depois_do_reset_por_120_us() {
    let (mut b, m, _) = montar(1);
    b.mcu_dirigir(m.fio, pecas::Saida::Baixo);
    b.avancar(480 * US);
    b.mcu_dirigir(m.fio, pecas::Saida::Solto);
    let solta = b.agora();
    b.avancar(500 * US);
    let h: Vec<_> = b
        .historico(m.fio)
        .iter()
        .filter(|(t, _)| *t > solta)
        .copied()
        .collect();
    assert_eq!(
        h,
        vec![
            (solta + 30 * US, Nivel::Baixo),
            (solta + 150 * US, Nivel::Alto)
        ]
    );
    // reset curto (< 480 µs) não é reset
    b.mcu_dirigir(m.fio, pecas::Saida::Baixo);
    b.avancar(300 * US);
    b.mcu_dirigir(m.fio, pecas::Saida::Solto);
    b.avancar(70 * US);
    assert_eq!(b.nivel(m.fio), Nivel::Alto);
}

#[test]
fn liga_com_85_graus_e_le_a_rom() {
    let (mut b, m, s) = montar(1);
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0x33); // READ ROM
    let rom: Vec<u8> = (0..8).map(|_| m.ler(&mut b)).collect();
    assert_eq!(rom[0], 0x28, "família do DS18B20");
    assert_eq!(crc8(&rom[..7]), rom[7]);
    assert_eq!(rom, b.peca_como::<Ds18b20>(s[0]).unwrap().rom().to_vec());
    m.escrever(&mut b, 0xBE); // READ SCRATCHPAD
    let sp = scratchpad(&mut b, &m);
    assert_eq!(crc8(&sp[..8]), sp[8]);
    assert_eq!([sp[0], sp[1]], [0x50, 0x05], "+85 °C ao ligar");
    assert_eq!(sp[4], 0x7F, "12 bits de fábrica");
}

#[test]
fn converte_em_750_ms_e_le_a_temperatura() {
    let (mut b, m, s) = montar(1);
    b.definir_propriedade(s[0], "temperatura", 22.0).unwrap();
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC); // SKIP ROM
    m.escrever(&mut b, 0x44); // CONVERT T
    let t0 = b.agora();
    // os slots de leitura dão 0 enquanto converte (DallasTemperature espera assim)
    let mut pronto = None;
    while b.agora() < t0 + 800 * MS {
        if m.ler_bit(&mut b) {
            pronto = Some(b.agora() - t0);
            break;
        }
        b.avancar(MS);
    }
    let pronto = pronto.expect("não terminou");
    assert!((750 * MS..752 * MS).contains(&pronto), "{} ms", pronto / MS);
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0xBE);
    let sp = scratchpad(&mut b, &m);
    assert_eq!(crc8(&sp[..8]), sp[8]);
    assert_eq!(i16::from_le_bytes([sp[0], sp[1]]), 352, "22 °C × 16");

    b.definir_propriedade(s[0], "temperatura", -10.125).unwrap();
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0x44);
    b.avancar(760 * MS);
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0xBE);
    let sp = scratchpad(&mut b, &m);
    assert_eq!(i16::from_le_bytes([sp[0], sp[1]]), -162, "-10,125 °C × 16");
}

#[test]
fn nove_bits_convertem_em_93_75_ms() {
    let (mut b, m, s) = montar(1);
    b.definir_propriedade(s[0], "temperatura", 22.5625).unwrap();
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0x4E); // WRITE SCRATCHPAD: TH, TL, config (9 bits)
    for x in [0x4B, 0x46, 0x1F] {
        m.escrever(&mut b, x);
    }
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0x44);
    let t0 = b.agora();
    b.rodar_ate(t0 + 93 * MS);
    assert!(!m.ler_bit(&mut b), "ainda convertendo antes de 93,75 ms");
    b.rodar_ate(t0 + 94 * MS);
    assert!(m.ler_bit(&mut b));
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0xBE);
    let sp = scratchpad(&mut b, &m);
    assert_eq!(sp[4], 0x1F);
    assert_eq!(
        f64::from(i16::from_le_bytes([sp[0], sp[1]])) / 16.0,
        22.5,
        "9 bits: passo de 0,5 °C"
    );
}

/// Busca de ROM (nota de aplicação 187 da Maxim; posições contadas a partir de 1).
fn buscar_todos(b: &mut Banco, m: &MestreUmFio) -> Vec<[u8; 8]> {
    let mut achados = vec![];
    let mut ultima_divergencia = 0usize;
    let mut rom = [0u8; 8];
    loop {
        assert!(m.reset(b));
        m.escrever(b, 0xF0);
        let mut ultimo_zero = 0usize;
        for n in 1..=64usize {
            let i = n - 1;
            let bit = m.ler_bit(b);
            let comp = m.ler_bit(b);
            assert!(!(bit && comp), "ninguém respondeu no bit {n}");
            let dir = if bit != comp {
                bit
            } else {
                let d = if n < ultima_divergencia {
                    rom[i / 8] & (1 << (i % 8)) != 0
                } else {
                    n == ultima_divergencia
                };
                if !d {
                    ultimo_zero = n;
                }
                d
            };
            if dir {
                rom[i / 8] |= 1 << (i % 8);
            } else {
                rom[i / 8] &= !(1 << (i % 8));
            }
            m.escrever_bit(b, dir);
        }
        achados.push(rom);
        ultima_divergencia = ultimo_zero;
        if ultima_divergencia == 0 {
            break;
        }
    }
    achados
}

#[test]
fn dois_sensores_no_mesmo_fio_busca_e_match_rom() {
    let (mut b, m, s) = montar(2);
    b.definir_propriedade(s[0], "temperatura", 10.0).unwrap();
    b.definir_propriedade(s[1], "temperatura", 30.5).unwrap();
    let mut achados = buscar_todos(&mut b, &m);
    achados.sort();
    let mut esperados: Vec<[u8; 8]> = s
        .iter()
        .map(|p| b.peca_como::<Ds18b20>(*p).unwrap().rom())
        .collect();
    esperados.sort();
    assert_eq!(achados, esperados);
    // converte todos de uma vez e lê cada um com MATCH ROM
    assert!(m.reset(&mut b));
    m.escrever(&mut b, 0xCC);
    m.escrever(&mut b, 0x44);
    b.avancar(760 * MS);
    for (p, graus) in [(s[0], 10.0), (s[1], 30.5)] {
        let rom = b.peca_como::<Ds18b20>(p).unwrap().rom();
        assert!(m.reset(&mut b));
        m.escrever(&mut b, 0x55);
        for x in rom {
            m.escrever(&mut b, x);
        }
        m.escrever(&mut b, 0xBE);
        let sp = scratchpad(&mut b, &m);
        assert_eq!(crc8(&sp[..8]), sp[8]);
        assert_eq!(f64::from(i16::from_le_bytes([sp[0], sp[1]])) / 16.0, graus);
    }
}
