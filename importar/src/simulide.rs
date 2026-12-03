//! SimulIDE (`.sim1` / `.simu`): XML com um elemento por componente (`itemtype`, `CircId` ou
//! `uid`, atributos) e elementos `Connector` (`startpinid`, `endpinid`). Só o **formato** é lido;
//! nenhum código do SimulIDE é usado.
//!
//! Limites desta versão (D19):
//! - Placa: Arduino Uno/Nano/Mega (ou ATmega328P/2560 soltos) viram `arduino-uno`/`arduino-mega`,
//!   com os pinos pelo nome (`D13`, `A0`, `PB5`); ESP32 vira DevKit V1. Sem placa conhecida (o
//!   SimulIDE não tem ESP32), o circuito entra num ESP32 vazio; PIC e outros MCUs são listados em
//!   `nao_importadas`/`avisos`.
//! - Pinos são lidos pelo nome (`lPin`, `rPin`, `sPin`…); o que não for reconhecido recebe o
//!   próximo pino livre da peça, na ordem em que aparece, com aviso.
//! - Sem arquivo real do SimulIDE à mão, os testes usam arquivos escritos pelo projeto.

use crate::construtor::{avisar, criar_peca, criar_placa, ligar};
use crate::wokwi::{cor_led, numero_json, ohms};
use crate::{PecaImportada, Relatorio};
use laboratorio::Laboratorio;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

struct Item {
    id: String,
    tipo: String,
    attrs: HashMap<String, String>,
}

struct Tipo {
    nosso: &'static str,
    /// (nomes do pino no SimulIDE em minúsculas, pino nosso). Ordem = ordem do fallback.
    pinos: &'static [(&'static [&'static str], &'static str)],
}

fn tipo_de(t: &str) -> Option<Tipo> {
    let b = t.to_lowercase();
    Some(if b == "resistor" {
        Tipo {
            nosso: "resistor",
            pinos: &[(&["lpin"], "1"), (&["rpin"], "2")],
        }
    } else if b == "led" || b == "ledsmd" {
        Tipo {
            nosso: "led",
            pinos: &[
                (&["lpin", "apin", "anode"], "A"),
                (&["rpin", "kpin", "cathode"], "K"),
            ],
        }
    } else if b.contains("push") || b == "switch" {
        Tipo {
            nosso: "botao",
            pinos: &[(&["lpin", "pin0"], "1"), (&["rpin", "pin1"], "2")],
        }
    } else if b.contains("pot") && !b.contains("dpot") {
        Tipo {
            nosso: "potenciometro",
            pinos: &[
                (&["lpin"], "GND"),
                (&["spin", "wiper", "pin2"], "SIG"),
                (&["rpin"], "VCC"),
            ],
        }
    } else if b.contains("buzzer") {
        Tipo {
            nosso: "buzzer",
            pinos: &[(&["lpin", "pin0"], "+"), (&["rpin", "pin1"], "-")],
        }
    } else if b.contains("ldr") || b.contains("photo") {
        Tipo {
            nosso: "ldr",
            pinos: &[(&["lpin"], "1"), (&["rpin"], "2")],
        }
    } else {
        return None;
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Termo {
    Placa(&'static str),
    Peca(String, &'static str),
}

fn attr<'a>(i: &'a Item, k: &str) -> Option<&'a str> {
    i.attrs
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(k))
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.trim().is_empty())
}

fn propriedades(i: &Item, nosso: &str, avisos: &mut Vec<String>) -> Map<String, Value> {
    let mut p = Map::new();
    match nosso {
        "resistor" => {
            if let Some(r) = attr(i, "Resistance") {
                let mult = match attr(i, "Unit").map(|u| u.trim().chars().next()) {
                    Some(Some('k' | 'K')) => 1e3,
                    Some(Some('M')) => 1e6,
                    _ => 1.0,
                };
                match ohms(r) {
                    // "4.7k" já traz o multiplicador; o Unit só vale para número puro.
                    Some(v) if r.trim().parse::<f64>().is_ok() => {
                        p.insert("ohms".into(), numero_json(v * mult));
                    }
                    Some(v) => {
                        p.insert("ohms".into(), numero_json(v));
                    }
                    None => avisar(
                        avisos,
                        format!(
                            "{}: valor '{r}' do resistor não entendido; ficou 220 Ω",
                            i.id
                        ),
                    ),
                }
            }
        }
        "led" => {
            if let Some(c) = attr(i, "Color") {
                match cor_led(c) {
                    Some(x) => {
                        p.insert("cor".into(), json!(x));
                    }
                    None => avisar(
                        avisos,
                        format!(
                            "{}: cor '{c}' do LED não existe no catálogo; ficou vermelho",
                            i.id
                        ),
                    ),
                }
            }
        }
        _ => {}
    }
    p
}

/// Placa do catálogo para um item do SimulIDE: `(tipo, aviso)`. Olha o `itemtype`, o id e os
/// atributos (o modelo do Arduino/MCU pode vir em qualquer um).
fn placa_simulide(it: &Item) -> Option<(&'static str, Option<String>)> {
    let tipo = it.tipo.to_lowercase();
    let tudo = std::iter::once(it.tipo.as_str())
        .chain(std::iter::once(it.id.as_str()))
        .chain(it.attrs.values().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if tipo.contains("esp32") {
        return Some(("esp32-devkit-v1", None));
    }
    let avr = tipo.contains("arduino") || tipo.contains("mcu") || tipo.contains("avr");
    if !avr {
        return None;
    }
    if tudo.contains("mega") && !tudo.contains("mega328") && !tudo.contains("mega168") {
        if tudo.contains("2560") || tudo.contains("arduino") {
            return Some(("arduino-mega", None));
        }
        return None;
    }
    if tudo.contains("leonardo") || tudo.contains("32u4") {
        return None;
    }
    if tudo.contains("nano") {
        return Some((
            "arduino-uno",
            Some(format!(
                "{}: Arduino Nano importado como Arduino Uno (mesmo ATmega328P; A6/A7 não existem no Uno)",
                it.id
            )),
        ));
    }
    if tipo.contains("arduino") || tudo.contains("328") {
        return Some(("arduino-uno", None));
    }
    None
}

fn eh_mcu(t: &str) -> bool {
    let b = t.to_lowercase();
    ["mcu", "arduino", "avr", "pic", "esp32", "stm", "rp2040"]
        .iter()
        .any(|p| b.contains(p))
}

fn raiz(pai: &mut [usize], x: usize) -> usize {
    let mut r = x;
    while pai[r] != r {
        r = pai[r];
    }
    let mut c = x;
    while pai[c] != r {
        let n = pai[c];
        pai[c] = r;
        c = n;
    }
    r
}

pub fn importar(lab: &mut Laboratorio, xml: &str, nome: Option<&str>) -> Result<Relatorio, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|e| format!("o arquivo do SimulIDE não é um XML válido: {e}"))?;
    let mut itens: Vec<Item> = vec![];
    let mut conectores: Vec<(String, String)> = vec![];
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(tipo) = n.attribute("itemtype") else {
            continue;
        };
        let attrs: HashMap<String, String> = n
            .attributes()
            .map(|a| (a.name().to_string(), a.value().to_string()))
            .collect();
        if tipo.eq_ignore_ascii_case("connector") {
            if let (Some(a), Some(b)) = (n.attribute("startpinid"), n.attribute("endpinid")) {
                conectores.push((a.to_string(), b.to_string()));
            }
            continue;
        }
        let id = ["CircId", "uid", "label"]
            .iter()
            .find_map(|k| n.attribute(*k))
            .unwrap_or(tipo)
            .to_string();
        itens.push(Item {
            id,
            tipo: tipo.to_string(),
            attrs,
        });
    }
    if itens.is_empty() && conectores.is_empty() {
        return Err("não é um circuito do SimulIDE: nenhum elemento com 'itemtype'".into());
    }

    let mut avisos = vec![];
    let mut nao_importadas = vec![];
    let mut ignoradas: HashMap<String, String> = HashMap::new();
    // Classificação de cada item.
    enum Papel {
        Peca(Tipo),
        Terra,
        Fonte(&'static str),
        No,
        Placa,
        Ignorada,
    }
    let mut papeis: Vec<(usize, Papel)> = vec![];
    let mut tem_placa = false;
    let mut tipo_placa = "esp32-devkit-v1";
    for (i, it) in itens.iter().enumerate() {
        let b = it.tipo.to_lowercase();
        let papel = if b == "ground" {
            Papel::Terra
        } else if b == "node" {
            Papel::No
        } else if b.contains("volt") || b == "battery" {
            match attr(it, "Voltage").and_then(|v| v.trim().parse::<f64>().ok()) {
                Some(v) if (v - 3.3).abs() < 0.3 => Papel::Fonte("3V3"),
                Some(v) if (v - 5.0).abs() < 0.6 => Papel::Fonte("VIN"),
                _ => {
                    nao_importadas.push(format!("{} ({})", it.id, it.tipo));
                    ignoradas.insert(
                        it.id.clone(),
                        "fonte com tensão diferente de 3,3 V e 5 V".into(),
                    );
                    Papel::Ignorada
                }
            }
        } else if let Some((tipo, aviso)) = placa_simulide(it) {
            if tem_placa {
                nao_importadas.push(format!("{} ({}, segunda placa)", it.id, it.tipo));
                ignoradas.insert(
                    it.id.clone(),
                    "só a primeira placa vira o microcontrolador importado".into(),
                );
                Papel::Ignorada
            } else {
                tem_placa = true;
                tipo_placa = tipo;
                if let Some(a) = aviso {
                    avisar(&mut avisos, a);
                }
                Papel::Placa
            }
        } else if let Some(t) = tipo_de(&it.tipo) {
            Papel::Peca(t)
        } else {
            let motivo = if eh_mcu(&it.tipo) {
                "microcontrolador do SimulIDE (AVR/PIC/outro) ainda não existe no catálogo"
            } else {
                "peça sem equivalente no catálogo"
            };
            nao_importadas.push(format!("{} ({})", it.id, it.tipo));
            ignoradas.insert(it.id.clone(), motivo.into());
            Papel::Ignorada
        };
        papeis.push((i, papel));
    }

    // Dono de um pino: o maior CircId que é prefixo de "<id>-<pino>".
    let dono = |pino: &str| -> Option<(usize, String)> {
        itens
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                pino.strip_prefix(it.id.as_str())
                    .is_some_and(|r| r.starts_with('-'))
            })
            .max_by_key(|(_, it)| it.id.len())
            .map(|(i, it)| (i, pino[it.id.len() + 1..].to_string()))
    };

    // União dos pinos ligados por conectores; nó, terra e fonte viram um ponto só por item.
    let mut chaves: Vec<String> = vec![];
    let mut indice: HashMap<String, usize> = HashMap::new();
    let mut chave_de = |s: &str, chaves: &mut Vec<String>| -> usize {
        *indice.entry(s.to_string()).or_insert_with(|| {
            chaves.push(s.to_string());
            chaves.len() - 1
        })
    };
    let mut arestas = vec![];
    let normaliza = |pino: &str| -> String {
        match dono(pino) {
            Some((i, _)) => match papeis[i].1 {
                // Nó, terra e fonte são um ponto só; os pinos da placa ficam separados.
                Papel::No | Papel::Terra | Papel::Fonte(_) => {
                    format!("item:{}", itens[i].id)
                }
                _ => pino.to_string(),
            },
            None => pino.to_string(),
        }
    };
    for (a, b) in &conectores {
        let ia = chave_de(&normaliza(a), &mut chaves);
        let ib = chave_de(&normaliza(b), &mut chaves);
        arestas.push((ia, ib));
    }
    let mut pai: Vec<usize> = (0..chaves.len()).collect();
    for (a, b) in arestas {
        let (ra, rb) = (raiz(&mut pai, a), raiz(&mut pai, b));
        pai[ra] = rb;
    }

    // Cria a placa e as peças.
    let disp = criar_placa(lab, tipo_placa, nome)?;
    let placa = laboratorio::catalogo::placa_de(tipo_placa);
    let nome_placa =
        laboratorio::catalogo::tipo_dispositivo(tipo_placa).map_or(tipo_placa, |t| t.nome);
    if !tem_placa {
        avisar(
            &mut avisos,
            "sem placa conhecida no circuito (Arduino Uno/Nano/Mega ou ATmega328P/2560; o SimulIDE não tem ESP32): foi para um ESP32 DevKit V1 vazio; ligue os fios dele aos pinos que quiser".into(),
        );
    }
    let mut ids: HashMap<usize, String> = HashMap::new();
    let mut pecas = vec![];
    for (i, papel) in &papeis {
        let Papel::Peca(t) = papel else { continue };
        let it = &itens[*i];
        let p = propriedades(it, t.nosso, &mut avisos);
        let (id, _) = criar_peca(
            lab,
            &disp,
            t.nosso,
            &p,
            None,
            0,
            &format!("{} ({})", it.id, it.tipo),
            &mut avisos,
        )?;
        ids.insert(*i, id.clone());
        pecas.push(PecaImportada {
            origem: format!("{} ({})", it.id, it.tipo),
            ids: vec![id],
        });
    }

    // Termo de cada pino (com fallback pela ordem de aparição).
    let mut usados: HashMap<usize, Vec<&'static str>> = HashMap::new();
    let mut resolvido: HashMap<String, Option<Termo>> = HashMap::new();
    let mut resolve = |chave: &str, avisos: &mut Vec<String>| -> Option<Termo> {
        if let Some(r) = resolvido.get(chave) {
            return r.clone();
        }
        let r = (|| {
            if let Some(id) = chave.strip_prefix("item:") {
                let i = itens.iter().position(|x| x.id == id)?;
                return match &papeis[i].1 {
                    Papel::Terra => Some(Termo::Placa("GND")),
                    Papel::Fonte(p) => Some(Termo::Placa(p)),
                    _ => None,
                };
            }
            let Some((i, nome_pino)) = dono(chave) else {
                avisar(
                    avisos,
                    format!("pino '{chave}' não pertence a nenhum componente; ignorado"),
                );
                return None;
            };
            let it = &itens[i];
            match &papeis[i].1 {
                Papel::Peca(t) => {
                    let bx = nome_pino.to_lowercase();
                    let por_nome = t.pinos.iter().find(|(ns, _)| ns.contains(&bx.as_str()));
                    let nosso = match por_nome {
                        Some((_, n)) => *n,
                        None => {
                            let u = usados.entry(i).or_default();
                            match t.pinos.iter().map(|(_, n)| *n).find(|n| !u.contains(n)) {
                                Some(n) => {
                                    avisar(avisos, format!("{}: pino '{nome_pino}' não reconhecido; assumido {n} pela ordem", it.id));
                                    n
                                }
                                None => {
                                    avisar(
                                        avisos,
                                        format!("{}: pino '{nome_pino}' sobra; ignorado", it.id),
                                    );
                                    return None;
                                }
                            }
                        }
                    };
                    usados.entry(i).or_default().push(nosso);
                    Some(Termo::Peca(ids.get(&i)?.clone(), nosso))
                }
                Papel::Placa => match placa.and_then(|p| p.normalizar(&nome_pino)) {
                    Some(p) => Some(Termo::Placa(p)),
                    None => {
                        avisar(avisos, format!("o {nome_placa} não tem o pino '{nome_pino}' ({chave}); ligação ignorada"));
                        None
                    }
                },
                Papel::Ignorada => {
                    let m = ignoradas.get(&it.id).cloned().unwrap_or_default();
                    avisar(avisos, format!("ligações de {} ignoradas ({m})", it.id));
                    None
                }
                _ => None,
            }
        })();
        resolvido.insert(chave.to_string(), r.clone());
        r
    };

    // Uma rede = um conjunto de termos ligados entre si; fios do primeiro para os demais.
    let mut redes: BTreeMap<usize, Vec<Termo>> = BTreeMap::new();
    for (k, chave) in chaves.iter().enumerate() {
        let r = raiz(&mut pai, k);
        if let Some(t) = resolve(chave, &mut avisos) {
            let v = redes.entry(r).or_default();
            if !v.contains(&t) {
                v.push(t);
            }
        }
    }
    let texto = |t: &Termo| match t {
        Termo::Placa(p) => format!("placa:{p}"),
        Termo::Peca(id, p) => format!("{id}:{p}"),
    };
    let mut n_fios = 0;
    for (_, mut termos) in redes {
        termos.sort();
        for outro in termos.iter().skip(1) {
            if ligar(
                lab,
                &disp,
                &texto(&termos[0]),
                &texto(outro),
                None,
                &mut avisos,
            ) {
                n_fios += 1;
            }
        }
    }
    for (i, it) in itens.iter().enumerate() {
        if let Some(prog) = attr(it, "Program").or_else(|| attr(it, "Firmware")) {
            let texto = if matches!(papeis[i].1, Papel::Placa) {
                format!(
                    "{} aponta para o firmware '{prog}' (não importado: carregue o .hex com firmware_carregar ou compile o código no editor)",
                    it.id
                )
            } else {
                format!(
                    "{} aponta para o firmware '{prog}' (não importado: é de outro chip)",
                    it.id
                )
            };
            avisar(&mut avisos, texto);
        }
    }

    Ok(Relatorio {
        formato: "SimulIDE",
        dispositivo: disp,
        pecas,
        fios: n_fios,
        encaixes: 0,
        nao_importadas,
        avisos,
        codigo: vec![],
        bibliotecas: vec![],
        placa: None,
        framework: None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    const SIM: &str = r#"<circuit version="1.0.0">
<item itemtype="Resistor" CircId="Resistor-1" Resistance="2.2" Unit="kΩ" />
<item itemtype="Led" CircId="Led-2" Color="Green" />
<item itemtype="Ground" CircId="Ground-3" />
<item itemtype="Node" CircId="Node-4" />
<item itemtype="Arduino" CircId="Arduino-5" Program="blink.hex" />
<item itemtype="Oscilloscope" CircId="Osc-6" />
<item itemtype="Connector" uid="Connector-7" startpinid="Resistor-1-rPin" endpinid="Led-2-lPin" />
<item itemtype="Connector" uid="Connector-8" startpinid="Led-2-rPin" endpinid="Node-4-p1" />
<item itemtype="Connector" uid="Connector-9" startpinid="Node-4-p2" endpinid="Ground-3-pin" />
<item itemtype="Connector" uid="Connector-10" startpinid="Resistor-1-lPin" endpinid="Arduino-5-D13" />
</circuit>"#;

    #[test]
    fn converte_led_resistor_terra_e_no() {
        let mut lab = Laboratorio::novo("t");
        let r = importar(&mut lab, SIM, Some("pisca")).unwrap();
        assert_eq!(r.formato, "SimulIDE");
        assert_eq!(r.pecas.len(), 2);
        let res = lab.pecas.iter().find(|p| p.tipo == "resistor").unwrap();
        assert_eq!(res.propriedades["ohms"], 2200);
        let led = lab.pecas.iter().find(|p| p.tipo == "led").unwrap();
        assert_eq!(led.propriedades["cor"], "verde");
        let fios: Vec<_> = lab
            .fios
            .iter()
            .map(|f| (f.de.clone(), f.para.clone()))
            .collect();
        // resistor:2 ↔ led:A ; led:K ↔ GND (via nó e terra)
        assert!(
            fios.iter()
                .any(|(a, b)| (a == "led-1:A" && b == "resistor-1:2")
                    || (b == "led-1:A" && a == "resistor-1:2")),
            "{fios:?}"
        );
        assert!(
            fios.iter()
                .any(|(a, b)| (a == "led-1:K" && b == "placa:GND")
                    || (b == "led-1:K" && a == "placa:GND")),
            "{fios:?}"
        );
        // o Arduino vira arduino-uno e o D13 vai ao resistor
        assert_eq!(lab.dispositivo(&r.dispositivo).unwrap().tipo, "arduino-uno");
        assert!(
            fios.iter()
                .any(|(a, b)| (a == "placa:D13" && b == "resistor-1:1")
                    || (b == "placa:D13" && a == "resistor-1:1")),
            "{fios:?}"
        );
        assert_eq!(r.fios, 3);
        assert_eq!(r.nao_importadas.len(), 1, "{:?}", r.nao_importadas);
        assert!(r.nao_importadas[0].contains("Osc-6"));
        assert!(
            r.avisos
                .iter()
                .any(|a| a.contains("blink.hex") && a.contains("firmware_carregar")),
            "{:?}",
            r.avisos
        );
        assert!(!r.avisos.iter().any(|a| a.contains("não tem ESP32")));
    }

    #[test]
    fn mega_nano_e_atmega_solto() {
        let um = |item: &str, pino: &str| {
            let xml = format!(
                r#"<circuit><item itemtype="Resistor" CircId="R-1" />{item}
<item itemtype="Connector" startpinid="R-1-lPin" endpinid="{pino}" /></circuit>"#
            );
            let mut lab = Laboratorio::novo("t");
            let r = importar(&mut lab, &xml, None).unwrap();
            let tipo = lab.dispositivo(&r.dispositivo).unwrap().tipo.clone();
            let de = lab.fios.first().map(|f| format!("{} {}", f.de, f.para));
            (tipo, de, r.avisos)
        };
        let (t, f, _) = um(
            r#"<item itemtype="Arduino" CircId="Arduino-2" Board="Mega" />"#,
            "Arduino-2-D13",
        );
        assert_eq!(t, "arduino-mega");
        assert!(f.unwrap().contains("placa:D13"));
        let (t, _, avisos) = um(
            r#"<item itemtype="Arduino" CircId="Nano-2" />"#,
            "Nano-2-D2",
        );
        assert_eq!(t, "arduino-uno");
        assert!(avisos.iter().any(|a| a.contains("Nano")), "{avisos:?}");
        let (t, f, _) = um(
            r#"<item itemtype="MCU" CircId="mcu-2" name="atmega328" />"#,
            "mcu-2-PB5",
        );
        assert_eq!(t, "arduino-uno");
        assert!(f.unwrap().contains("placa:D13"));
        let (t, _, avisos) = um(
            r#"<item itemtype="MCU" CircId="pic-2" name="pic16f628" />"#,
            "pic-2-RB0",
        );
        assert_eq!(t, "esp32-devkit-v1");
        assert!(
            avisos.iter().any(|a| a.contains("não tem ESP32")),
            "{avisos:?}"
        );
    }

    #[test]
    fn xml_invalido_ou_sem_itens() {
        let mut lab = Laboratorio::novo("t");
        assert!(importar(&mut lab, "não é xml", None).is_err());
        assert!(importar(&mut lab, "<circuit/>", None).is_err());
        assert!(lab.dispositivos.is_empty());
    }
}
