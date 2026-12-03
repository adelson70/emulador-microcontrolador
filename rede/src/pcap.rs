//! Captura dos quadros Ethernet da rede virtual no formato **pcap** clássico (o do libpcap/tcpdump,
//! que o Wireshark abre): cabeçalho global de 24 bytes, link-type 1 (Ethernet) e um registro por
//! quadro com o instante em microssegundos. Sem dependências.
//!
//! A captura fica desligada por padrão (guardar todo quadro custa memória). Ligada, guarda até
//! `limite` bytes de quadros; passando disso, os mais antigos saem e são contados.

use std::collections::VecDeque;

/// Tamanho máximo de um quadro gravado (o pcap guarda o resto como "cortado").
pub const SNAPLEN: u32 = 65_535;

/// Quadros capturados, com o instante (µs) de cada um.
#[derive(Debug, Default)]
pub struct Captura {
    quadros: VecDeque<(u64, Vec<u8>)>,
    bytes: usize,
    limite: usize,
    descartados: u64,
}

impl Captura {
    pub fn nova(limite_bytes: usize) -> Self {
        Captura {
            limite: limite_bytes.max(1),
            ..Default::default()
        }
    }

    pub fn anotar(&mut self, instante_us: u64, quadro: &[u8]) {
        let q = &quadro[..quadro.len().min(SNAPLEN as usize)];
        self.bytes += q.len();
        self.quadros.push_back((instante_us, q.to_vec()));
        while self.bytes > self.limite {
            let Some((_, velho)) = self.quadros.pop_front() else {
                break;
            };
            self.bytes -= velho.len();
            self.descartados += 1;
        }
    }

    /// Tira os quadros guardados (para juntar com os de outra rede).
    pub fn retirar(&mut self) -> Vec<(u64, Vec<u8>)> {
        self.bytes = 0;
        self.quadros.drain(..).collect()
    }

    pub fn quadros(&self) -> impl Iterator<Item = &(u64, Vec<u8>)> {
        self.quadros.iter()
    }

    pub fn len(&self) -> usize {
        self.quadros.len()
    }

    pub fn is_empty(&self) -> bool {
        self.quadros.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn descartados(&self) -> u64 {
        self.descartados
    }

    pub fn limpar(&mut self) {
        self.quadros.clear();
        self.bytes = 0;
        self.descartados = 0;
    }

    /// O arquivo `.pcap` com tudo o que está guardado.
    pub fn pcap(&self) -> Vec<u8> {
        pcap_de(self.quadros.iter().map(|(t, q)| (*t, q.as_slice())))
    }
}

/// Monta um `.pcap` (little-endian, microssegundos, Ethernet) a partir de `(instante_us, quadro)`.
pub fn pcap_de<'a>(quadros: impl IntoIterator<Item = (u64, &'a [u8])>) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes()); // magic (µs)
    v.extend_from_slice(&2u16.to_le_bytes()); // versão 2.4
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&0i32.to_le_bytes()); // fuso
    v.extend_from_slice(&0u32.to_le_bytes()); // precisão
    v.extend_from_slice(&SNAPLEN.to_le_bytes());
    v.extend_from_slice(&1u32.to_le_bytes()); // LINKTYPE_ETHERNET
    for (t, q) in quadros {
        let q = &q[..q.len().min(SNAPLEN as usize)];
        v.extend_from_slice(&((t / 1_000_000) as u32).to_le_bytes());
        v.extend_from_slice(&((t % 1_000_000) as u32).to_le_bytes());
        v.extend_from_slice(&(q.len() as u32).to_le_bytes());
        v.extend_from_slice(&(q.len() as u32).to_le_bytes());
        v.extend_from_slice(q);
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cabecalho_e_registros_do_pcap() {
        let mut c = Captura::nova(1 << 20);
        c.anotar(1_500_000, &[0xAA; 60]);
        c.anotar(2_000_001, &[0xBB; 42]);
        let p = c.pcap();
        assert_eq!(&p[..4], &[0xd4, 0xc3, 0xb2, 0xa1]);
        assert_eq!(u32::from_le_bytes(p[20..24].try_into().unwrap()), 1);
        // primeiro registro: 1 s + 500000 µs, 60 bytes
        assert_eq!(u32::from_le_bytes(p[24..28].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(p[28..32].try_into().unwrap()), 500_000);
        assert_eq!(u32::from_le_bytes(p[32..36].try_into().unwrap()), 60);
        assert_eq!(p.len(), 24 + 16 + 60 + 16 + 42);
    }

    #[test]
    fn limite_tira_os_mais_antigos() {
        let mut c = Captura::nova(100);
        for i in 0..5 {
            c.anotar(i, &[i as u8; 40]);
        }
        assert_eq!(c.len(), 2);
        assert_eq!(c.descartados(), 3);
        assert_eq!(c.quadros().next().unwrap().0, 3);
    }
}
