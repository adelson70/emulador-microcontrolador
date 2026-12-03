//! Fritzing (`.fzz` = zip com o `.fz` em XML + os `.fzp` das peças de terceiros). Converte a
//! **vista protoboard**.
//!
//! Como lê o `.fz`:
//! - Cada `<instance>` tem `moduleIdRef`, `<title>`, `<property>` e, em
//!   `views/breadboardView/connectors`, a lista `connect` (outro `modelIndex` + `connectorId`).
//! - Fio = `WireModuleID`. Fios ligados um ao outro (pontos de dobra) formam uma rede só; a
//!   rede vira fios entre os pontos reais (peça, placa ou furo). A cor vem de `wireExtras`.
//! - Protoboard = módulo com "breadboard" no nome; conectores `pin<coluna><linha>` (`pin12E`).
//!   Perna de peça ligada direto a um furo vira **encaixe**; os furos A–E e F–J seguem a nossa
//!   protoboard. Trilhas de alimentação são `W`/`X` (topo) e `Y`/`Z` (base): a polaridade vem de
//!   para onde a trilha é ligada (GND → `-`, 3V3/VIN → `+`); sem pista, é assumida e avisada.
//!   Protoboard de mais de 30 colunas é deslocada como no Wokwi.
//! - Placa = peça cujo módulo/título cita "esp32" (S3/C3/C6 viram as DevKits deles, o resto a
//!   DevKit V1), "arduino" (Uno; Mega e Nano → Mega e Uno) ou "pico" (Raspberry Pi Pico). Os nomes
//!   dos pinos vêm do `.fzp` dentro do `.fzz` (`<connector id name>`); placa ligada na protoboard
//!   vira fios placa → furo (a nossa placa fica fora da protoboard). As placas do **núcleo** do
//!   Fritzing (o Arduino Uno da biblioteca, por exemplo) não levam o `.fzp` no `.fzz`: sem os
//!   nomes, as ligações da placa ficam de fora com aviso (a tabela de pinos do fritzing-parts é
//!   CC-BY-SA e não entra no projeto).
//! - Peças do núcleo (LED, resistor, botão, potenciômetro, LDR, buzzer) usam ids de conector
//!   fixos; as de terceiros (DHT22, HC-SR04, SSD1306, servo, relé, LED RGB) usam o nome do pino
//!   do `.fzp`.
//!
//! **Não verificado com `.fzz` real do Fritzing**: não há arquivo com licença livre à mão; os
//! ids de conector do núcleo (LED: `connector0` = cátodo, `connector1` = ânodo etc.) e a
//! polaridade das trilhas vêm do que se sabe do formato e estão marcados como suposição nos
//! avisos. Os testes usam `.fz` escritos pelo projeto.

use crate::construtor::{avisar, criar_peca, criar_placa, ligar};
use crate::wokwi::{cor_fio, cor_led, numero_json, ohms};
use crate::{PecaImportada, Relatorio};
use laboratorio::catalogo::{normalizar_pino_placa, COLUNAS_PROTOBOARD};
use laboratorio::Laboratorio;
use serde_json::{json, Map};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Peça ou fio lido da vista protoboard.
#[derive(Clone, Debug, PartialEq)]
pub struct Instancia {
    pub modulo: String,
    pub titulo: String,
}

/// Lista as instâncias do `.fz` (peças e fios).
pub fn inventario(fz: &str) -> Result<Vec<Instancia>, String> {
    let doc =
        roxmltree::Document::parse(fz).map_err(|e| format!("o .fz não é um XML válido: {e}"))?;
    let raiz = doc.root_element();
    if raiz.tag_name().name() != "module" {
        return Err("o XML não é um projeto do Fritzing (falta <module>)".into());
    }
    Ok(raiz
        .descendants()
        .filter(|n| n.has_tag_name("instance"))
        .map(|n| Instancia {
            modulo: n.attribute("moduleIdRef").unwrap_or("?").to_string(),
            titulo: n
                .children()
                .find(|c| c.has_tag_name("title"))
                .and_then(|t| t.text())
                .unwrap_or("")
                .trim()
                .to_string(),
        })
        .collect())
}

/// Instância com a vista protoboard.
struct Inst {
    indice: String,
    modulo: String,
    titulo: String,
    props: HashMap<String, String>,
    /// (meu conector, conector do outro, modelIndex do outro).
    ligacoes: Vec<(String, String, String)>,
    cor_fio: Option<String>,
}

fn ler_instancias(fz: &str) -> Result<Vec<Inst>, String> {
    let doc =
        roxmltree::Document::parse(fz).map_err(|e| format!("o .fz não é um XML válido: {e}"))?;
    let raiz = doc.root_element();
    if raiz.tag_name().name() != "module" {
        return Err("o XML não é um projeto do Fritzing (falta <module>)".into());
    }
    let mut v = vec![];
    for n in raiz.descendants().filter(|n| n.has_tag_name("instance")) {
        let Some(bb) = n
            .children()
            .find(|c| c.has_tag_name("views"))
            .and_then(|vs| vs.children().find(|c| c.has_tag_name("breadboardView")))
        else {
            continue;
        };
        let mut ligacoes = vec![];
        for c in bb
            .descendants()
            .filter(|c| c.has_tag_name("connector") && c.attribute("connectorId").is_some())
        {
            let meu = c.attribute("connectorId").unwrap_or_default();
            for k in c.descendants().filter(|k| k.has_tag_name("connect")) {
                if let (Some(oc), Some(oi)) =
                    (k.attribute("connectorId"), k.attribute("modelIndex"))
                {
                    ligacoes.push((meu.to_string(), oc.to_string(), oi.to_string()));
                }
            }
        }
        let props = n
            .children()
            .filter(|c| c.has_tag_name("property"))
            .filter_map(|p| {
                Some((
                    p.attribute("name")?.to_lowercase(),
                    p.attribute("value")?.to_string(),
                ))
            })
            .collect();
        v.push(Inst {
            indice: n.attribute("modelIndex").unwrap_or_default().to_string(),
            modulo: n.attribute("moduleIdRef").unwrap_or("?").to_string(),
            titulo: n
                .children()
                .find(|c| c.has_tag_name("title"))
                .and_then(|t| t.text())
                .unwrap_or("")
                .trim()
                .to_string(),
            props,
            ligacoes,
            cor_fio: bb
                .children()
                .find(|c| c.has_tag_name("wireExtras"))
                .and_then(|w| w.attribute("color"))
                .map(str::to_string),
        });
    }
    Ok(v)
}

/// `.fzp`: moduleId → (título, conector → nome).
type Fzps = HashMap<String, (String, HashMap<String, String>)>;

fn ler_fzps(fzps: &[String], avisos: &mut Vec<String>) -> Fzps {
    let mut m = Fzps::new();
    for x in fzps {
        let Ok(doc) = roxmltree::Document::parse(x) else {
            avisar(avisos, "um .fzp do .fzz não é XML válido; ignorado".into());
            continue;
        };
        let r = doc.root_element();
        let Some(id) = r.attribute("moduleId") else {
            continue;
        };
        let titulo = r
            .children()
            .find(|c| c.has_tag_name("title"))
            .and_then(|t| t.text())
            .unwrap_or("")
            .trim()
            .to_string();
        let conectores = r
            .descendants()
            .filter(|c| c.has_tag_name("connector"))
            .filter_map(|c| {
                Some((
                    c.attribute("id")?.to_string(),
                    c.attribute("name")?.to_string(),
                ))
            })
            .collect();
        m.insert(id.to_string(), (titulo, conectores));
    }
    m
}

struct TipoFz {
    nosso: &'static str,
    /// (conector do Fritzing, pino nosso) — peças do núcleo.
    fixos: &'static [(&'static str, &'static str)],
    /// (nomes do pino no `.fzp` normalizados, pino nosso) — peças de terceiros.
    nomes: &'static [(&'static [&'static str], &'static str)],
    aviso: Option<&'static str>,
}

fn tipo_fz(modulo: &str, titulo: &str) -> Option<TipoFz> {
    let m = modulo.to_lowercase();
    let c = format!("{m} {}", titulo.to_lowercase());
    let tem = |x: &str| c.contains(x);
    let tokens: Vec<&str> = c.split(|ch: char| !ch.is_alphanumeric()).collect();
    Some(if m.ends_with("ledmoduleid") && !tem("rgb") {
        TipoFz {
            nosso: "led",
            fixos: &[("connector0", "K"), ("connector1", "A")],
            nomes: &[],
            aviso: None,
        }
    } else if m.ends_with("resistormoduleid") {
        TipoFz {
            nosso: "resistor",
            fixos: &[("connector0", "1"), ("connector1", "2")],
            nomes: &[],
            aviso: None,
        }
    } else if tem("rgb") && tem("led") {
        TipoFz {
            nosso: "led-rgb",
            fixos: &[],
            nomes: &[
                (&["R", "RED"], "R"),
                (&["G", "GREEN"], "G"),
                (&["B", "BLUE"], "B"),
                (&["COM", "COMMON", "CATHODE", "ANODE", "GND", "VCC"], "COM"),
            ],
            aviso: None,
        }
    } else if tem("dht22") || tem("am2302") {
        TipoFz {
            nosso: "dht22",
            fixos: &[],
            nomes: &[
                (&["VCC", "VDD", "+", "5V", "3V3", "V+"], "VCC"),
                (&["SDA", "DATA", "OUT", "SIG", "SIGNAL", "DAT"], "SDA"),
                (&["NC"], "NC"),
                (&["GND", "-", "GROUND"], "GND"),
            ],
            aviso: None,
        }
    } else if tem("hc-sr04") || tem("hcsr04") || tem("hc_sr04") {
        TipoFz {
            nosso: "hc-sr04",
            fixos: &[],
            nomes: &[
                (&["VCC", "5V", "+"], "VCC"),
                (&["TRIG", "TRIGGER"], "TRIG"),
                (&["ECHO"], "ECHO"),
                (&["GND", "-"], "GND"),
            ],
            aviso: None,
        }
    } else if tem("ssd1306") || tem("oled") {
        TipoFz {
            nosso: "ssd1306",
            fixos: &[],
            nomes: &[
                (&["GND", "-"], "GND"),
                (&["VCC", "VDD", "3V3", "5V", "+"], "VCC"),
                (&["SCL", "SCK", "CLK"], "SCL"),
                (&["SDA", "DATA"], "SDA"),
            ],
            aviso: None,
        }
    } else if tem("servo") {
        TipoFz {
            nosso: "servo",
            fixos: &[],
            nomes: &[
                (&["GND", "-", "BROWN", "BLACK"], "GND"),
                (&["V+", "VCC", "+", "5V", "RED"], "V+"),
                (
                    &[
                        "PWM", "SIG", "SIGNAL", "CONTROL", "ORANGE", "YELLOW", "DATA",
                    ],
                    "PWM",
                ),
            ],
            aviso: None,
        }
    } else if tem("relay") {
        TipoFz {
            nosso: "rele",
            fixos: &[],
            nomes: &[
                (&["VCC", "+", "5V"], "VCC"),
                (&["GND", "-"], "GND"),
                (&["IN", "SIGNAL", "SIG", "S"], "IN"),
            ],
            aviso: None,
        }
    } else if tem("pushbutton") || tem("push button") || tem("push-button") || m.contains("button")
    {
        TipoFz {
            nosso: "botao",
            fixos: &[
                ("connector0", "1"),
                ("connector1", "1"),
                ("connector2", "2"),
                ("connector3", "2"),
            ],
            nomes: &[],
            aviso: Some("botão do Fritzing: pernas 0 e 1 tratadas como um lado e 2 e 3 como o outro (suposição)"),
        }
    } else if tem("potentiometer") {
        TipoFz {
            nosso: "potenciometro",
            fixos: &[("connector0", "GND"), ("connector1", "SIG"), ("connector2", "VCC")],
            nomes: &[],
            aviso: Some("potenciômetro do Fritzing: os extremos (GND e VCC) são intercambiáveis; confira a ordem"),
        }
    } else if tokens.contains(&"ldr")
        || tem("photocell")
        || tem("photoresistor")
        || tem("light dependent")
    {
        TipoFz {
            nosso: "ldr",
            fixos: &[("connector0", "1"), ("connector1", "2")],
            nomes: &[],
            aviso: None,
        }
    } else if tem("buzzer") || tem("piezo") {
        TipoFz {
            nosso: "buzzer",
            fixos: &[("connector0", "-"), ("connector1", "+")],
            nomes: &[],
            aviso: Some("buzzer do Fritzing: polaridade (connector0 = -, connector1 = +) é suposição; confira"),
        }
    } else {
        return None;
    })
}

fn norm(s: &str) -> String {
    s.to_uppercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '+' || *c == '-')
        .collect()
}

/// Nome do pino do ESP32 no `.fzp` → pino do nosso DevKit V1. Aceita `GPIO2`, `IO2`, `D2`,
/// `GPIO2/ADC12`, `3V3`, `VP`…
fn pino_esp(nome: &str) -> Option<&'static str> {
    let up = nome.trim().to_uppercase();
    for tok in up
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
    {
        if tok.starts_with("GND") {
            return Some(if tok == "GND2" { "GND2" } else { "GND" });
        }
        let t = match tok.strip_prefix("IO") {
            Some(r) if !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()) => format!("GPIO{r}"),
            _ => tok.to_string(),
        };
        if let Some(p) = normalizar_pino_placa(&t) {
            return Some(p);
        }
    }
    None
}

/// Placa do catálogo pelo módulo/título (já em minúsculas): `(tipo, aviso)`.
fn placa_fz(chave: &str) -> Option<(&'static str, Option<&'static str>)> {
    if chave.contains("esp32") {
        let junto: String = chave.chars().filter(|c| c.is_alphanumeric()).collect();
        let tipo = if junto.contains("esp32s3") {
            "esp32-s3-devkitc-1"
        } else if junto.contains("esp32c3") {
            "esp32-c3-devkitm-1"
        } else if junto.contains("esp32c6") {
            "esp32-c6-devkitc-1"
        } else {
            "esp32-devkit-v1"
        };
        return Some((tipo, None));
    }
    if chave.contains("arduino") {
        if chave.contains("shield") {
            return None;
        }
        if chave.contains("mega") {
            return Some(("arduino-mega", None));
        }
        if chave.contains("leonardo") || chave.contains("micro") || chave.contains("yun") {
            return None;
        }
        if chave.contains("nano") {
            return Some((
                "arduino-uno",
                Some("Arduino Nano importado como Arduino Uno (mesmo ATmega328P; A6/A7 não existem no Uno)"),
            ));
        }
        return Some(("arduino-uno", None));
    }
    if chave.contains("raspberry pi pico") || chave.contains("rp2040") || chave.contains("pico") {
        return Some(("raspberry-pi-pico", None));
    }
    None
}

/// Nome do pino no `.fzp` → pino da placa `tipo`. Tenta o nome inteiro e cada pedaço
/// (`D13/SCK` → `D13`).
fn pino_placa(tipo: &str, nome: &str) -> Option<&'static str> {
    if tipo == "esp32-devkit-v1" {
        return pino_esp(nome);
    }
    let placa = laboratorio::catalogo::placa_de(tipo)?;
    let inteiro = nome.trim().replace("3.3V", "3V3");
    placa.normalizar(&inteiro).or_else(|| {
        inteiro
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|t| !t.is_empty())
            .find_map(|t| placa.normalizar(t))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Bb {
    Terminal { coluna: u32, linha: char },
    Trilha { letra: char, n: u32 },
}

/// `pin12E`, `pin3W`.
fn ler_pino_bb(c: &str) -> Option<Bb> {
    let r = c
        .trim()
        .strip_prefix("pin")
        .or_else(|| c.trim().strip_prefix("Pin"))?;
    let ultima = r.chars().last()?;
    let letra = ultima.to_ascii_uppercase();
    // corta pelo tamanho do caractere: um nome de pino de arquivo pode terminar em multibyte
    let n: u32 = r[..r.len() - ultima.len_utf8()].parse().ok()?;
    match letra {
        'A'..='J' => Some(Bb::Terminal {
            coluna: n,
            linha: letra.to_ascii_lowercase(),
        }),
        'W'..='Z' => Some(Bb::Trilha { letra, n }),
        _ => None,
    }
}

enum Papel {
    Fio,
    Protoboard,
    Placa,
    Peca(TipoFz),
    Ignorada(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Ponto {
    Placa(&'static str),
    Peca(usize, &'static str),
    Bb(Bb),
}

enum Alvo {
    Fio(usize),
    Ponto(Ponto),
    Nada,
}

pub fn importar(
    lab: &mut Laboratorio,
    fz: &str,
    fzps: &[String],
    nome: Option<&str>,
) -> Result<Relatorio, String> {
    let insts = ler_instancias(fz)?;
    let mut avisos = vec![];
    let fzp = ler_fzps(fzps, &mut avisos);
    let por_indice: HashMap<&str, usize> = insts
        .iter()
        .enumerate()
        .map(|(i, x)| (x.indice.as_str(), i))
        .collect();

    // 1. Papel de cada instância.
    let mut nao_importadas = vec![];
    let mut papeis: Vec<Papel> = vec![];
    let (mut tem_placa, mut tem_bb) = (false, false);
    let mut tipo_placa = "esp32-devkit-v1";
    let mut placa_sem_fzp = false;
    let titulo_fzp = |i: &Inst| fzp.get(&i.modulo).map(|f| f.0.clone()).unwrap_or_default();
    for i in &insts {
        let rotulo = if i.titulo.is_empty() {
            i.modulo.clone()
        } else {
            format!("{} ({})", i.titulo, i.modulo)
        };
        let papel = if i.modulo == "WireModuleID" {
            Papel::Fio
        } else {
            let tf = titulo_fzp(i);
            let chave = format!("{} {} {tf}", i.modulo, i.titulo).to_lowercase();
            if chave.contains("breadboard") {
                if tem_bb {
                    nao_importadas.push(format!("{rotulo}, segunda protoboard"));
                    Papel::Ignorada("a bancada tem uma protoboard só".into())
                } else {
                    tem_bb = true;
                    Papel::Protoboard
                }
            } else if let Some((tipo, aviso)) = placa_fz(&chave) {
                if tem_placa {
                    nao_importadas.push(format!("{rotulo}, segunda placa"));
                    Papel::Ignorada("só a primeira placa vira o microcontrolador importado".into())
                } else {
                    tem_placa = true;
                    tipo_placa = tipo;
                    placa_sem_fzp = tf.is_empty();
                    if let Some(a) = aviso {
                        avisar(&mut avisos, format!("{}: {a}", i.titulo));
                    }
                    Papel::Placa
                }
            } else if let Some(t) = tipo_fz(&i.modulo, if tf.is_empty() { &i.titulo } else { &tf })
            {
                Papel::Peca(t)
            } else {
                nao_importadas.push(rotulo);
                Papel::Ignorada("peça sem equivalente no catálogo".into())
            }
        };
        papeis.push(papel);
    }
    if !tem_placa {
        avisar(
            &mut avisos,
            "o projeto não tem placa conhecida (ESP32, Arduino Uno/Nano/Mega ou Raspberry Pi Pico no nome); foi criado um ESP32 DevKit V1 vazio".into(),
        );
    }
    let nome_placa =
        laboratorio::catalogo::tipo_dispositivo(tipo_placa).map_or(tipo_placa, |t| t.nome);
    if tem_placa && placa_sem_fzp && tipo_placa != "esp32-devkit-v1" {
        avisar(
            &mut avisos,
            format!("o {nome_placa} é da biblioteca do Fritzing e o .fzz não traz os nomes dos pinos dele: as ligações da placa ficam de fora; refaça-as na bancada"),
        );
    }

    // 2. Conector → ponto.
    let mut avisados_peca: BTreeSet<usize> = BTreeSet::new();
    let mut alvo = |pos: usize, conector: &str, avisos: &mut Vec<String>| -> Alvo {
        let i = &insts[pos];
        match &papeis[pos] {
            Papel::Fio => Alvo::Fio(pos),
            Papel::Protoboard => {
                match ler_pino_bb(conector) {
                    Some(b) => Alvo::Ponto(Ponto::Bb(b)),
                    None => {
                        avisar(avisos, format!("conector '{conector}' da protoboard não entendido; ligação ignorada"));
                        Alvo::Nada
                    }
                }
            }
            Papel::Placa => {
                let nome = fzp
                    .get(&i.modulo)
                    .and_then(|f| f.1.get(conector))
                    .map(String::as_str)
                    .unwrap_or(conector);
                match pino_placa(tipo_placa, nome) {
                    Some(p) => Alvo::Ponto(Ponto::Placa(p)),
                    None => {
                        avisar(avisos, format!("{}: pino '{nome}' ({conector}) não existe no {nome_placa}; ligação ignorada", i.titulo));
                        Alvo::Nada
                    }
                }
            }
            Papel::Peca(t) => {
                let achado = t
                    .fixos
                    .iter()
                    .find(|(c, _)| *c == conector)
                    .map(|(_, p)| *p)
                    .or_else(|| {
                        let nome = norm(fzp.get(&i.modulo)?.1.get(conector)?);
                        t.nomes
                            .iter()
                            .find(|(ns, _)| ns.contains(&nome.as_str()))
                            .map(|(_, p)| *p)
                    });
                match achado {
                    Some(p) => {
                        if let Some(a) = t.aviso {
                            if avisados_peca.insert(pos) {
                                avisar(avisos, format!("{}: {a}", i.titulo));
                            }
                        }
                        Alvo::Ponto(Ponto::Peca(pos, p))
                    }
                    None => {
                        avisar(avisos, format!("{}: conector '{conector}' sem pino equivalente em {}; ligação ignorada", i.titulo, t.nosso));
                        Alvo::Nada
                    }
                }
            }
            Papel::Ignorada(m) => {
                avisar(avisos, format!("ligações de {} ignoradas ({m})", i.titulo));
                Alvo::Nada
            }
        }
    };

    // 3. Arestas (cada ligação aparece nos dois lados: deduplica).
    let mut vistas: BTreeSet<((usize, String), (usize, String))> = BTreeSet::new();
    let mut pai: Vec<usize> = (0..insts.len()).collect();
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
    let mut fio_alvos: Vec<(usize, Ponto)> = vec![]; // (fio, ponto ligado a ele)
    let mut diretas: Vec<(Ponto, Ponto)> = vec![];
    for (a, i) in insts.iter().enumerate() {
        for (ca, cb, ib) in &i.ligacoes {
            let Some(&b) = por_indice.get(ib.as_str()) else {
                continue;
            };
            let (ka, kb) = ((a, ca.clone()), (b, cb.clone()));
            let chave = if ka <= kb { (ka, kb) } else { (kb, ka) };
            if !vistas.insert(chave) {
                continue;
            }
            let (aa, ab) = (alvo(a, ca, &mut avisos), alvo(b, cb, &mut avisos));
            match (aa, ab) {
                (Alvo::Fio(x), Alvo::Fio(y)) => {
                    let (rx, ry) = (raiz(&mut pai, x), raiz(&mut pai, y));
                    pai[rx] = ry;
                }
                (Alvo::Fio(f), Alvo::Ponto(p)) | (Alvo::Ponto(p), Alvo::Fio(f)) => {
                    fio_alvos.push((f, p));
                }
                (Alvo::Ponto(p), Alvo::Ponto(q)) => diretas.push((p, q)),
                _ => {}
            }
        }
    }
    let mut redes: BTreeMap<usize, BTreeSet<Ponto>> = BTreeMap::new();
    for (f, p) in fio_alvos {
        let r = raiz(&mut pai, f);
        redes.entry(r).or_default().insert(p);
    }
    let cor_da_rede: HashMap<usize, Option<String>> = {
        let mut m: HashMap<usize, Option<String>> = HashMap::new();
        for (i, papel) in papeis.iter().enumerate() {
            if matches!(papel, Papel::Fio) {
                let r = raiz(&mut pai, i);
                let e = m.entry(r).or_insert(None);
                if e.is_none() {
                    *e = insts[i].cor_fio.as_deref().and_then(cor_fio);
                }
            }
        }
        m
    };

    // 4. Colunas fora das 30 da nossa protoboard: desloca se a faixa usada cabe.
    let mut colunas: Vec<u32> = vec![];
    let todos = redes
        .values()
        .flat_map(|s| s.iter())
        .chain(diretas.iter().flat_map(|(a, b)| [a, b]));
    for p in todos {
        if let Ponto::Bb(Bb::Terminal { coluna, .. }) = p {
            colunas.push(*coluna);
        }
    }
    let mut desloc = 0;
    if let (Some(&mi), Some(&ma)) = (colunas.iter().min(), colunas.iter().max()) {
        if ma > COLUNAS_PROTOBOARD && ma - mi < COLUNAS_PROTOBOARD {
            desloc = mi - 1;
            avisar(
                &mut avisos,
                format!(
                    "a protoboard do Fritzing é maior que a nossa (30 colunas): colunas {mi}–{ma} viraram {}–{}",
                    mi - desloc,
                    ma - desloc
                ),
            );
        }
    }

    // 5. Polaridade das trilhas pela ligação com GND / 3V3 / VIN.
    let mut polaridade: HashMap<char, char> = HashMap::new();
    let mut grupos: Vec<Vec<&Ponto>> = redes.values().map(|s| s.iter().collect()).collect();
    grupos.extend(diretas.iter().map(|(a, b)| vec![a, b]));
    for g in &grupos {
        let letras: Vec<char> = g
            .iter()
            .filter_map(|p| match p {
                Ponto::Bb(Bb::Trilha { letra, .. }) => Some(*letra),
                _ => None,
            })
            .collect();
        let sinal = g.iter().find_map(|p| match p {
            Ponto::Placa(x) if x.starts_with("GND") => Some('-'),
            Ponto::Placa("3V3" | "VIN") => Some('+'),
            _ => None,
        });
        if let Some(s) = sinal {
            for l in letras {
                polaridade.entry(l).or_insert(s);
            }
        }
    }
    let contrario = |s: char| if s == '+' { '-' } else { '+' };
    for (a, b, pa, pb) in [('W', 'X', '-', '+'), ('Y', 'Z', '+', '-')] {
        match (polaridade.get(&a).copied(), polaridade.get(&b).copied()) {
            (Some(s), None) => {
                polaridade.insert(b, contrario(s));
            }
            (None, Some(s)) => {
                polaridade.insert(a, contrario(s));
            }
            (None, None) => {
                // Sem pista: só importa se a trilha é usada.
                let usada = grupos.iter().flatten().any(|p| {
                    matches!(p, Ponto::Bb(Bb::Trilha { letra, .. }) if *letra == a || *letra == b)
                });
                if usada {
                    avisar(
                        &mut avisos,
                        format!("polaridade das trilhas {a} e {b} não deu para deduzir (nenhuma ligada a GND/3V3/VIN); assumido {a} = {pa}, {b} = {pb}"),
                    );
                    polaridade.insert(a, pa);
                    polaridade.insert(b, pb);
                }
            }
            _ => {}
        }
    }

    // 6. Furo nosso para um ponto da protoboard.
    let furo = |b: &Bb, avisos: &mut Vec<String>| -> Option<String> {
        match b {
            Bb::Terminal { coluna, linha } => {
                let c = coluna.saturating_sub(desloc);
                if (1..=COLUNAS_PROTOBOARD).contains(&c) {
                    Some(format!("{linha}{c}"))
                } else {
                    avisar(
                        avisos,
                        format!(
                            "furo {coluna}{} fora da protoboard de 30 colunas; ligação ignorada",
                            linha.to_ascii_uppercase()
                        ),
                    );
                    None
                }
            }
            Bb::Trilha { letra, n } => {
                let lado = if *letra == 'W' || *letra == 'X' {
                    't'
                } else {
                    'b'
                };
                let sinal = polaridade.get(letra).copied().unwrap_or('+');
                Some(format!(
                    "{lado}{sinal}{}",
                    (*n).clamp(1, COLUNAS_PROTOBOARD)
                ))
            }
        }
    };

    // 7. Encaixes (perna de peça direto no furo) e fios.
    let mut encaixes: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    let mut fios: Vec<(Ponto, Ponto, Option<String>)> = vec![];
    for (p, q) in &diretas {
        match (p, q) {
            (Ponto::Peca(i, pino), Ponto::Bb(b)) | (Ponto::Bb(b), Ponto::Peca(i, pino)) => {
                let Some(f) = furo(b, &mut avisos) else {
                    continue;
                };
                let e = encaixes.entry(*i).or_default();
                match e.get(*pino) {
                    None => {
                        e.insert(pino.to_string(), f);
                    }
                    Some(x) if *x == f => {}
                    // Botão de 4 pernas: a segunda perna do mesmo contato vira um fio até o furo.
                    Some(_) => fios.push((p.clone(), q.clone(), None)),
                }
            }
            (Ponto::Bb(_), Ponto::Bb(_)) => {}
            _ => fios.push((p.clone(), q.clone(), None)),
        }
    }
    for (r, pontos) in &redes {
        let cor = cor_da_rede.get(r).cloned().flatten();
        let v: Vec<&Ponto> = pontos.iter().collect();
        for outro in v.iter().skip(1) {
            fios.push((v[0].clone(), (*outro).clone(), cor.clone()));
        }
    }

    // 8. Cria a placa, as peças e os fios.
    let disp = criar_placa(lab, tipo_placa, nome)?;
    let mut ids: HashMap<usize, String> = HashMap::new();
    let mut pecas = vec![];
    let mut n_encaixes = 0;
    for (pos, papel) in papeis.iter().enumerate() {
        let Papel::Peca(t) = papel else { continue };
        let i = &insts[pos];
        let mut p = Map::new();
        match t.nosso {
            "led" => {
                if let Some(c) = i.props.get("color") {
                    let primeira = c.split([' ', '(']).next().unwrap_or("");
                    match cor_led(primeira) {
                        Some(x) => {
                            p.insert("cor".into(), json!(x));
                        }
                        None => avisar(
                            &mut avisos,
                            format!(
                                "{}: cor '{c}' do LED não existe no catálogo; ficou vermelho",
                                i.titulo
                            ),
                        ),
                    }
                }
            }
            "resistor" => {
                if let Some(r) = i.props.get("resistance") {
                    match ohms(r) {
                        Some(o) => {
                            p.insert("ohms".into(), numero_json(o));
                        }
                        None => avisar(
                            &mut avisos,
                            format!(
                                "{}: valor '{r}' do resistor não entendido; ficou 220 Ω",
                                i.titulo
                            ),
                        ),
                    }
                }
            }
            _ => {}
        }
        let origem = format!("{} ({})", i.titulo, i.modulo);
        let (id, n) = criar_peca(
            lab,
            &disp,
            t.nosso,
            &p,
            encaixes.get(&pos),
            0,
            &origem,
            &mut avisos,
        )?;
        n_encaixes += n;
        ids.insert(pos, id.clone());
        pecas.push(PecaImportada {
            origem,
            ids: vec![id],
        });
    }
    let texto = |p: &Ponto, avisos: &mut Vec<String>| -> Option<String> {
        match p {
            Ponto::Placa(x) => Some(format!("placa:{x}")),
            Ponto::Peca(i, pino) => Some(format!("{}:{pino}", ids.get(i)?)),
            Ponto::Bb(b) => furo(b, avisos).map(|f| format!("protoboard:{f}")),
        }
    };
    let mut n_fios = 0;
    for (a, b, cor) in &fios {
        let (Some(ta), Some(tb)) = (texto(a, &mut avisos), texto(b, &mut avisos)) else {
            continue;
        };
        if ligar(lab, &disp, &ta, &tb, cor.as_deref(), &mut avisos) {
            n_fios += 1;
        }
    }

    Ok(Relatorio {
        formato: "Fritzing",
        dispositivo: disp,
        pecas,
        fios: n_fios,
        encaixes: n_encaixes,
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
    /// Auditoria run-2: nome de pino de arquivo terminado em caractere multibyte não derruba
    /// a importação (fatiar por byte dava panic).
    #[test]
    fn pino_com_multibyte_nao_derruba() {
        for p in ["pin12é", "3é", "é", "bb1:12é.a", "bb1:3é.a"] {
            let _ = ler_pino_bb(p);
        }
    }

    use super::*;

    /// LED + resistor na protoboard, ESP32 ligado por fios (um com ponto de dobra), GND na
    /// trilha W, peça desconhecida.
    pub const FZ: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<module fritzingVersion="0.9.3b">
 <instances>
  <instance moduleIdRef="breadboard2" modelIndex="10" path=":/breadboard2.fzp"><title>Breadboard1</title>
   <views><breadboardView layer="breadboardbreadboard"><geometry z="1" x="0" y="0"/>
    <connectors>
     <connector connectorId="pin10E" layer="breadboardbreadboard"><connects><connect connectorId="connector1" modelIndex="11" layer="breadboardbreadboard"/></connects></connector>
     <connector connectorId="pin10A" layer="breadboardbreadboard"><connects><connect connectorId="connector1" modelIndex="30" layer="breadboardWire"/></connects></connector>
     <connector connectorId="pin11E" layer="breadboardbreadboard"><connects><connect connectorId="connector0" modelIndex="11"/></connects></connector>
     <connector connectorId="pin11D" layer="breadboardbreadboard"><connects><connect connectorId="connector0" modelIndex="12"/></connects></connector>
     <connector connectorId="pin15D" layer="breadboardbreadboard"><connects><connect connectorId="connector1" modelIndex="12"/></connects></connector>
     <connector connectorId="pin15A" layer="breadboardbreadboard"><connects><connect connectorId="connector0" modelIndex="32"/></connects></connector>
     <connector connectorId="pin3W"><connects><connect connectorId="connector1" modelIndex="33"/></connects></connector>
    </connectors></breadboardView></views></instance>
  <instance moduleIdRef="5mmColorLEDModuleID" modelIndex="11" path=":/5mmColorLEDModuleID.fzp">
   <property name="color" value="Green (570nm)"/><title>LED1</title>
   <views><breadboardView layer="breadboard"><connectors>
     <connector connectorId="connector1"><connects><connect connectorId="pin10E" modelIndex="10"/></connects></connector>
     <connector connectorId="connector0"><connects><connect connectorId="pin11E" modelIndex="10"/></connects></connector>
   </connectors></breadboardView></views></instance>
  <instance moduleIdRef="ResistorModuleID" modelIndex="12" path=":/resistor.fzp">
   <property name="resistance" value="330Ω"/><title>R1</title>
   <views><breadboardView layer="breadboard"><connectors>
     <connector connectorId="connector0"><connects><connect connectorId="pin11D" modelIndex="10"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="pin15D" modelIndex="10"/></connects></connector>
   </connectors></breadboardView></views></instance>
  <instance moduleIdRef="ESP32-DevKitC-FZ" modelIndex="20" path="x.fzp"><title>ESP32</title>
   <views><breadboardView layer="breadboard"><connectors>
     <connector connectorId="connector7"><connects><connect connectorId="connector0" modelIndex="30"/></connects></connector>
     <connector connectorId="connector9"><connects><connect connectorId="connector0" modelIndex="33"/></connects></connector>
   </connectors></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="30"><title>Wire1</title>
   <views><breadboardView layer="breadboardWire"><wireExtras mils="22.2" color="#418dd9" opacity="1" banded="0"/>
    <connectors>
     <connector connectorId="connector0"><connects><connect connectorId="connector0" modelIndex="31"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="pin10A" modelIndex="10"/></connects></connector>
    </connectors></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="31"><title>Wire2</title>
   <views><breadboardView layer="breadboardWire"><wireExtras color="#418dd9"/>
    <connectors>
     <connector connectorId="connector0"><connects><connect connectorId="connector0" modelIndex="30"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="connector7" modelIndex="20"/></connects></connector>
    </connectors></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="32"><title>Wire3</title>
   <views><breadboardView layer="breadboardWire"><wireExtras color="#cc1414"/>
    <connectors>
     <connector connectorId="connector0"><connects><connect connectorId="pin15A" modelIndex="10"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="pin3W" modelIndex="10"/></connects></connector>
    </connectors></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="33"><title>Wire4</title>
   <views><breadboardView layer="breadboardWire"><wireExtras color="#404040"/>
    <connectors>
     <connector connectorId="connector0"><connects><connect connectorId="connector9" modelIndex="20"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="pin3W" modelIndex="10"/></connects></connector>
    </connectors></breadboardView></views></instance>
  <instance moduleIdRef="ArduinoUnoModuleID" modelIndex="40"><title>Arduino Uno</title>
   <views><breadboardView layer="breadboard"><connectors/></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="50"><title>FioDeEsquema</title>
   <views><schematicView layer="schematicTrace"><connectors/></schematicView></views></instance>
 </instances>
</module>"##;

    pub const FZP: &str = r#"<module moduleId="ESP32-DevKitC-FZ"><title>ESP32 DevKitC</title>
<connectors>
 <connector id="connector7" name="IO2" type="male"/>
 <connector id="connector9" name="GND" type="male"/>
</connectors></module>"#;

    #[test]
    fn converte_led_resistor_esp32_e_trilha() {
        let mut lab = Laboratorio::novo("t");
        let r = importar(&mut lab, FZ, &[FZP.to_string()], Some("pisca")).unwrap();
        assert_eq!(r.formato, "Fritzing");
        assert_eq!(r.pecas.len(), 2, "{r:?}");
        let led = lab.pecas.iter().find(|p| p.tipo == "led").unwrap();
        assert_eq!(led.propriedades["cor"], "verde");
        // connector1 = ânodo em pin10E; connector0 = cátodo em pin11E.
        assert_eq!(led.encaixe["A"], "e10");
        assert_eq!(led.encaixe["K"], "e11");
        let res = lab.pecas.iter().find(|p| p.tipo == "resistor").unwrap();
        assert_eq!(res.propriedades["ohms"], 330);
        assert_eq!(res.encaixe["1"], "d11");
        assert_eq!(res.encaixe["2"], "d15");
        assert_eq!(r.encaixes, 4);

        let fios: Vec<_> = lab
            .fios
            .iter()
            .map(|f| (f.de.as_str(), f.para.as_str(), f.cor.as_str()))
            .collect();
        // Os dois fios (com ponto de dobra) viram um só: ESP32 GPIO2 → furo a10, em azul.
        assert!(
            fios.iter()
                .any(|(a, b, c)| *a == "placa:GPIO2" && *b == "protoboard:a10" && *c == "azul"),
            "{fios:?}"
        );
        // GND do ESP32 na trilha W: W = negativa (pista: GND). Fio vermelho do Fritzing ligado
        // à mesma trilha W vira trilha negativa, mas a polaridade manda.
        assert!(
            fios.iter()
                .any(|(a, b, _)| *a == "placa:GND" && *b == "protoboard:t-3"),
            "{fios:?}"
        );
        assert!(
            fios.iter()
                .any(|(a, b, _)| *a == "protoboard:a15" && *b == "protoboard:t-3"),
            "{fios:?}"
        );
        assert_eq!(r.fios, 3);
        // Peça desconhecida listada; fio só da vista esquemática não conta.
        // O Arduino Uno é uma segunda placa: fica de fora.
        assert_eq!(
            r.nao_importadas,
            vec!["Arduino Uno (ArduinoUnoModuleID), segunda placa"]
        );
        assert_eq!(lab.dispositivo("esp32-1").unwrap().nome, "pisca");
    }

    #[test]
    fn sem_fzp_o_pino_sem_nome_vira_aviso() {
        let mut lab = Laboratorio::novo("t");
        let r = importar(&mut lab, FZ, &[], None).unwrap();
        assert!(
            r.avisos
                .iter()
                .any(|a| a.contains("connector7") && a.contains("não existe")),
            "{:?}",
            r.avisos
        );
        // Sem o nome do pino, a ligação do GPIO2 some (avisada); o resto fica.
        assert!(!lab
            .fios
            .iter()
            .any(|f| f.de == "placa:GPIO2" || f.para == "placa:GPIO2"));
    }

    /// `.fz` com uma placa (módulo/título dados) e um LED ligado por fio do `conector` da placa
    /// ao ânodo.
    fn fz_placa(modulo: &str, titulo: &str, conector: &str) -> String {
        format!(
            r##"<module><instances>
  <instance moduleIdRef="{modulo}" modelIndex="20"><title>{titulo}</title>
   <views><breadboardView><connectors>
     <connector connectorId="{conector}"><connects><connect connectorId="connector0" modelIndex="30"/></connects></connector>
   </connectors></breadboardView></views></instance>
  <instance moduleIdRef="5mmColorLEDModuleID" modelIndex="11"><title>LED1</title>
   <views><breadboardView><connectors>
     <connector connectorId="connector1"><connects><connect connectorId="connector1" modelIndex="30"/></connects></connector>
   </connectors></breadboardView></views></instance>
  <instance moduleIdRef="WireModuleID" modelIndex="30"><title>Wire1</title>
   <views><breadboardView><connectors>
     <connector connectorId="connector0"><connects><connect connectorId="{conector}" modelIndex="20"/></connects></connector>
     <connector connectorId="connector1"><connects><connect connectorId="connector1" modelIndex="11"/></connects></connector>
   </connectors></breadboardView></views></instance>
</instances></module>"##
        )
    }

    #[test]
    fn arduino_mega_com_fzp_e_uno_do_nucleo() {
        let fzp = r#"<module moduleId="MegaTerceiro"><title>Arduino Mega 2560</title>
<connectors><connector id="connector57" name="D13 PWM/LED"/></connectors></module>"#;
        let mut lab = Laboratorio::novo("t");
        let r = importar(
            &mut lab,
            &fz_placa("MegaTerceiro", "Mega", "connector57"),
            &[fzp.to_string()],
            None,
        )
        .unwrap();
        assert_eq!(
            lab.dispositivo(&r.dispositivo).unwrap().tipo,
            "arduino-mega"
        );
        assert!(
            lab.fios
                .iter()
                .any(|f| f.de == "placa:D13" && f.para.ends_with(":A")),
            "{:?} {:?}",
            lab.fios,
            r.avisos
        );
        // Uno da biblioteca do Fritzing: sem .fzp, a placa vem certa e as ligações dela não.
        let mut lab = Laboratorio::novo("t");
        let r = importar(
            &mut lab,
            &fz_placa("arduino_Uno_Rev3(fix)", "Arduino Uno (Rev3)", "connector61"),
            &[],
            None,
        )
        .unwrap();
        assert_eq!(lab.dispositivo(&r.dispositivo).unwrap().tipo, "arduino-uno");
        assert!(lab.fios.is_empty());
        assert!(
            r.avisos
                .iter()
                .any(|a| a.contains("biblioteca do Fritzing")),
            "{:?}",
            r.avisos
        );
    }

    #[test]
    fn placas_pelo_nome() {
        assert_eq!(
            placa_fz("esp32-s3-devkitc-1 esp32-s3").unwrap().0,
            "esp32-s3-devkitc-1"
        );
        assert_eq!(
            placa_fz("esp32 c3 supermini").unwrap().0,
            "esp32-c3-devkitm-1"
        );
        assert_eq!(
            placa_fz("esp32-devkitc-fz esp32 devkitc").unwrap().0,
            "esp32-devkit-v1"
        );
        assert_eq!(placa_fz("arduino nano (rev3.0)").unwrap().0, "arduino-uno");
        assert!(placa_fz("arduino nano (rev3.0)").unwrap().1.is_some());
        assert_eq!(
            placa_fz("raspberry pi pico").unwrap().0,
            "raspberry-pi-pico"
        );
        assert!(placa_fz("arduino leonardo").is_none());
        assert!(placa_fz("arduino uno shield").is_none());
        assert_eq!(pino_placa("arduino-uno", "D13/SCK"), Some("D13"));
        assert_eq!(pino_placa("raspberry-pi-pico", "GP25"), Some("GP25"));
    }

    #[test]
    fn nomes_de_pino_do_esp32() {
        assert_eq!(pino_esp("IO2"), Some("GPIO2"));
        assert_eq!(pino_esp("GPIO23 / MOSI"), Some("GPIO23"));
        assert_eq!(pino_esp("3V3"), Some("3V3"));
        assert_eq!(pino_esp("GND_2"), Some("GND"));
        assert_eq!(pino_esp("D21"), Some("GPIO21"));
        assert_eq!(pino_esp("xyz"), None);
    }

    #[test]
    fn pinos_da_protoboard() {
        assert_eq!(
            ler_pino_bb("pin12E"),
            Some(Bb::Terminal {
                coluna: 12,
                linha: 'e'
            })
        );
        assert_eq!(ler_pino_bb("pin3W"), Some(Bb::Trilha { letra: 'W', n: 3 }));
        assert_eq!(
            ler_pino_bb("pin63J"),
            Some(Bb::Terminal {
                coluna: 63,
                linha: 'j'
            })
        );
        assert_eq!(ler_pino_bb("connector0"), None);
    }

    #[test]
    fn xml_que_nao_e_fritzing() {
        let mut lab = Laboratorio::novo("t");
        assert!(importar(&mut lab, "<html/>", &[], None).is_err());
        assert!(importar(&mut lab, "não é xml", &[], None).is_err());
        assert!(inventario("<html/>").is_err());
        assert!(lab.dispositivos.is_empty());
    }

    #[test]
    fn inventario_lista_pecas_e_fios() {
        let inv = inventario(FZ).unwrap();
        assert!(inv.iter().any(|i| i.titulo == "LED1"));
        assert_eq!(inv.iter().filter(|i| i.modulo == "WireModuleID").count(), 5);
    }
}
