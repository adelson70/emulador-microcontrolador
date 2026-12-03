use crate::comum::esperar_nivel;
use pecas::{criar, Banco, Dht22, Nivel, Saida, MS, US};

/// Lê o DHT22 como o `DHT.h` da Adafruit/Arduino: início 1 ms baixo, solta, mede a resposta e
/// amostra cada bit 40 µs depois da subida (alto > 40 µs = 1).
fn ler(b: &mut Banco, rede: usize) -> Option<[u8; 5]> {
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(MS); // 1 ms
    b.mcu_dirigir(rede, Saida::Solto);
    let solto = b.agora();
    b.avancar(8 * MS); // deixa a peça responder

    // resposta: baixo ~80 µs, alto ~80 µs
    let t_baixo = esperar_nivel(b, rede, solto, Nivel::Baixo, 60)?;
    let t_alto = esperar_nivel(b, rede, t_baixo, Nivel::Alto, 100)?;
    let largura_baixo = t_alto - t_baixo;
    assert!(
        (75 * US..=85 * US).contains(&largura_baixo),
        "baixo de resposta {largura_baixo} ns"
    );
    let mut t = esperar_nivel(b, rede, t_alto, Nivel::Baixo, 100)?;
    let largura_alto = t - t_alto;
    assert!(
        (75 * US..=85 * US).contains(&largura_alto),
        "alto de resposta {largura_alto} ns"
    );

    let mut dados = [0u8; 5];
    for bit in 0..40 {
        // cada bit: 50 µs baixo, depois alto
        let subida = esperar_nivel(b, rede, t, Nivel::Alto, 80)?;
        assert!(
            (45 * US..=55 * US).contains(&(subida - t)),
            "baixo do bit {bit}: {} ns",
            subida - t
        );
        let valor = b.nivel_em(rede, subida + 40 * US) == Nivel::Alto;
        dados[bit / 8] = (dados[bit / 8] << 1) | u8::from(valor);
        t = esperar_nivel(b, rede, subida, Nivel::Baixo, 100)?;
    }
    Some(dados)
}

fn montar() -> (Banco, usize, usize) {
    let mut b = Banco::novo();
    let dht = b.adicionar_peca(criar("dht22").unwrap());
    let rede = b.criar_rede(true); // pull-up de 10 kΩ
    b.ligar(rede, dht, "SDA");
    (b, dht, rede)
}

#[test]
fn le_25_graus_e_60_por_cento() {
    let (mut b, dht, rede) = montar();
    b.definir_propriedade(dht, "temperatura", 25.0).unwrap();
    b.definir_propriedade(dht, "umidade", 60.0).unwrap();
    let d = ler(&mut b, rede).expect("o sensor não respondeu");
    assert_eq!(
        d[4],
        d[0].wrapping_add(d[1])
            .wrapping_add(d[2])
            .wrapping_add(d[3]),
        "soma errada"
    );
    let umidade = f64::from(u16::from_be_bytes([d[0], d[1]])) / 10.0;
    let temperatura = f64::from(u16::from_be_bytes([d[2], d[3]])) / 10.0;
    assert_eq!(umidade, 60.0);
    assert_eq!(temperatura, 25.0);
    assert_eq!(b.peca_como::<Dht22>(dht).unwrap().leituras(), 1);
    // depois do quadro o fio fica solto (alto pelo pull-up)
    assert_eq!(b.nivel(rede), Nivel::Alto);
}

#[test]
fn temperatura_negativa_usa_o_bit_de_sinal() {
    let (mut b, dht, rede) = montar();
    b.definir_propriedade(dht, "temperatura", -10.5).unwrap();
    b.definir_propriedade(dht, "umidade", 99.9).unwrap();
    let d = ler(&mut b, rede).unwrap();
    let t = u16::from_be_bytes([d[2], d[3]]);
    assert_eq!(t, 0x8000 | 105);
    assert_eq!(u16::from_be_bytes([d[0], d[1]]), 999);
}

#[test]
fn le_duas_vezes_seguidas() {
    let (mut b, dht, rede) = montar();
    b.definir_propriedade(dht, "temperatura", 18.3).unwrap();
    let a = ler(&mut b, rede).unwrap();
    b.definir_propriedade(dht, "temperatura", 30.1).unwrap();
    let c = ler(&mut b, rede).unwrap();
    assert_eq!(u16::from_be_bytes([a[2], a[3]]), 183);
    assert_eq!(u16::from_be_bytes([c[2], c[3]]), 301);
}

#[test]
fn pulso_de_inicio_curto_demais_e_ignorado() {
    let (mut b, _dht, rede) = montar();
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(300 * US); // menos que 0,8 ms
    b.mcu_dirigir(rede, Saida::Solto);
    b.avancar(MS);
    assert_eq!(
        b.historico(rede).len(),
        3,
        "a peça não deveria ter respondido"
    );
}

#[test]
fn valores_fora_da_faixa_sao_recusados() {
    let (mut b, dht, _) = montar();
    assert!(b.definir_propriedade(dht, "umidade", 101.0).is_err());
    assert!(b.definir_propriedade(dht, "temperatura", f64::NAN).is_err());
    assert!(b.definir_propriedade(dht, "pressao", 1.0).is_err());
}
