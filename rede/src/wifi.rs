//! Quadros 802.11 de dados <-> Ethernet.
//!
//! O rádio emulado do ESP32 fala 802.11. A rede virtual fala Ethernet. Este módulo converte os
//! quadros de dados (estação -> AP e AP -> estação). Associação, autenticação e beacons ficam
//! com o AP virtual do esp32sim dentro do próprio chip; aqui só passa o que já é dado.

use crate::quadro::{montar_eth, Eth, Mac};

const LLC_SNAP: [u8; 6] = [0xaa, 0xaa, 0x03, 0, 0, 0];

/// Quadro de dados estação -> AP (ToDS) vira Ethernet. `None` se não for dado de ToDS.
pub fn dados_para_eth(q: &[u8]) -> Option<Vec<u8>> {
    if q.len() < 24 {
        return None;
    }
    let tipo = (q[0] >> 2) & 3;
    let subtipo = q[0] >> 4;
    let (to_ds, from_ds) = (q[1] & 1 != 0, q[1] & 2 != 0);
    if tipo != 2 || !to_ds || from_ds {
        return None;
    }
    let qos = subtipo & 8 != 0;
    let ordem = q[1] & 0x80 != 0;
    let cab = 24 + if qos { 2 } else { 0 } + if ordem && qos { 4 } else { 0 };
    let corpo = q.get(cab..)?;
    if corpo.len() < 8 || corpo[..6] != LLC_SNAP {
        return None;
    }
    let destino: Mac = q[16..22].try_into().ok()?;
    let origem: Mac = q[10..16].try_into().ok()?;
    let mut carga = Vec::with_capacity(corpo.len() - 6);
    carga.extend_from_slice(&corpo[6..8]); // ethertype
    carga.extend_from_slice(&corpo[8..]);
    // montar_eth quer o tipo separado.
    let tipo_eth = u16::from_be_bytes([carga[0], carga[1]]);
    Some(montar_eth(&destino, &origem, tipo_eth, &carga[2..]))
}

/// Ethernet vira quadro de dados AP -> estação (FromDS) com o BSSID dado.
pub fn eth_para_dados(eth: &[u8], bssid: &Mac, sequencia: u16) -> Option<Vec<u8>> {
    let e = Eth::ler(eth)?;
    let mut q = Vec::with_capacity(24 + 8 + e.carga.len());
    q.extend_from_slice(&[0x08, 0x02, 0, 0]);
    q.extend_from_slice(&e.destino);
    q.extend_from_slice(bssid);
    q.extend_from_slice(&e.origem);
    q.extend_from_slice(&(sequencia << 4).to_le_bytes());
    q.extend_from_slice(&LLC_SNAP);
    q.extend_from_slice(&e.tipo.to_be_bytes());
    q.extend_from_slice(e.carga);
    Some(q)
}

/// Ethernet vira quadro de dados estação -> AP (ToDS). Usado por quem emula o lado do dispositivo
/// (e nos testes).
pub fn eth_para_dados_to_ds(eth: &[u8], bssid: &Mac, sequencia: u16) -> Option<Vec<u8>> {
    let e = Eth::ler(eth)?;
    let mut q = Vec::with_capacity(24 + 8 + e.carga.len());
    q.extend_from_slice(&[0x08, 0x01, 0, 0]);
    q.extend_from_slice(bssid);
    q.extend_from_slice(&e.origem);
    q.extend_from_slice(&e.destino);
    q.extend_from_slice(&(sequencia << 4).to_le_bytes());
    q.extend_from_slice(&LLC_SNAP);
    q.extend_from_slice(&e.tipo.to_be_bytes());
    q.extend_from_slice(e.carga);
    Some(q)
}

/// Quadro AP -> estação (FromDS) vira Ethernet (o que o chip recebe no lado do dispositivo).
pub fn dados_from_ds_para_eth(q: &[u8]) -> Option<Vec<u8>> {
    if q.len() < 32 || (q[0] >> 2) & 3 != 2 || q[1] & 3 != 2 {
        return None;
    }
    let corpo = &q[24..];
    if corpo[..6] != LLC_SNAP {
        return None;
    }
    let destino: Mac = q[4..10].try_into().ok()?;
    let origem: Mac = q[16..22].try_into().ok()?;
    let tipo = u16::from_be_bytes([corpo[6], corpo[7]]);
    Some(montar_eth(&destino, &origem, tipo, &corpo[8..]))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::quadro::{quadro_udp, ETH_IPV4};
    use std::net::Ipv4Addr;

    #[test]
    fn eth_to_ds_e_de_volta_preserva_o_quadro() {
        let a = [2, 0, 0, 0, 0, 1];
        let b = [2, 0, 0, 0, 0, 2];
        let bssid = [2, 0x53, 0x49, 0x4d, 0, 2];
        let eth = quadro_udp(
            &b,
            &a,
            Ipv4Addr::new(10, 0, 2, 15),
            Ipv4Addr::new(10, 0, 2, 16),
            1,
            2,
            b"ola",
        );
        let w = eth_para_dados_to_ds(&eth, &bssid, 1).unwrap();
        assert_eq!(dados_para_eth(&w).unwrap(), eth);
        let w2 = eth_para_dados(&eth, &bssid, 2).unwrap();
        assert_eq!(dados_from_ds_para_eth(&w2).unwrap(), eth);
        assert_eq!(Eth::ler(&eth).unwrap().tipo, ETH_IPV4);
    }

    #[test]
    fn quadro_de_gerencia_nao_vira_ethernet() {
        let mut beacon = vec![0x80, 0];
        beacon.resize(40, 0);
        assert!(dados_para_eth(&beacon).is_none());
        assert!(dados_from_ds_para_eth(&beacon).is_none());
    }
}
