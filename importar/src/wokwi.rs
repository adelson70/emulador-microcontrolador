//! Wokwi `diagram.json` (formato público: <https://docs.wokwi.com/diagram-format>).
//!
//! - `parts`: `{ "type", "id", "top", "left", "rotate", "attrs" }`.
//! - `connections`: `["origem", "destino", "cor", [rota]]`, pontos `"<id>:<pino>"`. Peça espetada
//!   na protoboard aparece como ligação sem cor e rota `["$bb"]` — vira **encaixe** no furo.
//! - Protoboard do Wokwi: terminais `<coluna>t.<a–e>` e `<coluna>b.<f–j>`, trilhas `tp.N`, `tn.N`,
//!   `bp.N`, `bn.N`. A nossa tem 30 colunas: se o projeto usa uma faixa de até 30 colunas, ela é
//!   deslocada para caber; o que não cabe vira aviso.
//!
//! Peça sem equivalente não é descartada em silêncio: entra em `nao_importadas` e as ligações
//! dela viram avisos.

use crate::{PecaImportada, Relatorio};
use laboratorio::catalogo::{normalizar_pino_placa, COLUNAS_PROTOBOARD};
use laboratorio::{aplicar, Comando, Laboratorio};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Placa do Wokwi → dispositivo do catálogo e, se for aproximação, o aviso.
pub const PLACAS: &[(&str, &str, Option<&str>)] = &[
    ("wokwi-esp32-devkit-v1", "esp32-devkit-v1", None),
    (
        "board-esp32-devkit-v1",
        "esp32-devkit-v1",
        Some("ESP32 DevKit V1 (30 pinos)"),
    ),
    (
        "board-esp32-devkit-c-v4",
        "esp32-devkit-v1",
        Some("ESP32 DevKit V1 (30 pinos)"),
    ),
    ("board-esp32-s3-devkitc-1", "esp32-s3-devkitc-1", None),
    ("board-esp32-c3-devkitm-1", "esp32-c3-devkitm-1", None),
    ("board-esp32-c6-devkitc-1", "esp32-c6-devkitc-1", None),
    ("wokwi-arduino-uno", "arduino-uno", None),
    (
        "wokwi-arduino-nano",
        "arduino-uno",
        Some("Arduino Uno (mesmo ATmega328P)"),
    ),
    ("wokwi-arduino-mega", "arduino-mega", None),
    ("wokwi-pi-pico", "raspberry-pi-pico", None),
    (
        "board-pi-pico-w",
        "raspberry-pi-pico",
        Some("Raspberry Pi Pico (sem o Wi-Fi do Pico W)"),
    ),
];

/// Protoboards do Wokwi (viram a protoboard da bancada).
pub const PROTOBOARDS: &[&str] = &[
    "wokwi-breadboard",
    "wokwi-breadboard-half",
    "wokwi-breadboard-mini",
];

/// Peças do Wokwi que têm equivalente no catálogo (para a documentação e o relatório).
pub const PECAS_SUPORTADAS: &[(&str, &str)] = &[
    ("wokwi-led", "led"),
    ("wokwi-resistor", "resistor"),
    ("wokwi-pushbutton", "botao"),
    ("wokwi-pushbutton-6mm", "botao"),
    ("wokwi-potentiometer", "potenciometro"),
    ("wokwi-slide-potentiometer", "potenciometro"),
    ("wokwi-buzzer", "buzzer"),
    ("wokwi-rgb-led", "led-rgb"),
    ("wokwi-dht22", "dht22"),
    ("board-ssd1306", "ssd1306"),
    ("wokwi-hc-sr04", "hc-sr04"),
    ("wokwi-servo", "servo"),
    ("wokwi-relay-module", "rele"),
    ("wokwi-photoresistor-sensor", "ldr + resistor 10 kΩ"),
];

struct Componente {
    tipo: &'static str,
    propriedades: Map<String, Value>,
}

/// Como uma peça do Wokwi vira peça(s) do catálogo.
struct Conversao {
    componentes: Vec<Componente>,
    /// Pino do Wokwi → (índice do componente, pino nosso).
    pinos: Pinos,
    /// Fios internos entre componentes (módulo LDR: `ldr:2` ↔ `resistor:1`).
    internos: &'static [(PinoInterno, PinoInterno)],
    /// Pinos do Wokwi sem equivalente e o porquê.
    sem_equivalente: &'static [(&'static str, &'static str)],
}

/// (índice do componente, pino nosso).
type PinoInterno = (usize, &'static str);

type Pinos = &'static [(&'static str, usize, &'static str)];

fn base(componentes: Vec<Componente>, pinos: Pinos) -> Conversao {
    Conversao {
        componentes,
        pinos,
        internos: &[],
        sem_equivalente: &[],
    }
}

fn um(tipo: &'static str, propriedades: Map<String, Value>) -> Vec<Componente> {
    vec![Componente { tipo, propriedades }]
}

/// Atributo do Wokwi como texto (o Wokwi guarda quase tudo como string).
fn attr(a: &Map<String, Value>, k: &str) -> Option<String> {
    match a.get(k)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn attr_num(a: &Map<String, Value>, k: &str) -> Option<f64> {
    attr(a, k)?.parse().ok()
}

pub(crate) fn numero_json(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

/// `220`, `1k`, `4.7k`, `1M`, `10kΩ` → ohms.
pub(crate) fn ohms(s: &str) -> Option<f64> {
    let t = s
        .trim()
        .trim_end_matches('Ω')
        .trim_end_matches("ohms")
        .trim_end_matches("ohm")
        .trim();
    let (num, mult) = match t.chars().last()? {
        'k' | 'K' => (&t[..t.len() - 1], 1e3),
        'M' => (&t[..t.len() - 1], 1e6),
        'R' | 'r' => (&t[..t.len() - 1], 1.0),
        _ => (t, 1.0),
    };
    num.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .map(|v| v * mult)
}

pub(crate) fn cor_led(c: &str) -> Option<&'static str> {
    Some(match c.to_lowercase().as_str() {
        "red" => "vermelho",
        "green" | "limegreen" | "lime" => "verde",
        "blue" | "cyan" => "azul",
        "yellow" | "orange" | "gold" => "amarelo",
        "white" => "branco",
        _ => return None,
    })
}

const PALETA: &[(&str, (i32, i32, i32))] = &[
    ("vermelho", (220, 40, 40)),
    ("preto", (20, 20, 20)),
    ("amarelo", (240, 210, 40)),
    ("verde", (40, 170, 60)),
    ("azul", (40, 90, 220)),
    ("laranja", (240, 140, 30)),
    ("branco", (240, 240, 240)),
    ("roxo", (140, 60, 200)),
    ("cinza", (130, 130, 130)),
];

/// Cor de fio do Wokwi (nome CSS ou `#rrggbb`) → cor nossa. `None` = cor automática (GND preto,
/// alimentação vermelho). Marrom (`brown`, `#8f4814`, comum no GND do Wokwi) fica automático.
pub(crate) fn cor_fio(c: &str) -> Option<String> {
    let c = c.trim().to_lowercase();
    let nome = match c.as_str() {
        "" | "brown" | "#8f4814" => return None,
        "red" | "darkred" | "crimson" => "vermelho",
        "black" => "preto",
        "yellow" | "gold" => "amarelo",
        "green" | "limegreen" | "lime" | "darkgreen" => "verde",
        "blue" | "cyan" | "navy" | "darkblue" => "azul",
        "orange" => "laranja",
        "white" => "branco",
        "purple" | "violet" | "magenta" => "roxo",
        "gray" | "grey" | "silver" => "cinza",
        hex if hex.starts_with('#') => {
            let h = &hex[1..];
            let rgb = match h.len() {
                6 => (
                    i32::from_str_radix(&h[0..2], 16).ok()?,
                    i32::from_str_radix(&h[2..4], 16).ok()?,
                    i32::from_str_radix(&h[4..6], 16).ok()?,
                ),
                3 => (
                    i32::from_str_radix(&h[0..1], 16).ok()? * 17,
                    i32::from_str_radix(&h[1..2], 16).ok()? * 17,
                    i32::from_str_radix(&h[2..3], 16).ok()? * 17,
                ),
                _ => return None,
            };
            PALETA
                .iter()
                .min_by_key(|(_, (r, g, b))| {
                    (r - rgb.0).pow(2) + (g - rgb.1).pow(2) + (b - rgb.2).pow(2)
                })
                .map(|(n, _)| *n)?
        }
        _ => return None,
    };
    Some(nome.to_string())
}

fn conversao(
    tipo: &str,
    id: &str,
    a: &Map<String, Value>,
    avisos: &mut Vec<String>,
) -> Option<Conversao> {
    let mut p = Map::new();
    Some(match tipo {
        "wokwi-led" => {
            if let Some(c) = attr(a, "color") {
                match cor_led(&c) {
                    Some(x) => {
                        p.insert("cor".into(), json!(x));
                    }
                    None => avisar(
                        avisos,
                        format!("{id}: cor '{c}' do LED não existe no catálogo; ficou vermelho"),
                    ),
                }
            }
            base(um("led", p), &[("A", 0, "A"), ("C", 0, "K")])
        }
        "wokwi-resistor" => {
            if let Some(v) = attr(a, "value") {
                match ohms(&v) {
                    Some(o) => {
                        p.insert("ohms".into(), numero_json(o));
                    }
                    None => avisar(
                        avisos,
                        format!("{id}: valor '{v}' do resistor não entendido; ficou 220 Ω"),
                    ),
                }
            }
            base(um("resistor", p), &[("1", 0, "1"), ("2", 0, "2")])
        }
        "wokwi-pushbutton" | "wokwi-pushbutton-6mm" => {
            if attr(a, "bounce").as_deref() == Some("0") {
                p.insert("bounce_ms".into(), json!(0));
            }
            base(
                um("botao", p),
                &[
                    ("1.l", 0, "1"),
                    ("1.r", 0, "1"),
                    ("2.l", 0, "2"),
                    ("2.r", 0, "2"),
                ],
            )
        }
        "wokwi-potentiometer" | "wokwi-slide-potentiometer" => {
            if let Some(v) = attr_num(a, "value") {
                let pos = (v / 1023.0).clamp(0.0, 1.0);
                p.insert("posicao".into(), json!((pos * 1000.0).round() / 1000.0));
            }
            base(
                um("potenciometro", p),
                &[("GND", 0, "GND"), ("SIG", 0, "SIG"), ("VCC", 0, "VCC")],
            )
        }
        "wokwi-buzzer" => base(um("buzzer", p), &[("1", 0, "-"), ("2", 0, "+")]),
        "wokwi-rgb-led" => {
            // No Wokwi o comum padrão é ânodo.
            let comum = match attr(a, "common").as_deref() {
                Some("cathode") => "catodo",
                _ => "anodo",
            };
            p.insert("comum".into(), json!(comum));
            base(
                um("led-rgb", p),
                &[
                    ("R", 0, "R"),
                    ("G", 0, "G"),
                    ("B", 0, "B"),
                    ("COM", 0, "COM"),
                ],
            )
        }
        "wokwi-dht22" => {
            if let Some(t) = attr_num(a, "temperature") {
                p.insert("temperatura".into(), json!(t));
            }
            if let Some(u) = attr_num(a, "humidity") {
                p.insert("umidade".into(), json!(u));
            }
            base(
                um("dht22", p),
                &[
                    ("VCC", 0, "VCC"),
                    ("SDA", 0, "SDA"),
                    ("NC", 0, "NC"),
                    ("GND", 0, "GND"),
                ],
            )
        }
        "board-ssd1306" => {
            if let Some(e) = attr(a, "i2cAddress") {
                p.insert(
                    "endereco".into(),
                    json!(e.to_uppercase().replace("0X", "0x")),
                );
            }
            base(
                um("ssd1306", p),
                &[
                    ("GND", 0, "GND"),
                    ("VCC", 0, "VCC"),
                    ("SCL", 0, "SCL"),
                    ("SDA", 0, "SDA"),
                ],
            )
        }
        "wokwi-hc-sr04" => {
            if let Some(d) = attr_num(a, "distance") {
                p.insert("distancia_cm".into(), numero_json(d));
            }
            base(
                um("hc-sr04", p),
                &[
                    ("VCC", 0, "VCC"),
                    ("TRIG", 0, "TRIG"),
                    ("ECHO", 0, "ECHO"),
                    ("GND", 0, "GND"),
                ],
            )
        }
        "wokwi-servo" => base(
            um("servo", p),
            &[("GND", 0, "GND"), ("V+", 0, "V+"), ("PWM", 0, "PWM")],
        ),
        "wokwi-relay-module" => Conversao {
            componentes: um("rele", p),
            pinos: &[("VCC", 0, "VCC"), ("GND", 0, "GND"), ("IN", 0, "IN")],
            internos: &[],
            sem_equivalente: &[
                ("NC", "os contatos do relé ainda não existem no catálogo"),
                ("COM", "os contatos do relé ainda não existem no catálogo"),
                ("NO", "os contatos do relé ainda não existem no catálogo"),
            ],
        },
        "wokwi-photoresistor-sensor" => {
            // Módulo = LDR em série com 10 kΩ, AO no meio. Vira LDR + resistor ligados.
            if let Some(l) = attr_num(a, "lux") {
                p.insert("lux".into(), numero_json(l));
            }
            Conversao {
                componentes: vec![
                    Componente {
                        tipo: "ldr",
                        propriedades: p,
                    },
                    Componente {
                        tipo: "resistor",
                        propriedades: json!({"ohms": 10000}).as_object().cloned().unwrap(),
                    },
                ],
                pinos: &[("VCC", 0, "1"), ("AO", 0, "2"), ("GND", 1, "2")],
                internos: &[((0, "2"), (1, "1"))],
                sem_equivalente: &[(
                    "DO",
                    "a saída digital (comparador) do módulo LDR não existe no catálogo",
                )],
            }
        }
        _ => return None,
    })
}

fn avisar(avisos: &mut Vec<String>, m: String) {
    if !avisos.contains(&m) {
        avisos.push(m);
    }
}

/// Pino da placa do Wokwi → pino do ESP32 DevKit V1.
fn pino_esp(p: &str) -> Option<&'static str> {
    let up = p.trim().to_uppercase();
    if let Some(resto) = up.strip_prefix("GND") {
        // GND, GND.1, GND.2, GND.3… são todos terra.
        return Some(if resto == ".2" { "GND2" } else { "GND" });
    }
    normalizar_pino_placa(p)
}

/// Pino da placa do Wokwi → pino da placa do catálogo. O Wokwi numera repetidos com `.N`
/// (`GND.1`, `GND.2`, `3V3.2`); aqui `.1` é o primeiro (`GND`) e `.N` o N-ésimo se existir
/// (`GND2`, `GND_2`), senão o primeiro.
fn pino_da_placa(tipo: &str, p: &str) -> Option<&'static str> {
    if tipo == "esp32-devkit-v1" {
        return pino_esp(p);
    }
    let placa = laboratorio::catalogo::placa_de(tipo)?;
    let p = p.trim();
    let existe = |n: &str| placa.normalizar(n).filter(|x| *x == n);
    if let Some(x) = existe(p) {
        return Some(x);
    }
    if !p.eq_ignore_ascii_case("3.3V") {
        if let Some((base, n)) = p.rsplit_once('.') {
            if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() {
                let base = if base.eq_ignore_ascii_case("3.3V") {
                    "3V3"
                } else {
                    base
                };
                if n != "1" {
                    for c in [format!("{base}{n}"), format!("{base}_{n}")] {
                        if let Some(x) = existe(&c) {
                            return Some(x);
                        }
                    }
                }
                return placa.normalizar(base);
            }
        }
    }
    placa.normalizar(p)
}

enum PinoBb {
    Terminal { coluna: u32, linha: char },
    Trilha { lado: char, sinal: char, n: u32 },
}

/// `10t.a`, `3b.j`, `tp.1`, `bn.25`.
fn ler_pino_bb(p: &str) -> Option<PinoBb> {
    let p = p.trim().to_lowercase();
    let (antes, depois) = p.split_once('.')?;
    let trilha = match antes {
        "tp" => Some(('t', '+')),
        "tn" => Some(('t', '-')),
        "bp" => Some(('b', '+')),
        "bn" => Some(('b', '-')),
        _ => None,
    };
    if let Some((lado, sinal)) = trilha {
        return Some(PinoBb::Trilha {
            lado,
            sinal,
            n: depois.parse().ok()?,
        });
    }
    let metade = antes.chars().last()?;
    // corta pelo tamanho do caractere: um nome de pino de arquivo pode terminar em multibyte
    let coluna: u32 = antes[..antes.len() - metade.len_utf8()].parse().ok()?;
    let mut cs = depois.chars();
    let linha = cs.next()?;
    let ok = cs.next().is_none()
        && match metade {
            't' => ('a'..='e').contains(&linha),
            'b' => ('f'..='j').contains(&linha),
            _ => false,
        };
    ok.then_some(PinoBb::Terminal { coluna, linha })
}

#[derive(Clone, Debug, PartialEq)]
enum Ponto {
    Placa(&'static str),
    Furo(String),
    Peca {
        wid: String,
        idx: usize,
        pino: &'static str,
    },
}

fn cmd(v: Value) -> Result<Comando, String> {
    serde_json::from_value(v).map_err(|e| format!("comando interno inválido: {e}"))
}

/// Converte o `diagram.json` e adiciona um ESP32 com a bancada importada.
pub fn importar(
    lab: &mut Laboratorio,
    diagrama: &str,
    nome: Option<&str>,
) -> Result<Relatorio, String> {
    let v: Value =
        serde_json::from_str(diagrama).map_err(|e| format!("diagram.json inválido: {e}"))?;
    let partes = v
        .get("parts")
        .and_then(Value::as_array)
        .ok_or("não é um diagram.json do Wokwi: falta a lista 'parts'")?;
    let ligacoes = v
        .get("connections")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut avisos: Vec<String> = vec![];
    if let Some(ver) = v.get("version").and_then(Value::as_u64) {
        if ver != 1 {
            avisar(
                &mut avisos,
                format!("diagram.json versão {ver}; o importador conhece a versão 1"),
            );
        }
    }

    // 1. Peças: placa, protoboard, peças com equivalente e sem equivalente.
    let mut nao_importadas = vec![];
    let mut ignoradas: HashMap<String, String> = HashMap::new();
    let mut placa: Option<String> = None;
    let mut tipo_placa: &'static str = "esp32-devkit-v1";
    let mut protoboard: Option<String> = None;
    let mut convertidas: Vec<(String, String, Conversao, i32)> = vec![];
    for p in partes {
        let (Some(id), Some(tipo)) = (
            p.get("id").and_then(Value::as_str),
            p.get("type").and_then(Value::as_str),
        ) else {
            avisar(&mut avisos, format!("peça sem id ou type ignorada: {p}"));
            continue;
        };
        let attrs = p
            .get("attrs")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some((_, nosso, aprox)) = PLACAS.iter().find(|(w, _, _)| *w == tipo) {
            if placa.is_none() {
                placa = Some(id.to_string());
                tipo_placa = nosso;
                if let Some(como) = aprox {
                    avisar(
                        &mut avisos,
                        format!("placa {tipo} tratada como {como}: ligações a pinos que ela não tem ficam de fora"),
                    );
                }
            } else {
                nao_importadas.push(format!("{id} ({tipo}, segunda placa)"));
                ignoradas.insert(
                    id.into(),
                    "só a primeira placa vira o microcontrolador importado".into(),
                );
            }
            continue;
        }
        if PROTOBOARDS.contains(&tipo) {
            if protoboard.is_none() {
                protoboard = Some(id.to_string());
            } else {
                nao_importadas.push(format!("{id} ({tipo}, segunda protoboard)"));
                ignoradas.insert(id.into(), "a bancada tem uma protoboard só".into());
            }
            continue;
        }
        match conversao(tipo, id, &attrs, &mut avisos) {
            Some(c) => {
                let rot = p.get("rotate").and_then(Value::as_f64).unwrap_or(0.0) as i32;
                convertidas.push((id.to_string(), tipo.to_string(), c, rot));
            }
            None => {
                nao_importadas.push(format!("{id} ({tipo})"));
                ignoradas.insert(id.into(), "peça sem equivalente no catálogo".into());
            }
        }
    }
    if placa.is_none() {
        avisar(
            &mut avisos,
            "o diagram.json não tem placa conhecida (ESP32, ESP32-S3/C3/C6, Arduino Uno/Nano/Mega, Pi Pico); foi criado um ESP32 DevKit V1 vazio".into(),
        );
    }

    // 2. Deslocamento de colunas se a protoboard do Wokwi for maior que a nossa.
    let colunas: Vec<u32> = ligacoes
        .iter()
        .filter_map(Value::as_array)
        .flat_map(|l| l.iter().take(2).filter_map(Value::as_str))
        .filter_map(|s| s.split_once(':'))
        .filter(|(dono, _)| Some(*dono) == protoboard.as_deref())
        .filter_map(|(_, pino)| match ler_pino_bb(pino) {
            Some(PinoBb::Terminal { coluna, .. }) => Some(coluna),
            _ => None,
        })
        .collect();
    let mut desloc = 0;
    if let (Some(&mi), Some(&ma)) = (colunas.iter().min(), colunas.iter().max()) {
        if ma > COLUNAS_PROTOBOARD && ma - mi < COLUNAS_PROTOBOARD {
            desloc = mi - 1;
            avisar(
                &mut avisos,
                format!(
                    "a protoboard do Wokwi é maior que a nossa (30 colunas): colunas {mi}–{ma} viraram {}–{}",
                    mi - desloc,
                    ma - desloc
                ),
            );
        }
    }

    // 3. Pontos de cada ligação.
    let resolver = |s: &str, avisos: &mut Vec<String>| -> Option<Ponto> {
        let Some((dono, pino)) = s.split_once(':') else {
            avisar(avisos, format!("ponto '{s}' inválido; ligação ignorada"));
            return None;
        };
        if dono.starts_with('$') {
            let m = if dono == "$serialMonitor" {
                "ligações ao $serialMonitor ignoradas (o emulador tem monitor serial próprio)"
                    .to_string()
            } else {
                format!("ligações a {dono} ignoradas")
            };
            avisar(avisos, m);
            return None;
        }
        if Some(dono) == placa.as_deref() {
            return match pino_da_placa(tipo_placa, pino) {
                Some(p) => Some(Ponto::Placa(p)),
                None => {
                    let nome_placa = laboratorio::catalogo::tipo_dispositivo(tipo_placa)
                        .map(|t| t.nome)
                        .unwrap_or(tipo_placa);
                    avisar(
                        avisos,
                        format!("o {nome_placa} não tem o pino '{pino}' ({s}); ligação ignorada"),
                    );
                    None
                }
            };
        }
        if Some(dono) == protoboard.as_deref() {
            return match ler_pino_bb(pino) {
                Some(PinoBb::Terminal { coluna, linha }) => {
                    let c = coluna.saturating_sub(desloc);
                    if (1..=COLUNAS_PROTOBOARD).contains(&c) {
                        Some(Ponto::Furo(format!("{linha}{c}")))
                    } else {
                        avisar(avisos, format!("{s}: coluna {coluna} fora da protoboard de 30 colunas; ligação ignorada"));
                        None
                    }
                }
                Some(PinoBb::Trilha { lado, sinal, n }) => {
                    // Cada trilha inteira é um nó: qualquer coluna serve.
                    let c = n.clamp(1, COLUNAS_PROTOBOARD);
                    Some(Ponto::Furo(format!("{lado}{sinal}{c}")))
                }
                None => {
                    avisar(
                        avisos,
                        format!(
                            "furo '{pino}' da protoboard do Wokwi não entendido; ligação ignorada"
                        ),
                    );
                    None
                }
            };
        }
        if let Some((wid, _, c, _)) = convertidas.iter().find(|(w, ..)| w == dono) {
            let achado = c
                .pinos
                .iter()
                .find(|(w, ..)| *w == pino)
                .or_else(|| c.pinos.iter().find(|(w, ..)| w.eq_ignore_ascii_case(pino)));
            if let Some((_, idx, nosso)) = achado {
                return Some(Ponto::Peca {
                    wid: wid.clone(),
                    idx: *idx,
                    pino: nosso,
                });
            }
            match c
                .sem_equivalente
                .iter()
                .find(|(w, _)| w.eq_ignore_ascii_case(pino))
            {
                Some((_, motivo)) => avisar(avisos, format!("{s}: {motivo}; ligação ignorada")),
                None => avisar(
                    avisos,
                    format!("{dono} não tem o pino '{pino}'; ligação ignorada"),
                ),
            }
            return None;
        }
        match ignoradas.get(dono) {
            Some(motivo) => avisar(avisos, format!("ligações de {dono} ignoradas ({motivo})")),
            None => avisar(
                avisos,
                format!("a ligação cita '{dono}', que não está em parts; ignorada"),
            ),
        }
        None
    };

    // 4. Encaixes ($bb) e fios.
    let mut encaixes: BTreeMap<(String, usize), BTreeMap<String, String>> = BTreeMap::new();
    let mut fios: Vec<(Ponto, Ponto, Option<String>)> = vec![];
    for l in &ligacoes {
        let Some(arr) = l.as_array() else {
            avisar(&mut avisos, format!("ligação inválida ignorada: {l}"));
            continue;
        };
        let (Some(a), Some(b)) = (
            arr.first().and_then(Value::as_str),
            arr.get(1).and_then(Value::as_str),
        ) else {
            avisar(&mut avisos, format!("ligação inválida ignorada: {l}"));
            continue;
        };
        let cor = arr.get(2).and_then(Value::as_str).unwrap_or("");
        let na_protoboard = arr
            .get(3)
            .and_then(Value::as_array)
            .is_some_and(|r| r.iter().any(|x| x.as_str() == Some("$bb")));
        let (Some(pa), Some(pb)) = (resolver(a, &mut avisos), resolver(b, &mut avisos)) else {
            continue;
        };
        if na_protoboard {
            let par = match (&pa, &pb) {
                (Ponto::Peca { wid, idx, pino }, Ponto::Furo(f))
                | (Ponto::Furo(f), Ponto::Peca { wid, idx, pino }) => {
                    Some(((wid.clone(), *idx), *pino, f.clone()))
                }
                _ => None,
            };
            if let Some((chave, pino, furo)) = par {
                let e = encaixes.entry(chave).or_default();
                match e.get(pino) {
                    None => {
                        e.insert(pino.to_string(), furo);
                    }
                    Some(f) if *f == furo => {}
                    // Botão do Wokwi tem 2 pernas por contato; a nossa peça tem 1: a outra
                    // perna vira um fio até o furo.
                    Some(_) => fios.push((pa, pb, None)),
                }
                continue;
            }
        }
        fios.push((pa, pb, cor_fio(cor)));
    }

    // 5. Cria o microcontrolador, as peças, os fios internos e os fios.
    let mut d = json!({"acao": "dispositivo_adicionar", "tipo": tipo_placa});
    if let Some(n) = nome.filter(|n| !n.trim().is_empty()) {
        d["nome"] = json!(n);
    }
    let r = aplicar(lab, cmd(d)?)?;
    let disp = r.dados["id"]
        .as_str()
        .ok_or("dispositivo criado sem id")?
        .to_string();

    let mut ids: HashMap<(String, usize), String> = HashMap::new();
    let mut pecas = vec![];
    let mut n_encaixes = 0;
    for (wid, tipo, c, rot) in &convertidas {
        let mut criados = vec![];
        for (idx, comp) in c.componentes.iter().enumerate() {
            let enc = encaixes.get(&(wid.clone(), idx)).cloned();
            let mut pedido = json!({
                "acao": "peca_adicionar", "dispositivo": disp, "tipo": comp.tipo,
                "propriedades": comp.propriedades,
            });
            if *rot != 0 && idx == 0 {
                pedido["rotacao"] = json!(rot);
            }
            if let Some(e) = &enc {
                pedido["encaixe"] = json!(e);
            }
            let r = match aplicar(lab, cmd(pedido.clone())?) {
                Ok(r) => {
                    n_encaixes += enc.as_ref().map_or(0, BTreeMap::len);
                    r
                }
                Err(e) if enc.is_some() => {
                    avisar(
                        &mut avisos,
                        format!("{wid}: encaixe na protoboard recusado ({e}); a peça ficou solta"),
                    );
                    pedido.as_object_mut().unwrap().remove("encaixe");
                    aplicar(lab, cmd(pedido)?)?
                }
                Err(e) => return Err(format!("{wid} ({tipo}): {e}")),
            };
            let id = r.dados["id"].as_str().unwrap_or_default().to_string();
            ids.insert((wid.clone(), idx), id.clone());
            criados.push(id);
        }
        pecas.push(PecaImportada {
            origem: format!("{wid} ({tipo})"),
            ids: criados,
        });
    }

    let texto = |p: &Ponto| -> String {
        match p {
            Ponto::Placa(x) => format!("placa:{x}"),
            Ponto::Furo(f) => format!("protoboard:{f}"),
            Ponto::Peca { wid, idx, pino } => {
                format!(
                    "{}:{pino}",
                    ids.get(&(wid.clone(), *idx)).cloned().unwrap_or_default()
                )
            }
        }
    };
    let mut todos: Vec<(String, String, Option<String>)> = vec![];
    for (wid, _, c, _) in &convertidas {
        for ((ia, pa), (ib, pb)) in c.internos {
            let a = Ponto::Peca {
                wid: wid.clone(),
                idx: *ia,
                pino: pa,
            };
            let b = Ponto::Peca {
                wid: wid.clone(),
                idx: *ib,
                pino: pb,
            };
            todos.push((texto(&a), texto(&b), None));
        }
    }
    for (a, b, cor) in &fios {
        todos.push((texto(a), texto(b), cor.clone()));
    }
    let mut n_fios = 0;
    for (de, para, cor) in todos {
        let mut pedido = json!({"acao": "fio_ligar", "dispositivo": disp, "de": de, "para": para});
        if let Some(c) = cor {
            pedido["cor"] = json!(c);
        }
        match aplicar(lab, cmd(pedido)?) {
            Ok(_) => n_fios += 1,
            Err(e) => avisar(&mut avisos, format!("fio {de} → {para} não criado: {e}")),
        }
    }

    Ok(Relatorio {
        formato: "Wokwi",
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

    #[test]
    fn pinos_da_protoboard_do_wokwi() {
        assert!(matches!(
            ler_pino_bb("10t.a"),
            Some(PinoBb::Terminal {
                coluna: 10,
                linha: 'a'
            })
        ));
        assert!(matches!(
            ler_pino_bb("3b.j"),
            Some(PinoBb::Terminal {
                coluna: 3,
                linha: 'j'
            })
        ));
        assert!(ler_pino_bb("3t.j").is_none());
        assert!(matches!(
            ler_pino_bb("bn.25"),
            Some(PinoBb::Trilha {
                lado: 'b',
                sinal: '-',
                n: 25
            })
        ));
        assert!(ler_pino_bb("xyz").is_none());
    }

    #[test]
    fn pinos_das_outras_placas_do_wokwi() {
        assert_eq!(pino_da_placa("arduino-uno", "13"), Some("D13"));
        assert_eq!(pino_da_placa("arduino-uno", "GND.1"), Some("GND"));
        assert_eq!(pino_da_placa("arduino-uno", "GND.2"), Some("GND2"));
        assert_eq!(pino_da_placa("arduino-uno", "A0"), Some("A0"));
        assert_eq!(pino_da_placa("arduino-uno", "3.3V"), Some("3V3"));
        assert_eq!(pino_da_placa("raspberry-pi-pico", "GP15"), Some("GP15"));
        assert_eq!(pino_da_placa("raspberry-pi-pico", "GND.7"), Some("GND7"));
        assert_eq!(pino_da_placa("esp32-s3-devkitc-1", "4"), Some("GPIO4"));
        assert_eq!(pino_da_placa("arduino-mega", "53"), Some("D53"));
        assert_eq!(pino_da_placa("arduino-uno", "XYZ"), None);
    }

    #[test]
    fn diagrama_do_uno_vira_arduino_uno_com_led_no_13() {
        let diagrama = r#"{"version":1,"parts":[
            {"type":"wokwi-arduino-uno","id":"uno","top":0,"left":0,"attrs":{}},
            {"type":"wokwi-led","id":"led1","top":0,"left":0,"attrs":{"color":"red"}}],
          "connections":[["uno:13","led1:A","green",[]],["led1:C","uno:GND.1","black",[]]]}"#;
        let mut lab = Laboratorio::novo("t");
        let r = importar(&mut lab, diagrama, None).unwrap();
        let d = lab.dispositivo(&r.dispositivo).unwrap();
        assert_eq!(d.tipo, "arduino-uno");
        let pontos: Vec<(&str, &str)> = lab
            .fios
            .iter()
            .map(|f| (f.de.as_str(), f.para.as_str()))
            .collect();
        assert!(
            pontos
                .iter()
                .any(|(a, b)| *a == "placa:D13" || *b == "placa:D13"),
            "{pontos:?} {:?}",
            r.avisos
        );
        assert!(
            pontos
                .iter()
                .any(|(a, b)| *a == "placa:GND" || *b == "placa:GND"),
            "{pontos:?}"
        );
    }

    #[test]
    fn pinos_da_placa() {
        assert_eq!(pino_esp("D2"), Some("GPIO2"));
        assert_eq!(pino_esp("GND.1"), Some("GND"));
        assert_eq!(pino_esp("GND.2"), Some("GND2"));
        assert_eq!(pino_esp("GND.3"), Some("GND"));
        assert_eq!(pino_esp("VP"), Some("GPIO36"));
        assert_eq!(pino_esp("TX0"), Some("GPIO1"));
        assert_eq!(pino_esp("TX"), Some("GPIO1"));
        assert_eq!(pino_esp("5V"), Some("VIN"));
        assert_eq!(pino_esp("34"), Some("GPIO34"));
        assert_eq!(pino_esp("CLK"), None);
    }

    #[test]
    fn valores_e_cores() {
        assert_eq!(ohms("220"), Some(220.0));
        assert_eq!(ohms("4.7k"), Some(4700.0));
        assert_eq!(ohms("1M"), Some(1e6));
        assert_eq!(ohms("10kΩ"), Some(10_000.0));
        assert_eq!(ohms("abc"), None);
        assert_eq!(cor_fio("green").as_deref(), Some("verde"));
        assert_eq!(cor_fio("#ff0000").as_deref(), Some("vermelho"));
        assert_eq!(cor_fio("#000").as_deref(), Some("preto"));
        assert_eq!(cor_fio(""), None);
        assert_eq!(cor_fio("brown"), None);
    }
}
