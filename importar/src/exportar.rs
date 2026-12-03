//! Exportação da bancada de um microcontrolador:
//!
//! - **Wokwi** (`diagram.json`, formato público): ida e volta com o importador — o que sai daqui
//!   entra de novo em [`crate::wokwi::importar`] com as mesmas peças, encaixes e fios.
//! - **KiCad** (netlist `.net`, S-expression do KiCad 6+): componentes e redes calculadas pela
//!   ligação elétrica real (fios, furos da protoboard, trilhas, pernas encaixadas). Abre em
//!   Pcbnew para desenhar a placa de circuito impresso. Os componentes saem sem símbolo de
//!   biblioteca; os footprints só existem para LED, resistor e botão.
//!
//! Não altera o laboratório. Peça sem equivalente no formato de destino (LDR no Wokwi) entra em
//! `avisos`, não some em silêncio.

use laboratorio::catalogo::{tipo_dispositivo, tipo_peca, Furo};
use laboratorio::{Laboratorio, Peca};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Exportado {
    pub formato: &'static str,
    pub dispositivo: String,
    /// Extensão do arquivo (`json` ou `net`).
    pub extensao: &'static str,
    pub pecas: usize,
    pub fios: usize,
    pub avisos: Vec<String>,
    pub conteudo: String,
}

impl Exportado {
    pub fn mensagem(&self) -> String {
        let mut m = format!(
            "{} exportado de {}: {} peça(s), {} fio(s)",
            self.formato, self.dispositivo, self.pecas, self.fios
        );
        if !self.avisos.is_empty() {
            m += &format!(". {} aviso(s) em dados.avisos", self.avisos.len());
        }
        m
    }
}

/// Formatos aceitos por `laboratorio_exportar`.
pub fn exportar(
    lab: &Laboratorio,
    formato: &str,
    dispositivo: Option<&str>,
) -> Result<Exportado, String> {
    let f = formato.trim().to_lowercase();
    let escrever: fn(&Laboratorio, &str) -> Result<Exportado, String> = match f.as_str() {
        "wokwi" => wokwi,
        "kicad" | "netlist" => kicad,
        outro => {
            return Err(format!(
                "formato '{outro}' não suportado para exportar; use wokwi (diagram.json) ou kicad (netlist .net)"
            ))
        }
    };
    let disp = escolher(lab, dispositivo)?;
    escrever(lab, &disp)
}

/// Dispositivo com bancada: o pedido, ou o único que existe.
fn escolher(lab: &Laboratorio, pedido: Option<&str>) -> Result<String, String> {
    let com_bancada: Vec<&str> = lab
        .dispositivos
        .iter()
        .filter(|d| tipo_dispositivo(&d.tipo).is_some_and(|t| t.bancada))
        .map(|d| d.id.as_str())
        .collect();
    match pedido.filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            if com_bancada.contains(&p) {
                Ok(p.to_string())
            } else {
                Err(format!(
                    "'{p}' não é um microcontrolador com bancada; opções: {}",
                    if com_bancada.is_empty() {
                        "nenhuma".to_string()
                    } else {
                        com_bancada.join(", ")
                    }
                ))
            }
        }
        None => match com_bancada.as_slice() {
            [] => Err("o laboratório não tem nenhum microcontrolador para exportar".into()),
            [um] => Ok(um.to_string()),
            varios => Err(format!(
                "há {} microcontroladores; informe 'dispositivo' ({})",
                varios.len(),
                varios.join(", ")
            )),
        },
    }
}

fn num_txt(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn prop_txt(p: &Peca, k: &str) -> Option<String> {
    match p.propriedades.get(k)? {
        Value::Number(n) => Some(num_txt(n.as_f64()?)),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

// ───────────────────────────── Wokwi ─────────────────────────────

/// (tipo Wokwi, pinos nosso → Wokwi).
fn tipo_wokwi(tipo: &str) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    Some(match tipo {
        "led" => ("wokwi-led", &[("A", "A"), ("K", "C")]),
        "resistor" => ("wokwi-resistor", &[("1", "1"), ("2", "2")]),
        "botao" => ("wokwi-pushbutton", &[("1", "1.l"), ("2", "2.l")]),
        "potenciometro" => (
            "wokwi-potentiometer",
            &[("GND", "GND"), ("SIG", "SIG"), ("VCC", "VCC")],
        ),
        "buzzer" => ("wokwi-buzzer", &[("-", "1"), ("+", "2")]),
        "led-rgb" => (
            "wokwi-rgb-led",
            &[("R", "R"), ("G", "G"), ("B", "B"), ("COM", "COM")],
        ),
        "dht22" => (
            "wokwi-dht22",
            &[("VCC", "VCC"), ("SDA", "SDA"), ("NC", "NC"), ("GND", "GND")],
        ),
        "ssd1306" => (
            "board-ssd1306",
            &[
                ("GND", "GND"),
                ("VCC", "VCC"),
                ("SCL", "SCL"),
                ("SDA", "SDA"),
            ],
        ),
        "hc-sr04" => (
            "wokwi-hc-sr04",
            &[
                ("VCC", "VCC"),
                ("TRIG", "TRIG"),
                ("ECHO", "ECHO"),
                ("GND", "GND"),
            ],
        ),
        "servo" => (
            "wokwi-servo",
            &[("GND", "GND"), ("V+", "V+"), ("PWM", "PWM")],
        ),
        "rele" => (
            "wokwi-relay-module",
            &[("VCC", "VCC"), ("GND", "GND"), ("IN", "IN")],
        ),
        _ => return None,
    })
}

fn atributos_wokwi(p: &Peca) -> Map<String, Value> {
    let mut a = Map::new();
    let mut s = |k: &str, v: String| {
        a.insert(k.to_string(), json!(v));
    };
    match p.tipo.as_str() {
        "led" => {
            let c = match prop_txt(p, "cor").as_deref() {
                Some("verde") => "green",
                Some("azul") => "blue",
                Some("amarelo") => "yellow",
                Some("branco") => "white",
                _ => "red",
            };
            s("color", c.into());
        }
        "resistor" => {
            if let Some(o) = prop_txt(p, "ohms") {
                s("value", o);
            }
        }
        "botao" => {
            if p.propriedades.get("bounce_ms").and_then(Value::as_f64) == Some(0.0) {
                s("bounce", "0".into());
            }
        }
        "potenciometro" => {
            if let Some(pos) = p.propriedades.get("posicao").and_then(Value::as_f64) {
                s("value", num_txt((pos * 10230.0).round() / 10.0));
            }
        }
        "led-rgb" => {
            let c = if prop_txt(p, "comum").as_deref() == Some("catodo") {
                "cathode"
            } else {
                "anode"
            };
            s("common", c.into());
        }
        "dht22" => {
            if let Some(t) = prop_txt(p, "temperatura") {
                s("temperature", t);
            }
            if let Some(u) = prop_txt(p, "umidade") {
                s("humidity", u);
            }
        }
        "ssd1306" => {
            if let Some(e) = prop_txt(p, "endereco") {
                s("i2cAddress", e);
            }
        }
        "hc-sr04" => {
            if let Some(d) = prop_txt(p, "distancia_cm") {
                s("distance", d);
            }
        }
        _ => {}
    }
    a
}

fn cor_wokwi(c: &str) -> &'static str {
    match c {
        "vermelho" => "red",
        "preto" => "black",
        "amarelo" => "yellow",
        "verde" => "green",
        "azul" => "blue",
        "laranja" => "orange",
        "branco" => "white",
        "roxo" => "purple",
        "cinza" => "gray",
        _ => "",
    }
}

fn pino_placa_wokwi(p: &str) -> String {
    match p {
        "GPIO1" => "TX0".into(),
        "GPIO3" => "RX0".into(),
        "GPIO36" => "VP".into(),
        "GPIO39" => "VN".into(),
        "GND" => "GND.1".into(),
        "GND2" => "GND.2".into(),
        outro => match outro.strip_prefix("GPIO") {
            Some(n) => format!("D{n}"),
            None => outro.to_string(),
        },
    }
}

fn furo_wokwi(f: &Furo) -> String {
    match f {
        Furo::Terminal { linha, coluna } => {
            let metade = if *linha <= 'e' { 't' } else { 'b' };
            format!("{coluna}{metade}.{linha}")
        }
        Furo::Trilha {
            lado,
            sinal,
            coluna,
        } => {
            let t = match (lado, sinal) {
                ('t', '+') => "tp",
                ('t', _) => "tn",
                (_, '+') => "bp",
                _ => "bn",
            };
            format!("{t}.{coluna}")
        }
    }
}

/// Tabela de pinos (nome nosso, nome no Wokwi) de um tipo de peça.
type PinosWokwi = &'static [(&'static str, &'static str)];

pub fn wokwi(lab: &Laboratorio, disp: &str) -> Result<Exportado, String> {
    let mut avisos = vec![];
    let mut partes: Vec<Value> = vec![];
    let mut ligacoes: Vec<Value> = vec![];
    let mut ids: HashMap<String, (String, PinosWokwi)> = HashMap::new();
    let mut usados: BTreeSet<String> = ["esp".to_string(), "bb1".to_string()].into();
    let mut precisa_bb = false;
    let mut n_pecas = 0;

    let pecas: Vec<&Peca> = lab.pecas.iter().filter(|p| p.dispositivo == disp).collect();
    for (i, p) in pecas.iter().enumerate() {
        let Some((tipo, pinos)) = tipo_wokwi(&p.tipo) else {
            avisos.push(format!(
                "{} ({}): sem equivalente no Wokwi; não exportada e as ligações dela ficaram de fora",
                p.id, p.tipo
            ));
            continue;
        };
        let mut wid: String = p.id.chars().filter(|c| *c != '-').collect();
        while usados.contains(&wid) {
            wid.push('_');
        }
        usados.insert(wid.clone());
        let mut parte = json!({
            "type": tipo, "id": wid,
            "top": -150 - 90 * (i as i64 / 12), "left": 100 * (i as i64 % 12),
            "attrs": atributos_wokwi(p),
        });
        if p.rotacao != 0 {
            parte["rotate"] = json!(p.rotacao);
        }
        partes.push(parte);
        ids.insert(p.id.clone(), (wid, pinos));
        n_pecas += 1;
    }

    // Texto Wokwi de um ponto "placa:X", "protoboard:f" ou "<peça>:<pino>".
    let ponto = |s: &str, precisa_bb: &mut bool| -> Option<String> {
        let (dono, pino) = s.split_once(':')?;
        match dono {
            "placa" => Some(format!("esp:{}", pino_placa_wokwi(pino))),
            "protoboard" => {
                *precisa_bb = true;
                Some(format!("bb1:{}", furo_wokwi(&Furo::ler(pino)?)))
            }
            id => {
                let (wid, pinos) = ids.get(id)?;
                let w = pinos.iter().find(|(n, _)| *n == pino)?.1;
                Some(format!("{wid}:{w}"))
            }
        }
    };

    for p in &pecas {
        for (pino, f) in &p.encaixe {
            let (Some(a), Some(b)) = (
                ponto(&format!("{}:{pino}", p.id), &mut precisa_bb),
                ponto(&format!("protoboard:{f}"), &mut precisa_bb),
            ) else {
                continue;
            };
            ligacoes.push(json!([a, b, "", ["$bb"]]));
        }
    }
    let mut n_fios = 0;
    for f in lab.fios.iter().filter(|f| f.dispositivo == disp) {
        match (
            ponto(&f.de, &mut precisa_bb),
            ponto(&f.para, &mut precisa_bb),
        ) {
            (Some(a), Some(b)) => {
                ligacoes.push(json!([a, b, cor_wokwi(&f.cor), []]));
                n_fios += 1;
            }
            _ => avisos.push(format!(
                "fio {} → {} não exportado: liga uma peça sem equivalente no Wokwi",
                f.de, f.para
            )),
        }
    }

    let mut todas = vec![
        json!({"type": "wokwi-esp32-devkit-v1", "id": "esp", "top": 0, "left": 0, "attrs": {}}),
    ];
    if precisa_bb {
        todas.push(json!({"type": "wokwi-breadboard-half", "id": "bb1", "top": 0, "left": 200, "attrs": {}}));
    }
    todas.extend(partes);
    let diagrama = json!({
        "version": 1,
        "author": "emulador-microcontrolador",
        "editor": "wokwi",
        "parts": todas,
        "connections": ligacoes,
        "dependencies": {},
    });
    Ok(Exportado {
        formato: "Wokwi",
        dispositivo: disp.to_string(),
        extensao: "json",
        pecas: n_pecas,
        fios: n_fios,
        avisos,
        conteudo: serde_json::to_string_pretty(&diagrama).map_err(|e| e.to_string())?,
    })
}

// ───────────────────────────── KiCad ─────────────────────────────

fn aspas(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn prefixo_kicad(tipo: &str) -> &'static str {
    match tipo {
        "led" | "led-rgb" => "D",
        "resistor" | "ldr" => "R",
        "botao" => "SW",
        "potenciometro" => "RV",
        "buzzer" => "BZ",
        "servo" => "M",
        "rele" => "K",
        _ => "U",
    }
}

fn footprint(tipo: &str) -> &'static str {
    match tipo {
        "led" => "LED_THT:LED_D5.0mm",
        "resistor" => "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
        "botao" => "Button_Switch_THT:SW_PUSH_6mm",
        _ => "",
    }
}

/// Número do pino no KiCad: ordem do catálogo (LED segue a convenção do KiCad: K = 1, A = 2).
fn numero_pino(tipo: &str, pino: &str) -> String {
    if tipo == "led" {
        return if pino == "K" { "1" } else { "2" }.into();
    }
    match tipo_peca(tipo).and_then(|t| t.pinos.iter().position(|p| *p == pino)) {
        Some(i) => (i + 1).to_string(),
        None => pino.to_string(),
    }
}

fn valor_ohms(o: f64) -> String {
    if o >= 1e6 && (o / 1e6).fract() == 0.0 {
        format!("{}M", o / 1e6)
    } else if o >= 1e3 && (o / 1e3).fract() == 0.0 {
        format!("{}k", o / 1e3)
    } else if o >= 1e3 {
        format!("{}k", (o / 1e2).round() / 10.0)
    } else {
        num_txt(o)
    }
}

struct Uf(Vec<usize>);
impl Uf {
    fn raiz(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut c = x;
        while self.0[c] != r {
            let n = self.0[c];
            self.0[c] = r;
            c = n;
        }
        r
    }
    fn unir(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.raiz(a), self.raiz(b));
        self.0[ra] = rb;
    }
}

pub fn kicad(lab: &Laboratorio, disp: &str) -> Result<Exportado, String> {
    let d = lab.dispositivo(disp).ok_or("dispositivo não existe")?;
    let mut avisos = vec![];
    let pecas: Vec<&Peca> = lab.pecas.iter().filter(|p| p.dispositivo == disp).collect();

    // Referências: a placa é U1.
    let mut contagem: BTreeMap<&str, u32> = BTreeMap::new();
    *contagem.entry("U").or_default() += 1;
    let mut refs: HashMap<&str, String> = HashMap::new();
    for p in &pecas {
        let pre = prefixo_kicad(&p.tipo);
        let n = contagem.entry(pre).or_default();
        *n += 1;
        refs.insert(&p.id, format!("{pre}{n}"));
    }

    // Nós elétricos.
    let mut chaves: Vec<String> = vec![];
    let mut indice: HashMap<String, usize> = HashMap::new();
    let mut chave = |s: String| -> usize {
        *indice.entry(s.clone()).or_insert_with(|| {
            chaves.push(s);
            chaves.len() - 1
        })
    };
    let mut ligacoes: Vec<(usize, usize)> = vec![];
    let no = |s: &str| -> Option<String> {
        let (dono, pino) = s.split_once(':')?;
        Some(match dono {
            "placa" => format!("placa:{}", if pino == "GND2" { "GND" } else { pino }),
            "protoboard" => format!("furo:{}", Furo::ler(pino)?.no()),
            id => format!("peca:{id}:{pino}"),
        })
    };
    for p in &pecas {
        for (pino, f) in &p.encaixe {
            if let (Some(a), Some(b)) = (
                no(&format!("{}:{pino}", p.id)),
                no(&format!("protoboard:{f}")),
            ) {
                let (ia, ib) = (chave(a), chave(b));
                ligacoes.push((ia, ib));
            }
        }
    }
    let mut n_fios = 0;
    for f in lab.fios.iter().filter(|f| f.dispositivo == disp) {
        if let (Some(a), Some(b)) = (no(&f.de), no(&f.para)) {
            let (ia, ib) = (chave(a), chave(b));
            ligacoes.push((ia, ib));
            n_fios += 1;
        }
    }
    // Pinos que existem mesmo sem ligação (para a lista de componentes não depender disto).
    let mut uf = Uf((0..chaves.len()).collect());
    for (a, b) in ligacoes {
        uf.unir(a, b);
    }

    let mut redes: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (i, c) in chaves.iter().enumerate() {
        if c.starts_with("furo:") {
            continue;
        }
        let r = uf.raiz(i);
        redes.entry(r).or_default().push(c.clone());
    }

    // Nome e nós de cada rede.
    struct Rede {
        nome: String,
        nos: Vec<(String, String, String)>, // (ref, número do pino, função)
    }
    let mut finais: Vec<Rede> = vec![];
    for (_, mut membros) in redes {
        membros.sort();
        membros.dedup();
        let mut nos = vec![];
        let mut nome_placa: Option<String> = None;
        for m in &membros {
            if let Some(pino) = m.strip_prefix("placa:") {
                nos.push(("U1".to_string(), pino.to_string(), pino.to_string()));
                let n = match pino {
                    "GND" => Some("GND".to_string()),
                    "3V3" => Some("+3V3".to_string()),
                    "VIN" => Some("+5V".to_string()),
                    p if p.starts_with("GPIO") => Some(p.to_string()),
                    _ => None,
                };
                // GND e alimentação ganham do GPIO.
                let forte = matches!(pino, "GND" | "3V3" | "VIN");
                if (nome_placa.is_none() || forte) && n.is_some() {
                    nome_placa = n;
                }
            } else if let Some(r) = m.strip_prefix("peca:") {
                let (id, pino) = r.split_once(':').unwrap_or((r, ""));
                let tipo = pecas
                    .iter()
                    .find(|p| p.id == id)
                    .map_or("", |p| p.tipo.as_str());
                if let Some(rf) = refs.get(id) {
                    nos.push((rf.clone(), numero_pino(tipo, pino), pino.to_string()));
                }
            }
        }
        if nos.len() < 2 {
            continue;
        }
        let nome = nome_placa.unwrap_or_else(|| {
            let (rf, _, fun) = &nos[0];
            format!("Net-({rf}-{fun})")
        });
        finais.push(Rede { nome, nos });
    }
    finais.sort_by(|a, b| a.nome.cmp(&b.nome));
    // Duas redes com o mesmo nome (dois GPIO2 em redes separadas não acontece; trilhas
    // diferentes com GND sim): o KiCad as juntaria. Sufixo para mantê-las separadas.
    let mut vistos: HashMap<String, u32> = HashMap::new();
    for r in &mut finais {
        let n = vistos.entry(r.nome.clone()).or_default();
        *n += 1;
        if *n > 1 {
            r.nome = format!("{}-{}", r.nome, n);
        }
    }

    let mut s = String::new();
    s += "(export (version \"E\")\n";
    s += &format!(
        "  (design\n    (source {})\n    (tool \"emulador-microcontrolador {}\"))\n",
        aspas(&format!("{} / {}", lab.nome, d.nome)),
        env!("CARGO_PKG_VERSION")
    );
    s += "  (components\n";
    s += &format!(
        "    (comp (ref \"U1\") (value {}) (libsource (lib \"emulador\") (part \"ESP32_DevKit_V1\") (description \"ESP32 DevKit V1 (30 pinos)\")) (tstamp \"00000001\"))\n",
        aspas("ESP32 DevKit V1")
    );
    for (i, p) in pecas.iter().enumerate() {
        let rf = &refs[p.id.as_str()];
        let valor = match p.tipo.as_str() {
            "resistor" => p
                .propriedades
                .get("ohms")
                .and_then(Value::as_f64)
                .map(valor_ohms)
                .unwrap_or_else(|| "220".into()),
            "led" | "led-rgb" => prop_txt(p, "cor")
                .or_else(|| prop_txt(p, "comum"))
                .unwrap_or_else(|| p.tipo.clone()),
            t => tipo_peca(t).map_or(t.to_string(), |x| x.nome.to_string()),
        };
        let fp = footprint(&p.tipo);
        s += &format!("    (comp (ref {}) (value {})", aspas(rf), aspas(&valor));
        if !fp.is_empty() {
            s += &format!(" (footprint {})", aspas(fp));
        }
        s += &format!(
            " (libsource (lib \"emulador\") (part {}) (description {})) (tstamp \"{:08x}\"))\n",
            aspas(&p.tipo),
            aspas(&p.id),
            i + 2
        );
    }
    s += "  )\n  (nets\n";
    for (i, r) in finais.iter().enumerate() {
        s += &format!("    (net (code \"{}\") (name {})", i + 1, aspas(&r.nome));
        for (rf, n, f) in &r.nos {
            s += &format!(
                "\n      (node (ref {}) (pin {}) (pinfunction {}))",
                aspas(rf),
                aspas(n),
                aspas(f)
            );
        }
        s += ")\n";
    }
    s += "  ))\n";
    if finais.is_empty() {
        avisos.push("nenhuma rede com dois ou mais pinos: a bancada não tem ligações".into());
    }
    Ok(Exportado {
        formato: "KiCad (netlist)",
        dispositivo: disp.to_string(),
        extensao: "net",
        pecas: pecas.len(),
        fios: n_fios,
        avisos,
        conteudo: s,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use laboratorio::{aplicar, Comando};

    fn lab_exemplo() -> Laboratorio {
        let mut lab = Laboratorio::novo("exemplo");
        let mut c = |v: Value| {
            aplicar(&mut lab, serde_json::from_value::<Comando>(v).unwrap()).unwrap();
        };
        c(json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1","nome":"placa"}));
        c(
            json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"led","propriedades":{"cor":"verde"},"encaixe":{"A":"e12","K":"e13"}}),
        );
        c(
            json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"resistor","propriedades":{"ohms":4700},"encaixe":{"1":"c13","2":"c17"}}),
        );
        c(
            json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GPIO2","para":"protoboard:a12","cor":"verde"}),
        );
        c(
            json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"protoboard:a17","para":"protoboard:t-1"}),
        );
        c(
            json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"protoboard:t-2","para":"placa:GND"}),
        );
        lab
    }

    #[test]
    fn wokwi_tem_pecas_encaixes_e_fios() {
        let lab = lab_exemplo();
        let e = exportar(&lab, "wokwi", None).unwrap();
        let v: Value = serde_json::from_str(&e.conteudo).unwrap();
        let tipos: Vec<&str> = v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            tipos,
            [
                "wokwi-esp32-devkit-v1",
                "wokwi-breadboard-half",
                "wokwi-led",
                "wokwi-resistor"
            ]
        );
        let l = v["connections"].as_array().unwrap();
        assert!(
            l.contains(&json!(["led1:A", "bb1:12t.e", "", ["$bb"]])),
            "{l:?}"
        );
        assert!(l.contains(&json!(["led1:C", "bb1:13t.e", "", ["$bb"]])));
        assert!(l.contains(&json!(["esp:D2", "bb1:12t.a", "green", []])));
        assert!(l.contains(&json!(["bb1:tn.2", "esp:GND.1", "black", []])));
        assert_eq!(e.pecas, 2);
        assert_eq!(e.fios, 3);
    }

    #[test]
    fn wokwi_ida_e_volta() {
        let lab = lab_exemplo();
        let e = exportar(&lab, "wokwi", Some("esp32-1")).unwrap();
        let mut volta = Laboratorio::novo("volta");
        let fonte = crate::ler("wokwi", None, Some(&e.conteudo)).unwrap();
        let r = crate::importar(&mut volta, fonte).unwrap();
        assert!(r.nao_importadas.is_empty() && r.avisos.is_empty(), "{r:?}");
        // Mesmas peças (tipo, propriedades, encaixe) e mesmos fios (pontos e cor).
        let norm_pecas = |l: &Laboratorio| {
            let mut v: Vec<_> = l
                .pecas
                .iter()
                .map(|p| {
                    (
                        p.id.clone(),
                        p.tipo.clone(),
                        serde_json::to_string(&p.propriedades).unwrap(),
                        p.encaixe.clone(),
                    )
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(norm_pecas(&lab), norm_pecas(&volta));
        let norm_fios = |l: &Laboratorio| {
            let mut v: Vec<_> = l
                .fios
                .iter()
                .map(|f| (f.de.clone(), f.para.clone(), f.cor.clone()))
                .collect();
            v.sort();
            v
        };
        assert_eq!(norm_fios(&lab), norm_fios(&volta));
    }

    #[test]
    fn wokwi_peca_sem_equivalente_vira_aviso() {
        let mut lab = lab_exemplo();
        aplicar(
            &mut lab,
            serde_json::from_value::<Comando>(
                json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"ldr"}),
            )
            .unwrap(),
        )
        .unwrap();
        aplicar(
            &mut lab,
            serde_json::from_value::<Comando>(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"ldr-1:1","para":"placa:3V3"})).unwrap(),
        )
        .unwrap();
        let e = exportar(&lab, "wokwi", None).unwrap();
        assert!(
            e.avisos.iter().any(|a| a.contains("ldr-1")),
            "{:?}",
            e.avisos
        );
        assert!(
            e.avisos.iter().any(|a| a.contains("não exportado")),
            "{:?}",
            e.avisos
        );
    }

    #[test]
    fn kicad_redes_pela_ligacao_eletrica() {
        let lab = lab_exemplo();
        let e = exportar(&lab, "kicad", None).unwrap();
        let n = &e.conteudo;
        assert!(n.starts_with("(export (version \"E\")"), "{n}");
        assert!(
            n.contains("(comp (ref \"D1\") (value \"verde\") (footprint \"LED_THT:LED_D5.0mm\")"),
            "{n}"
        );
        assert!(n.contains("(comp (ref \"R1\") (value \"4.7k\")"), "{n}");
        // GPIO2 → furo a12 (coluna do ânodo): rede GPIO2 com U1 e o ânodo D1 (pino 2).
        let i = n.find("(name \"GPIO2\")").expect("rede GPIO2");
        let trecho = &n[i..n[i..].find("\n    (net").map_or(n.len(), |f| i + f)];
        assert!(trecho.contains("(ref \"U1\") (pin \"GPIO2\")"), "{trecho}");
        assert!(trecho.contains("(ref \"D1\") (pin \"2\")"), "{trecho}");
        // Cátodo, resistor 1 (coluna 13): rede sem nome de pino da placa.
        assert!(
            n.contains("(name \"Net-(D1-K)\")") || n.contains("(name \"Net-(R1-1)\")"),
            "{n}"
        );
        // Resistor 2 está em a17 → trilha t-1, que é ligada ao GND pela trilha t-2? Não: trilhas
        // diferentes (t-1 e t-2 são o mesmo nó "pb:t-"), então GND tem U1 e R1 pino 2.
        let g = n.find("(name \"GND\")").expect("rede GND");
        let trecho = &n[g..n[g..].find("\n    (net").map_or(n.len(), |f| g + f)];
        assert!(trecho.contains("(ref \"R1\") (pin \"2\")"), "{trecho}");
        assert_eq!(e.extensao, "net");
        // Parênteses balanceados.
        let abre = n.matches('(').count();
        let fecha = n.matches(')').count();
        assert_eq!(abre, fecha);
    }

    #[test]
    fn escolha_do_dispositivo_e_formato() {
        let mut lab = lab_exemplo();
        assert!(exportar(&lab, "svg", None)
            .unwrap_err()
            .contains("não suportado"));
        assert!(exportar(&lab, "wokwi", Some("roteador-9")).is_err());
        aplicar(
            &mut lab,
            serde_json::from_value::<Comando>(
                json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"}),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(exportar(&lab, "wokwi", None)
            .unwrap_err()
            .contains("informe 'dispositivo'"));
        assert!(exportar(&Laboratorio::novo("v"), "wokwi", None).is_err());
    }
}
