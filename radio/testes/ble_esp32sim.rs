//! Prova de viabilidade da L5: anúncio e varredura BLE entre dois controladores HCI virtuais do
//! esp32sim (`esp_soc::ble`), com o ar decidindo quem ouve quem pela distância no Mapa.
//!
//! O que está aqui é a ponte que o integrador (Onda B) leva para `mcus/esp32`:
//! - `Observado`: embrulha o `Controller` do esp32sim (implementa `HciController`) e anota o que
//!   o firmware anuncia e se está varrendo, lendo a fila `to_peer` do `Link` sem tirar nada
//!   (o par virtual do esp32sim continua recebendo tudo);
//! - `ponte`: para cada dispositivo que varre, pede ao `Ar` os relatos e entrega ao controlador
//!   como `Nearby` (`Session::set_nearby`), que vira "LE Advertising Report" para o firmware.
//!
//! Aqui o "firmware" são comandos HCI escritos à mão (os mesmos que o Bluedroid/NimBLE enviam).

use esp_soc::ble::peer::{Nearby, Session};
use esp_soc::ble::{Controller, HciController, Link, LinkEvent};
use radio::ble::{endereco_virtual, AnuncioBle};
use radio::{Ar, IdRadio};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default, Debug)]
struct EstadoHci {
    /// Dados de anúncio e resposta à varredura, enquanto anuncia.
    anuncio: Option<(Vec<u8>, Vec<u8>)>,
    /// `Some(ativa)` enquanto varre.
    varredura: Option<bool>,
}

struct Observado {
    dentro: Controller,
    link: Link,
    estado: Rc<RefCell<EstadoHci>>,
}

impl Observado {
    fn observar(&self) {
        let mut st = self.estado.borrow_mut();
        for ev in self.link.borrow().to_peer.iter() {
            match ev {
                LinkEvent::Advertising(a, r) => st.anuncio = Some((a.clone(), r.clone())),
                LinkEvent::AdvertisingStopped => st.anuncio = None,
                LinkEvent::Scan(ativa) => st.varredura = Some(*ativa),
                LinkEvent::ScanStopped => st.varredura = None,
                LinkEvent::Reset => *st = EstadoHci::default(),
                _ => {}
            }
        }
    }
}

impl HciController for Observado {
    fn send_h4(&mut self, packet: &[u8]) {
        self.dentro.send_h4(packet);
        self.observar();
    }
    fn poll_h4(&mut self) -> Option<Vec<u8>> {
        self.dentro.poll_h4()
    }
    fn reset(&mut self) {
        self.dentro.reset();
        *self.estado.borrow_mut() = EstadoHci::default();
    }
    fn advance_to(&mut self, cycles: u64) {
        self.dentro.advance_to(cycles);
        self.observar();
    }
    fn next_deadline(&self) -> Option<u64> {
        self.dentro.next_deadline()
    }
}

struct Dispositivo {
    id: IdRadio,
    sessao: Session,
    estado: Rc<RefCell<EstadoHci>>,
}

fn dispositivo(ar: &mut Ar, nome: &str, x: f64, y: f64) -> Dispositivo {
    let link = Link::default();
    let estado = Rc::new(RefCell::new(EstadoHci::default()));
    let ctl = Observado {
        dentro: Controller::new(link.clone()),
        link: link.clone(),
        estado: estado.clone(),
    };
    Dispositivo {
        id: ar.adicionar(nome, x, y),
        sessao: Session::new(Box::new(ctl), link),
        estado,
    }
}

/// O ar decide quem ouve quem; quem varre recebe os vizinhos como `Nearby`.
fn ponte(ar: &mut Ar, ds: &mut [Dispositivo]) {
    let anuncios: Vec<AnuncioBle> = ds
        .iter()
        .filter_map(|d| {
            d.estado
                .borrow()
                .anuncio
                .clone()
                .map(|(dados, resposta)| AnuncioBle {
                    emissor: d.id,
                    endereco: endereco_virtual(d.id),
                    dados,
                    resposta,
                    potencia_dbm: 0.0,
                })
        })
        .collect();
    for d in ds.iter_mut() {
        let ativa = d.estado.borrow().varredura;
        let lista = match ativa {
            Some(ativa) => ar
                .ble_relatos(d.id, &anuncios, ativa)
                .into_iter()
                .map(|r| Nearby {
                    addr: r.endereco,
                    addr_type: 1, // aleatório
                    rssi: r.rssi_dbm,
                    adv: r.dados,
                    scan_response: r.resposta,
                })
                .collect(),
            None => vec![],
        };
        d.sessao.set_nearby(lista);
    }
}

fn hci(s: &mut Session, op: u16, params: &[u8]) {
    let mut p = vec![1, op as u8, (op >> 8) as u8, params.len() as u8];
    p.extend_from_slice(params);
    s.send(&p);
}

fn com_tamanho(dados: &[u8]) -> Vec<u8> {
    let mut v = vec![dados.len() as u8];
    v.extend_from_slice(dados);
    v.resize(32, 0);
    v
}

/// Relatos (tipo, endereço, dados, rssi) que o controlador entregou ao firmware.
fn relatos(s: &mut Session) -> Vec<(u8, [u8; 6], Vec<u8>, i8)> {
    let mut v = vec![];
    while let Some(p) = s.pop_packet() {
        // [4, 0x3e, len, 2 (Advertising Report), 1, tipo, tipo_end, end(6), n, dados, rssi]
        if p.len() > 13 && p[0] == 4 && p[1] == 0x3e && p[3] == 2 {
            let n = p[13] as usize;
            let addr: [u8; 6] = p[7..13].try_into().unwrap();
            v.push((p[5], addr, p[14..14 + n].to_vec(), p[14 + n] as i8));
        }
    }
    v
}

const SET_ADV_DATA: u16 = 0x2008;
const SET_SCAN_RSP: u16 = 0x2009;
const SET_ADV_ENABLE: u16 = 0x200A;
const SET_SCAN_PARAMS: u16 = 0x200B;
const SET_SCAN_ENABLE: u16 = 0x200C;

#[test]
fn dois_esp32_virtuais_se_enxergam_pelo_ar() {
    let mut ar = Ar::default();
    // dois cartões vizinhos no Mapa: 210 unidades = 21 m
    let mut ds = vec![
        dispositivo(&mut ar, "sensor", 180.0, 140.0),
        dispositivo(&mut ar, "central", 390.0, 140.0),
    ];
    let nome = b"\x02\x01\x06\x07\x09Sensor";
    let resposta = b"\x03\x03\x1a\x18";

    // "sensor" anuncia
    hci(&mut ds[0].sessao, SET_ADV_DATA, &com_tamanho(nome));
    hci(&mut ds[0].sessao, SET_SCAN_RSP, &com_tamanho(resposta));
    hci(&mut ds[0].sessao, SET_ADV_ENABLE, &[1]);
    relatos(&mut ds[0].sessao); // descarta os Command Complete
    assert_eq!(
        ds[0].estado.borrow().anuncio,
        Some((nome.to_vec(), resposta.to_vec()))
    );

    // "central" varre (ativa)
    hci(
        &mut ds[1].sessao,
        SET_SCAN_PARAMS,
        &[1, 0x10, 0, 0x10, 0, 0, 0],
    );
    hci(&mut ds[1].sessao, SET_SCAN_ENABLE, &[1, 0]);
    assert_eq!(ds[1].estado.borrow().varredura, Some(true));
    ponte(&mut ar, &mut ds);

    let r = relatos(&mut ds[1].sessao);
    let end = endereco_virtual(ds[0].id);
    let do_sensor: Vec<_> = r.iter().filter(|x| x.1 == end).collect();
    assert_eq!(do_sensor.len(), 2, "ADV_SCAN_IND + SCAN_RSP: {r:?}");
    assert_eq!((do_sensor[0].0, &do_sensor[0].2[..]), (2, &nome[..]));
    assert_eq!((do_sensor[1].0, &do_sensor[1].2[..]), (4, &resposta[..]));
    // 2402 MHz a 21 m, n = 3: 40,1 + 39,7 = 79,7 dB
    assert_eq!(do_sensor[0].3, -80);
    // o par virtual do próprio esp32sim continua lá
    assert!(r.iter().any(|x| x.1 != end));

    // longe demais: some da varredura
    ar.mover(ds[0].id, 180.0, 50_000.0);
    ponte(&mut ar, &mut ds);
    let r = relatos(&mut ds[1].sessao);
    assert!(r.iter().all(|x| x.1 != end), "{r:?}");

    // de volta perto, mas o sensor parou de anunciar
    ar.mover(ds[0].id, 180.0, 140.0);
    hci(&mut ds[0].sessao, SET_ADV_ENABLE, &[0]);
    assert!(ds[0].estado.borrow().anuncio.is_none());
    ponte(&mut ar, &mut ds);
    assert!(relatos(&mut ds[1].sessao).iter().all(|x| x.1 != end));
}
