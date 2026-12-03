//! Endereçamento da rede virtual: sub-rede por roteador, DHCP estável, MAC por dispositivo.

use crate::catalogo::tipo_dispositivo;
use crate::modelo::{Laboratorio, ModoRede};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Primeiro host entregue pelo DHCP (como no QEMU/esp32sim: .15 em diante).
pub const PRIMEIRO_HOST: u32 = 15;
/// Endereço do roteador na própria sub-rede.
pub const HOST_ROTEADOR: u32 = 2;

/// Recalcula sub-redes, IPs e MACs depois de qualquer mudança no Mapa.
pub fn atualizar(lab: &mut Laboratorio) {
    // 1. Sub-rede de cada roteador: 10.0.2, 10.0.3… na ordem em que foram criados.
    let mut terceiro = 2;
    for d in lab.dispositivos.iter_mut() {
        if d.tipo == "roteador-wifi" {
            let sub = format!("10.0.{terceiro}");
            d.rede.ip = Some(format!("{sub}.{HOST_ROTEADOR}"));
            d.rede.sub_rede = Some(sub);
            terceiro += 1;
        }
    }

    // 2. MAC estável por dispositivo que recebe IP (prefixo Espressif para ESP32).
    for (i, d) in lab.dispositivos.iter_mut().enumerate() {
        let recebe = tipo_dispositivo(&d.tipo)
            .map(|t| t.recebe_ip)
            .unwrap_or(false);
        if recebe && d.rede.mac.is_none() {
            let oui = if d.tipo.starts_with("esp32") {
                "24:0a:c4"
            } else {
                "02:00:00"
            };
            let n = i as u32 + 1;
            d.rede.mac = Some(format!(
                "{oui}:{:02x}:{:02x}:{:02x}",
                (n >> 16) & 0xff,
                (n >> 8) & 0xff,
                n & 0xff
            ));
        }
    }

    // 3. Vizinhança (switch é transparente; nuvens e roteadores param a busca).
    let mut viz: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in &lab.links {
        viz.entry(l.a.clone()).or_default().push(l.b.clone());
        viz.entry(l.b.clone()).or_default().push(l.a.clone());
    }
    let tipo_de: BTreeMap<String, String> = lab
        .dispositivos
        .iter()
        .map(|d| (d.id.clone(), d.tipo.clone()))
        .collect();
    let sub_de: BTreeMap<String, String> = lab
        .dispositivos
        .iter()
        .filter_map(|d| d.rede.sub_rede.clone().map(|s| (d.id.clone(), s)))
        .collect();

    let alcanca = |origem: &str| -> (Option<String>, bool) {
        // devolve (sub-rede do roteador alcançado, ligado à Rede do PC)
        let mut vistos = BTreeSet::new();
        let mut fila = VecDeque::from([origem.to_string()]);
        let mut roteador = None;
        let mut lan = false;
        while let Some(atual) = fila.pop_front() {
            if !vistos.insert(atual.clone()) {
                continue;
            }
            for v in viz.get(&atual).into_iter().flatten() {
                match tipo_de.get(v).map(String::as_str) {
                    Some("roteador-wifi") => {
                        if roteador.is_none() {
                            roteador = sub_de.get(v).cloned();
                        }
                    }
                    Some("switch") => fila.push_back(v.clone()),
                    Some("nuvem-rede-pc") if atual == origem => lan = true,
                    _ => {}
                }
            }
        }
        (roteador, lan)
    };

    // 4. DHCP: mantém o IP atual se ainda for da sub-rede certa; senão, o próximo livre.
    let mut usados: BTreeSet<String> = lab
        .dispositivos
        .iter()
        .filter(|d| d.rede.ip_fixo || d.tipo == "roteador-wifi")
        .filter_map(|d| d.rede.ip.clone())
        .collect();
    let ids: Vec<String> = lab.dispositivos.iter().map(|d| d.id.clone()).collect();
    for id in ids {
        let (tipo, fixo, ip_atual) = {
            let d = lab.dispositivo(&id).unwrap();
            (d.tipo.clone(), d.rede.ip_fixo, d.rede.ip.clone())
        };
        let recebe = tipo_dispositivo(&tipo)
            .map(|t| t.recebe_ip)
            .unwrap_or(false);
        if !recebe || fixo {
            continue;
        }
        let (sub, lan) = alcanca(&id);
        let novo = match sub {
            Some(sub) => {
                let ainda_vale = ip_atual
                    .as_ref()
                    .filter(|ip| ip.starts_with(&format!("{sub}.")) && !usados.contains(*ip))
                    .cloned();
                let ip = ainda_vale.unwrap_or_else(|| {
                    (PRIMEIRO_HOST..255)
                        .map(|h| format!("{sub}.{h}"))
                        .find(|ip| !usados.contains(ip))
                        .unwrap_or_else(|| format!("{sub}.254"))
                });
                usados.insert(ip.clone());
                Some(ip)
            }
            None => None,
        };
        let d = lab.dispositivo_mut(&id).unwrap();
        d.rede.ip = novo;
        if lan {
            d.rede.modo = ModoRede::Ponte;
        } else if d.rede.modo == ModoRede::Ponte {
            d.rede.modo = ModoRede::Nat;
        }
    }
}
