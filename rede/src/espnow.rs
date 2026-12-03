//! ESP-NOW entre dispositivos do mesmo laboratório.
//!
//! No ar de verdade o ESP-NOW é um quadro de ação 802.11 do fabricante (Espressif), sem AP e sem
//! IP. Aqui há duas camadas: `EspNow` (a entrega entre MACs, com as regras do `esp_now_send`) e
//! `quadro_80211`/`decodificar_80211` (o quadro como o rádio do ESP32 o veria), para quem liga o
//! rádio emulado.

use crate::quadro::{Mac, BROADCAST};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Maior carga do ESP-NOW v1.
pub const MAX_DADOS: usize = 250;
/// OUI da Espressif, usado no quadro de ação.
pub const OUI_ESPRESSIF: [u8; 3] = [0x18, 0xfe, 0x34];
/// Mensagens que cada caixa de entrada guarda.
const CAIXA_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroEspNow {
    /// O MAC de origem não está no laboratório.
    DispositivoDesconhecido,
    /// Carga vazia ou maior que 250 bytes.
    TamanhoInvalido,
    /// Unicast para um MAC que não foi adicionado como peer (ESP_ERR_ESPNOW_NOT_FOUND).
    SemPeer,
}

/// Uma mensagem recebida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemEspNow {
    pub origem: Mac,
    pub destino: Mac,
    pub dados: Vec<u8>,
    pub canal: u8,
    /// RSSI configurável (padrão -40 dBm, sinal forte e estável).
    pub rssi: i8,
    pub instante_us: u64,
}

#[derive(Default)]
struct Disp {
    canal: u8,
    peers: BTreeSet<Mac>,
    caixa: VecDeque<MensagemEspNow>,
    perdidas: u64,
}

/// Quem recebeu o quê.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entrega {
    pub entregue_a: Vec<Mac>,
}

impl Entrega {
    /// Para o callback de envio: sucesso se alguém recebeu (unicast: o peer deu ACK).
    pub fn ok(&self) -> bool {
        !self.entregue_a.is_empty()
    }
}

/// O "ar" do ESP-NOW do laboratório.
#[derive(Default)]
pub struct EspNow {
    dispositivos: BTreeMap<Mac, Disp>,
    pub rssi: i8,
}

impl EspNow {
    pub fn novo() -> Self {
        EspNow {
            dispositivos: BTreeMap::new(),
            rssi: -40,
        }
    }

    /// Põe o dispositivo no ar do ESP-NOW (canal 1 por padrão).
    pub fn registrar(&mut self, mac: Mac) {
        self.dispositivos.entry(mac).or_insert_with(|| Disp {
            canal: 1,
            ..Disp::default()
        });
    }

    pub fn remover(&mut self, mac: &Mac) {
        self.dispositivos.remove(mac);
    }

    /// Muda o canal Wi-Fi do dispositivo (`esp_wifi_set_channel`). Só falam no mesmo canal.
    pub fn definir_canal(&mut self, mac: &Mac, canal: u8) {
        if let Some(d) = self.dispositivos.get_mut(mac) {
            d.canal = canal;
        }
    }

    /// `esp_now_add_peer`.
    pub fn adicionar_peer(&mut self, origem: &Mac, peer: Mac) -> Result<(), ErroEspNow> {
        let d = self
            .dispositivos
            .get_mut(origem)
            .ok_or(ErroEspNow::DispositivoDesconhecido)?;
        d.peers.insert(peer);
        Ok(())
    }

    /// `esp_now_send`. Broadcast (`ff:ff:ff:ff:ff:ff`) vai a todos do mesmo canal; unicast exige peer.
    pub fn enviar(
        &mut self,
        origem: &Mac,
        destino: &Mac,
        dados: &[u8],
        instante_us: u64,
    ) -> Result<Entrega, ErroEspNow> {
        if dados.is_empty() || dados.len() > MAX_DADOS {
            return Err(ErroEspNow::TamanhoInvalido);
        }
        let o = self
            .dispositivos
            .get(origem)
            .ok_or(ErroEspNow::DispositivoDesconhecido)?;
        let broadcast = *destino == BROADCAST;
        if !broadcast && !o.peers.contains(destino) {
            return Err(ErroEspNow::SemPeer);
        }
        let canal = o.canal;
        let rssi = self.rssi;
        let alvos: Vec<Mac> = self
            .dispositivos
            .iter()
            .filter(|(m, d)| *m != origem && d.canal == canal && (broadcast || *m == destino))
            .map(|(m, _)| *m)
            .collect();
        let mut entrega = Entrega::default();
        for m in alvos {
            let d = self.dispositivos.get_mut(&m).expect("alvo existe");
            if d.caixa.len() >= CAIXA_MAX {
                d.perdidas += 1;
                continue;
            }
            d.caixa.push_back(MensagemEspNow {
                origem: *origem,
                destino: *destino,
                dados: dados.to_vec(),
                canal,
                rssi,
                instante_us,
            });
            entrega.entregue_a.push(m);
        }
        Ok(entrega)
    }

    /// Próxima mensagem da caixa do dispositivo (o callback `OnDataRecv`).
    pub fn receber(&mut self, mac: &Mac) -> Option<MensagemEspNow> {
        self.dispositivos.get_mut(mac)?.caixa.pop_front()
    }

    pub fn perdidas(&self, mac: &Mac) -> u64 {
        self.dispositivos.get(mac).map_or(0, |d| d.perdidas)
    }
}

/// Quadro de ação 802.11 do ESP-NOW (categoria 127, elemento de fabricante 0xDD, tipo 4).
pub fn quadro_80211(origem: &Mac, destino: &Mac, dados: &[u8], sequencia: u16) -> Vec<u8> {
    let mut q = Vec::with_capacity(24 + 7 + 9 + dados.len());
    q.extend_from_slice(&[0xd0, 0x00, 0, 0]);
    q.extend_from_slice(destino);
    q.extend_from_slice(origem);
    q.extend_from_slice(&BROADCAST); // BSSID: o ESP-NOW usa broadcast
    q.extend_from_slice(&(sequencia << 4).to_le_bytes());
    q.push(127); // categoria: específica do fabricante
    q.extend_from_slice(&OUI_ESPRESSIF);
    q.extend_from_slice(&[0x10, 0x20, 0x30, 0x40]); // valores aleatórios (fixos: reprodutível)
    q.push(0xdd);
    q.push((5 + dados.len()) as u8);
    q.extend_from_slice(&OUI_ESPRESSIF);
    q.extend_from_slice(&[0x04, 0x01]); // tipo ESP-NOW, versão 1
    q.extend_from_slice(dados);
    q
}

/// Lê um quadro 802.11 de ESP-NOW: `(origem, destino, dados)`.
pub fn decodificar_80211(q: &[u8]) -> Option<(Mac, Mac, Vec<u8>)> {
    if q.len() < 24 + 5 + 7 || q[0] != 0xd0 {
        return None;
    }
    if q[24] != 127 || q[25..28] != OUI_ESPRESSIF {
        return None;
    }
    let el = &q[32..];
    if el.len() < 7 || el[0] != 0xdd || el[2..5] != OUI_ESPRESSIF || el[5] != 0x04 {
        return None;
    }
    let tam = usize::from(el[1]);
    if tam < 5 || el.len() < 2 + tam {
        return None;
    }
    let dados = el[7..2 + tam].to_vec();
    Some((q[10..16].try_into().ok()?, q[4..10].try_into().ok()?, dados))
}

#[cfg(test)]
mod testes {
    use super::*;

    const A: Mac = [0x24, 0x0a, 0xc4, 0, 0, 1];
    const B: Mac = [0x24, 0x0a, 0xc4, 0, 0, 2];
    const C: Mac = [0x24, 0x0a, 0xc4, 0, 0, 3];

    fn ar() -> EspNow {
        let mut e = EspNow::novo();
        for m in [A, B, C] {
            e.registrar(m);
        }
        e
    }

    #[test]
    fn unicast_entre_macs_exige_peer() {
        let mut e = ar();
        assert_eq!(e.enviar(&A, &B, b"oi", 1), Err(ErroEspNow::SemPeer));
        e.adicionar_peer(&A, B).unwrap();
        let r = e.enviar(&A, &B, b"oi", 7).unwrap();
        assert_eq!(r.entregue_a, vec![B]);
        let m = e.receber(&B).unwrap();
        assert_eq!(
            (m.origem, m.dados.as_slice(), m.instante_us),
            (A, &b"oi"[..], 7)
        );
        assert!(e.receber(&C).is_none());
    }

    #[test]
    fn broadcast_chega_a_todos_do_canal_menos_ao_remetente() {
        let mut e = ar();
        e.definir_canal(&C, 6);
        let r = e.enviar(&A, &BROADCAST, b"x", 0).unwrap();
        assert_eq!(r.entregue_a, vec![B]);
        assert!(e.receber(&A).is_none());
        e.definir_canal(&C, 1);
        assert_eq!(
            e.enviar(&A, &BROADCAST, b"x", 0).unwrap().entregue_a,
            vec![B, C]
        );
    }

    #[test]
    fn tamanho_e_caixa_cheia() {
        let mut e = ar();
        assert_eq!(
            e.enviar(&A, &BROADCAST, &[], 0),
            Err(ErroEspNow::TamanhoInvalido)
        );
        assert_eq!(
            e.enviar(&A, &BROADCAST, &[0; 251], 0),
            Err(ErroEspNow::TamanhoInvalido)
        );
        assert!(e.enviar(&A, &BROADCAST, &[0; 250], 0).is_ok());
        for _ in 0..CAIXA_MAX + 2 {
            let _ = e.enviar(&A, &BROADCAST, b"x", 0);
        }
        assert!(e.perdidas(&B) > 0);
        assert_eq!(
            e.enviar(&[9; 6], &BROADCAST, b"x", 0),
            Err(ErroEspNow::DispositivoDesconhecido)
        );
    }

    #[test]
    fn quadro_80211_vai_e_volta() {
        let q = quadro_80211(&A, &B, b"hello", 3);
        assert_eq!(q[0], 0xd0);
        let (o, d, dados) = decodificar_80211(&q).unwrap();
        assert_eq!((o, d, dados.as_slice()), (A, B, &b"hello"[..]));
        assert!(decodificar_80211(&q[..20]).is_none());
    }
}
