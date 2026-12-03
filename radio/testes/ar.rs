use radio::propagacao::{alcance_m, perda_percurso_db};
use radio::*;

const MS: Ns = 1_000_000;

fn lora() -> Canal {
    Canal::lora(915_000_000, 7, 125_000, 0x12)
}

/// Ar com metros_por_unidade = 1 (coordenadas em metros) e os rádios dados por x.
fn ar_com(xs: &[f64], config: ConfigAr) -> (Ar, Vec<IdRadio>) {
    let mut ar = Ar::novo(ConfigAr {
        metros_por_unidade: 1.0,
        ..config
    });
    let ids = xs
        .iter()
        .enumerate()
        .map(|(i, x)| ar.adicionar(format!("r{i}"), *x, 0.0))
        .collect();
    (ar, ids)
}

fn tx(ar: &mut Ar, id: IdRadio, t: Ns, canal: Canal, dbm: f64, dados: &[u8]) {
    ar.registrar(
        id,
        EventoAr::Transmitir {
            t,
            canal,
            potencia_dbm: dbm,
            duracao: 10 * MS,
            dados: dados.to_vec(),
        },
    );
}

fn escutar(ar: &mut Ar, id: IdRadio, t: Ns, canal: Option<Canal>) {
    ar.registrar(id, EventoAr::Escutar { t, canal });
}

#[test]
fn entrega_com_rssi_pela_distancia() {
    let (mut ar, r) = ar_com(&[0.0, 100.0], ConfigAr::default());
    escutar(&mut ar, r[1], 0, Some(lora()));
    tx(&mut ar, r[0], MS, lora(), 14.0, b"oi");
    assert_eq!(ar.proximo_evento(), Some(11 * MS));
    ar.avancar(10 * MS);
    assert!(
        ar.tirar_entregas().is_empty(),
        "antes do fim do quadro nada chega"
    );
    ar.avancar(11 * MS);
    let e = ar.tirar_entregas();
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].t, e[0].emissor, e[0].receptor), (11 * MS, r[0], r[1]));
    assert_eq!(e[0].dados, b"oi");
    let esperado = 14.0 - perda_percurso_db(100.0, 915_000_000, 3.0);
    assert!((e[0].rssi_dbm - esperado).abs() < 1e-9);
    // 915 MHz a 100 m com n = 3: 31,7 + 60 = 91,7 dB de perda
    assert!(
        (e[0].rssi_dbm - (14.0 - 91.68)).abs() < 0.05,
        "{}",
        e[0].rssi_dbm
    );
    assert!(e[0].snr_db > 0.0);
    assert_eq!(ar.estatistica().entregas, 1);
}

#[test]
fn alcance_depende_da_distancia_e_da_tecnologia() {
    let n24 = Canal::nrf24(76, 1_000_000);
    let alc_lora = alcance_m(14.0, lora().sensibilidade_dbm(), 915_000_000, 3.0);
    let alc_nrf = alcance_m(0.0, n24.sensibilidade_dbm(), n24.frequencia_hz, 3.0);
    // LoRa SF7 a 14 dBm vai a km; nRF24 a 0 dBm, a dezenas de metros (dentro de casa, n = 3)
    assert!(alc_lora > 2_000.0 && alc_lora < 5_000.0, "{alc_lora}");
    assert!(alc_nrf > 20.0 && alc_nrf < 60.0, "{alc_nrf}");

    for (canal, dbm, alc) in [(lora(), 14.0, alc_lora), (n24, 0.0, alc_nrf)] {
        let (mut ar, r) = ar_com(&[0.0, alc * 0.95, alc * 1.05], ConfigAr::default());
        escutar(&mut ar, r[1], 0, Some(canal));
        escutar(&mut ar, r[2], 0, Some(canal));
        tx(&mut ar, r[0], 0, canal, dbm, b"x");
        ar.avancar(20 * MS);
        let e = ar.tirar_entregas();
        assert_eq!(e.len(), 1, "{canal:?}");
        assert_eq!(e[0].receptor, r[1]);
        let d = ar.tirar_descartes();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].receptor, d[0].motivo), (r[2], Motivo::ForaDeAlcance));
    }
}

#[test]
fn mover_no_mapa_muda_o_alcance() {
    // escala padrão: 10 unidades do Mapa = 1 m
    let mut ar = Ar::default();
    let a = ar.adicionar("a", 100.0, 100.0);
    let b = ar.adicionar("b", 310.0, 100.0);
    assert!((ar.distancia_m(a, b) - 21.0).abs() < 1e-9);
    let n24 = Canal::nrf24(76, 1_000_000);
    escutar(&mut ar, b, 0, Some(n24));
    tx(&mut ar, a, 0, n24, 0.0, b"1");
    ar.avancar(10 * MS);
    assert_eq!(ar.tirar_entregas().len(), 1);
    ar.mover(b, 100.0, 5_100.0); // 500 m
    tx(&mut ar, a, 20 * MS, n24, 0.0, b"2");
    ar.avancar(30 * MS);
    assert!(ar.tirar_entregas().is_empty());
}

#[test]
fn colisao_derruba_os_dois() {
    let (mut ar, r) = ar_com(&[0.0, 10.0, 20.0], ConfigAr::default());
    escutar(&mut ar, r[1], 0, Some(lora()));
    tx(&mut ar, r[0], 0, lora(), 14.0, b"a");
    tx(&mut ar, r[2], 5 * MS, lora(), 14.0, b"b"); // sobrepõe 5 ms
    ar.avancar(20 * MS);
    assert!(ar.tirar_entregas().is_empty());
    let d = ar.tirar_descartes();
    assert_eq!(d.len(), 2);
    assert!(d.iter().all(|d| d.motivo == Motivo::Colisao));
    assert_eq!(ar.estatistica().colisoes, 2);

    // sem sobreposição: os dois chegam
    tx(&mut ar, r[0], 30 * MS, lora(), 14.0, b"c");
    tx(&mut ar, r[2], 40 * MS, lora(), 14.0, b"d");
    ar.avancar(60 * MS);
    let e: Vec<_> = ar.tirar_entregas().into_iter().map(|e| e.dados).collect();
    assert_eq!(e, [b"c".to_vec(), b"d".to_vec()]);
}

#[test]
fn sf_diferente_nao_colide_e_nao_e_entendido() {
    let sf9 = Canal::lora(915_000_000, 9, 125_000, 0x12);
    let (mut ar, r) = ar_com(&[0.0, 10.0, 20.0], ConfigAr::default());
    escutar(&mut ar, r[1], 0, Some(lora()));
    tx(&mut ar, r[0], 0, lora(), 14.0, b"a");
    tx(&mut ar, r[2], 0, sf9, 14.0, b"b");
    ar.avancar(20 * MS);
    let e = ar.tirar_entregas();
    assert_eq!(e.len(), 1, "só o SF7 chega ao receptor em SF7");
    assert_eq!(e[0].dados, b"a");
}

#[test]
fn captura_salva_o_mais_forte() {
    let config = ConfigAr {
        captura_db: Some(6.0),
        ..ConfigAr::default()
    };
    // receptor a 10 m de um e 1000 m do outro: diferença enorme
    let (mut ar, r) = ar_com(&[0.0, 10.0, 1010.0], config);
    escutar(&mut ar, r[1], 0, Some(lora()));
    tx(&mut ar, r[0], 0, lora(), 14.0, b"forte");
    tx(&mut ar, r[2], 0, lora(), 14.0, b"fraco");
    ar.avancar(20 * MS);
    let e = ar.tirar_entregas();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].dados, b"forte");
}

#[test]
fn quem_nao_escutava_o_tempo_todo_nao_recebe() {
    let (mut ar, r) = ar_com(&[0.0, 5.0, 6.0, 7.0, 8.0], ConfigAr::default());
    escutar(&mut ar, r[1], 0, Some(lora())); // escuta o tempo todo
    escutar(&mut ar, r[2], 2 * MS, Some(lora())); // começou depois
    escutar(&mut ar, r[3], 0, Some(lora()));
    escutar(&mut ar, r[3], 5 * MS, None); // parou no meio
    escutar(
        &mut ar,
        r[4],
        0,
        Some(Canal::lora(868_000_000, 7, 125_000, 0x12)),
    ); // outro canal
    tx(&mut ar, r[0], MS, lora(), 14.0, b"x");
    ar.avancar(20 * MS);
    let e = ar.tirar_entregas();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].receptor, r[1]);
    // só registra descarte de quem podia ouvir
    assert!(ar.tirar_descartes().is_empty());
}

#[test]
fn quem_transmite_nao_recebe() {
    let (mut ar, r) = ar_com(&[0.0, 5.0], ConfigAr::default());
    escutar(&mut ar, r[0], 0, Some(lora()));
    escutar(&mut ar, r[1], 0, Some(lora()));
    tx(&mut ar, r[0], 0, lora(), 14.0, b"a");
    tx(&mut ar, r[1], 0, lora(), 14.0, b"b");
    ar.avancar(20 * MS);
    assert!(ar.tirar_entregas().is_empty());
}

#[test]
fn perda_total_parcial_e_repetivel() {
    let canal = lora();
    let rodar = |perda: f64, semente: u64| -> Vec<bool> {
        let (mut ar, r) = ar_com(
            &[0.0, 10.0],
            ConfigAr {
                perda,
                semente,
                ..ConfigAr::default()
            },
        );
        escutar(&mut ar, r[1], 0, Some(canal));
        (0..1000u64)
            .map(|i| {
                tx(&mut ar, r[0], i * 20 * MS, canal, 14.0, b"p");
                ar.avancar(i * 20 * MS + 15 * MS);
                !ar.tirar_entregas().is_empty()
            })
            .collect()
    };
    assert!(rodar(0.0, 1).iter().all(|x| *x));
    assert!(rodar(1.0, 1).iter().all(|x| !*x));
    let a = rodar(0.3, 7);
    let chegaram = a.iter().filter(|x| **x).count();
    assert!(
        (640..=760).contains(&chegaram),
        "{chegaram} de 1000 com 30 % de perda"
    );
    assert_eq!(a, rodar(0.3, 7), "mesma semente, mesmas perdas");
    assert_ne!(a, rodar(0.3, 8));
}

#[test]
fn perda_por_enlace() {
    let (mut ar, r) = ar_com(&[0.0, 10.0, 20.0], ConfigAr::default());
    ar.definir_perda_enlace(r[1], r[0], Some(1.0));
    escutar(&mut ar, r[1], 0, Some(lora()));
    escutar(&mut ar, r[2], 0, Some(lora()));
    tx(&mut ar, r[0], 0, lora(), 14.0, b"x");
    ar.avancar(20 * MS);
    let e = ar.tirar_entregas();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].receptor, r[2]);
    assert_eq!(ar.tirar_descartes()[0].motivo, Motivo::Perda);
    ar.definir_perda_enlace(r[0], r[1], None);
    tx(&mut ar, r[0], 30 * MS, lora(), 14.0, b"y");
    ar.avancar(50 * MS);
    assert_eq!(ar.tirar_entregas().len(), 2);
}

#[test]
fn sinal_no_canal_para_deteccao_de_portadora() {
    let (mut ar, r) = ar_com(&[0.0, 10.0], ConfigAr::default());
    tx(&mut ar, r[0], MS, lora(), 14.0, b"x");
    assert!(ar.sinal_no_canal(r[1], &lora(), 0).is_none());
    assert!(ar.sinal_no_canal(r[1], &lora(), 5 * MS).is_some());
    assert!(
        ar.sinal_no_canal(r[0], &lora(), 5 * MS).is_none(),
        "o próprio sinal não conta"
    );
    ar.avancar(20 * MS);
    assert!(ar.sinal_no_canal(r[1], &lora(), 20 * MS).is_none());
}

#[test]
fn relatos_ble_por_distancia() {
    let mut ar = Ar::default();
    let a = ar.adicionar("a", 0.0, 0.0);
    let b = ar.adicionar("b", 100.0, 0.0); // 10 m
    let c = ar.adicionar("c", 100_000.0, 0.0); // 10 km
    let anuncios = [radio::ble::AnuncioBle {
        emissor: a,
        endereco: radio::ble::endereco_virtual(a),
        dados: vec![2, 1, 6],
        resposta: vec![3, 9, b'o', b'i'],
        potencia_dbm: 0.0,
    }];
    let rb = ar.ble_relatos(b, &anuncios, true);
    assert_eq!(rb.len(), 1);
    assert_eq!(rb[0].resposta, [3, 9, b'o', b'i']);
    assert!(
        rb[0].rssi_dbm < -40 && rb[0].rssi_dbm > -94,
        "{}",
        rb[0].rssi_dbm
    );
    assert!(ar.ble_relatos(b, &anuncios, false)[0].resposta.is_empty());
    assert!(ar.ble_relatos(c, &anuncios, true).is_empty());
    assert!(
        ar.ble_relatos(a, &anuncios, true).is_empty(),
        "ninguém ouve a si mesmo"
    );
}
