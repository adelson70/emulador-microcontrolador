//! Anúncio e varredura BLE entre dispositivos do laboratório (L5).
//!
//! O esp32sim emula o controlador BLE no nível de pacote HCI, sem RF: quem varre recebe
//! "LE Advertising Report" que o lado de fora injeta (`esp_soc::ble::peer::Nearby` +
//! `Session::set_nearby`), e o que o firmware anuncia sai como `LinkEvent::Advertising`.
//! Este módulo decide, pela posição no Mapa, quem ouve o anúncio de quem e com que RSSI; a
//! ponte com o esp32sim fica no integrador (ver `testes/ble_esp32sim.rs` e
//! `docs/progresso/f4-radio.md`).
//!
//! Modelo: fotografia (sem tempo). A cada chamada, cada anunciante ao alcance entra no
//! relatório do ouvinte, salvo perda sorteada. Não modela intervalo de anúncio, os três
//! canais nem colisão entre anúncios.

use crate::ar::{Ar, IdRadio};
use crate::canal::Canal;

/// O que um dispositivo anuncia.
#[derive(Clone, Debug, PartialEq)]
pub struct AnuncioBle {
    pub emissor: IdRadio,
    /// Endereço na ordem do HCI (byte menos significativo primeiro).
    pub endereco: [u8; 6],
    /// Dados de anúncio (até 31 bytes).
    pub dados: Vec<u8>,
    /// Resposta à varredura ativa (até 31 bytes).
    pub resposta: Vec<u8>,
    pub potencia_dbm: f64,
}

/// O que um ouvinte recebe de um anunciante.
#[derive(Clone, Debug, PartialEq)]
pub struct RelatoBle {
    pub emissor: IdRadio,
    pub endereco: [u8; 6],
    pub dados: Vec<u8>,
    /// Vazio em varredura passiva.
    pub resposta: Vec<u8>,
    pub rssi_dbm: i8,
}

/// Endereço aleatório estático (dois bits mais altos = 11) derivado do id, na ordem do HCI.
/// Não coincide com os do esp32sim (convidado `02:53:49:00:00:01`, par virtual `…:02`).
pub fn endereco_virtual(id: IdRadio) -> [u8; 6] {
    let b = id.0.to_le_bytes();
    [b[0], b[1], b[2], b[3], 0x4D, 0xC0 | 0x2A]
}

impl Ar {
    /// Relatórios de varredura de `ouvinte` (ativa = com resposta à varredura).
    pub fn ble_relatos(
        &mut self,
        ouvinte: IdRadio,
        anuncios: &[AnuncioBle],
        ativa: bool,
    ) -> Vec<RelatoBle> {
        let canal = Canal::ble_anuncio(37);
        let sens = canal.sensibilidade_dbm();
        let mut v = vec![];
        for a in anuncios {
            if a.emissor == ouvinte || self.nome(a.emissor).is_none() {
                continue;
            }
            let rssi = self.rssi_dbm(a.emissor, ouvinte, &canal, a.potencia_dbm);
            if rssi < sens || !self.sorteio_passa(a.emissor, ouvinte) {
                continue;
            }
            v.push(RelatoBle {
                emissor: a.emissor,
                endereco: a.endereco,
                dados: a.dados.clone(),
                resposta: if ativa { a.resposta.clone() } else { vec![] },
                rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8,
            });
        }
        v
    }
}
