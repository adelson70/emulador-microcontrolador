//! A bancada em execução: um microcontrolador ligado à netlist do laboratório.
//!
//! O laboratório (`laboratorio::circuito::nos`) dá os nós elétricos da bancada. Aqui cada nó vira
//! um nó do solver (`eletrica`), cada pino do chip vira um elemento de pino (saída quando o
//! firmware escreve, entrada quando lê), cada LED/resistor/botão/pot/LDR/NTC vira elemento do
//! solver, e cada peça com protocolo (DHT22, SSD1306, HC-SR04…) vira um modelo de `pecas` com
//! os pinos ligados aos nós.
//!
//! O ciclo de `avancar_ate`: o chip anda uma fatia; os eventos de pino dessa fatia, os
//! temporizadores das peças e o rebote dos botões são processados em ordem de tempo; cada mudança
//! resolve o circuito e entrega os níveis novos ao chip (entradas) e às peças.

use crate::mcu::{EventoModo, McuLigado, ModoMcu};
use eletrica::{Circuito, Cor, Id, ModoPino, Nivel as NivelE, No, Rebote};
use laboratorio::catalogo::{placa_de, TipoPlaca};
use laboratorio::Laboratorio;
use nucleo::{Estado, Instante, Nivel, PinoId};
use pecas::{EstadoVisual, EventoPeca, Nivel as NivelP, Peca, Saida};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};

/// Fatia do chip quando não há nada reagindo: eventos de pino chegam com até isto de atraso.
const FATIA_NORMAL_NS: u64 = 500_000;
/// Fatia com peça reativa em atividade: o atraso fica abaixo do tempo de resposta delas.
const FATIA_FINA_NS: u64 = 2_000;
/// Quanto tempo o modo fino dura depois de uma atividade num pino de peça reativa.
const JANELA_FINA_NS: u64 = 30_000_000;
/// Peça alimentada: diferença mínima entre VCC e GND.
const TENSAO_MINIMA: f64 = 2.4;
/// Pull-up dos módulos I2C e da linha do DHT22.
const PULL_UP_MODULO: f64 = 10_000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Papel {
    Alimentacao,
    Terra,
    Sinal,
    Nada,
}

fn papel(tipo: &str, pino: &str) -> Papel {
    match pino {
        "VCC" | "VDD" | "V+" => Papel::Alimentacao,
        "GND" | "VSS" | "-" => Papel::Terra,
        "NC" if tipo != "rele" => Papel::Nada,
        _ => Papel::Sinal,
    }
}

/// Peças que respondem ao chip com tempo apertado.
fn reativa(tipo: &str) -> bool {
    matches!(
        tipo,
        "dht22" | "hc-sr04" | "ssd1306" | "lcd1602-i2c" | "lcd2004-i2c" | "mpu6050" | "sdcard"
    )
}

fn precisa_pull_up(tipo: &str, pino: &str) -> bool {
    match tipo {
        "dht22" => pino == "SDA",
        "ssd1306" | "lcd1602-i2c" | "lcd2004-i2c" | "mpu6050" => pino == "SDA" || pino == "SCL",
        _ => false,
    }
}

/// Registro de uma UART extra, com o começo descartado quando passa de 256 KiB.
#[derive(Default)]
struct LogUart {
    base: u64,
    buf: Vec<u8>,
    cursor: u64,
}

impl LogUart {
    const MAXIMO: usize = 256 * 1024;

    fn anexar(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
        if self.buf.len() > Self::MAXIMO {
            let corte = self.buf.len() - Self::MAXIMO / 2;
            self.buf.drain(..corte);
            self.base += corte as u64;
        }
    }

    fn ler(&mut self, tudo: bool, desde: Option<u64>) -> (String, u64) {
        let fim = self.base + self.buf.len() as u64;
        let ini = match (desde, tudo) {
            (Some(d), _) => d,
            (None, true) => self.base,
            (None, false) => self.cursor,
        }
        .clamp(self.base, fim);
        let texto = String::from_utf8_lossy(&self.buf[(ini - self.base) as usize..]).into_owned();
        if desde.is_none() {
            self.cursor = fim;
        }
        (texto, fim)
    }
}

struct PinoPlaca {
    nome: String,
    pino: PinoId,
    id: Id,
    no: No,
    modo: ModoMcu,
    /// Último que mandei ao chip (entrada): `Some(Some(nivel))`, `Some(None)` = solto.
    aplicado: Option<Option<bool>>,
    adc: bool,
    adc_mv: Option<u32>,
    /// Tem peça reativa no mesmo nó.
    perto_de_reativa: bool,
}

enum Destino {
    Mcu(usize),
    Peca(usize, usize),
}

struct PinoModelo {
    papel: Papel,
    no: No,
    /// Elemento de pino (alta impedância ou dirigindo), só nos pinos de sinal.
    id: Option<Id>,
    nivel: NivelP,
}

struct Modelo {
    peca: Box<dyn Peca>,
    pinos: Vec<PinoModelo>,
    energizada: bool,
    /// Contatos internos (relé): par de pinos → botão do solver.
    chaves: HashMap<(usize, usize), Id>,
    props: BTreeMap<String, f64>,
}

enum Kind {
    Led(Id),
    LedRgb([Id; 3]),
    Resistor(Id),
    Botao(Id),
    Pot(Id),
    Ldr(Id),
    Ntc(Id),
    Modelo(Box<Modelo>),
}

struct Viva {
    id: String,
    tipo: String,
    kind: Kind,
}

struct Agendado {
    t: u64,
    seq: u64,
    peca: usize,
    ev: EventoPeca,
}

impl PartialEq for Agendado {
    fn eq(&self, o: &Self) -> bool {
        self.t == o.t && self.seq == o.seq
    }
}
impl Eq for Agendado {}
impl PartialOrd for Agendado {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Agendado {
    /// Invertido: o `BinaryHeap` do Rust é de máximo e queremos o menor tempo primeiro.
    fn cmp(&self, o: &Self) -> Ordering {
        (o.t, o.seq).cmp(&(self.t, self.seq))
    }
}

/// Pino forçado de fora (`pino_definir`): configuração guardada para sobreviver à remontagem.
#[derive(Clone, Copy, Default)]
struct Sonda {
    nivel: Option<bool>,
    milivolts: Option<f64>,
}

struct SondaViva {
    drv: Option<Id>,
    fonte: Option<Id>,
}

pub struct Bancada {
    disp: String,
    placa: &'static TipoPlaca,
    mcu: Box<dyn McuLigado>,
    circ: Circuito,
    pinos: Vec<PinoPlaca>,
    pecas: Vec<Viva>,
    destinos: HashMap<Id, Destino>,
    fila: BinaryHeap<Agendado>,
    seq: u64,
    eventos_mcu: VecDeque<EventoModo>,
    /// Tempo até onde os eventos já foram processados.
    t: Instante,
    fino_ate: u64,
    serial: Vec<u8>,
    ajustes: HashMap<(String, String), Value>,
    sondas_cfg: BTreeMap<String, Sonda>,
    sondas: HashMap<String, SondaViva>,
    avisos_lab: Vec<String>,
    /// Última cor `[R, G, B]` do LED RGB (WS2812) da placa, para as DevKits que têm um.
    led_rgb: Option<[u8; 3]>,
    /// Saída das outras UARTs (1, 2, 3), registrada a partir da primeira leitura de cada uma.
    uarts_extra: BTreeMap<u8, LogUart>,
}

fn valor_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::String(s) => {
            let t = s.trim().to_lowercase();
            if let Some(h) = t.strip_prefix("0x") {
                return i64::from_str_radix(h, 16).ok().map(|n| n as f64);
            }
            match t.as_str() {
                "ativo" | "sim" | "true" | "alto" | "pressionado" => Some(1.0),
                "passivo" | "nao" | "não" | "false" | "baixo" | "solto" => Some(0.0),
                _ => t.parse().ok(),
            }
        }
        _ => None,
    }
}

/// Propriedade do laboratório → (nome, valor) no modelo da peça.
fn traduzir(tipo: &str, nome: &str, v: &Value) -> Option<(String, f64)> {
    if tipo == "buzzer" && nome == "tipo" {
        return valor_f64(v).map(|x| ("ativo".to_string(), x));
    }
    valor_f64(v).map(|x| (nome.to_string(), x))
}

fn cor_led(nome: &str) -> Cor {
    match nome {
        "verde" => Cor::Verde,
        "azul" => Cor::Azul,
        "amarelo" => Cor::Amarelo,
        "branco" => Cor::Branco,
        "laranja" => Cor::Laranja,
        _ => Cor::Vermelho,
    }
}

fn modo_solver(m: ModoMcu) -> ModoPino {
    match m {
        ModoMcu::Entrada => ModoPino::Entrada,
        ModoMcu::EntradaPullUp => ModoPino::EntradaPullUp,
        ModoMcu::EntradaPullDown => ModoPino::EntradaPullDown,
        ModoMcu::Saida(b) => ModoPino::Saida(b),
    }
}

/// O pino tem entrada analógica (ADC) neste chip? ESP32 clássico: ADC1 (GPIO32–39) e ADC2;
/// S3: ADC1 GPIO1–10 e ADC2 GPIO11–20; C3: ADC1 GPIO0–4 e ADC2 GPIO5; C6: ADC1 GPIO0–6;
/// Uno: A0–A5 (14–19); Mega: A0–A15 (54–69); Pico: GP26–GP28.
fn adc_do_pino(chip: &str, n: u16) -> bool {
    match chip {
        "esp32" => matches!(n, 0 | 2 | 4 | 12..=15 | 25..=27 | 32..=39),
        "esp32s3" => (1..=20).contains(&n),
        "esp32c3" => n <= 5,
        "esp32c6" => n <= 6,
        "atmega328p" => (14..=19).contains(&n),
        "atmega2560" => (54..=69).contains(&n),
        _ => (26..=28).contains(&n),
    }
}

fn visual_json(v: EstadoVisual) -> Value {
    match v {
        EstadoVisual::Nenhum => json!({}),
        EstadoVisual::Ligado(b) => json!({ "ligado": b }),
        EstadoVisual::Angulo(a) => json!({ "angulo": a }),
        EstadoVisual::Frequencia(f) => json!({ "frequencia": f, "tocando": f > 0.0 }),
        EstadoVisual::Cores(c) => json!({ "cores": c }),
        EstadoVisual::Texto(t) => json!({ "texto": t }),
        EstadoVisual::Bits {
            largura,
            altura,
            dados,
        } => json!({
            "largura": largura, "altura": altura,
            "bits_base64": crate::base64::codificar(&dados),
        }),
    }
}

impl Bancada {
    /// Liga o chip à bancada de `disp` no laboratório.
    pub fn nova(mcu: Box<dyn McuLigado>, lab: &Laboratorio, disp: &str) -> Result<Bancada, String> {
        let tipo = lab
            .dispositivo(disp)
            .map(|d| d.tipo.clone())
            .ok_or_else(|| format!("dispositivo '{disp}' não existe"))?;
        let placa = placa_de(&tipo)
            .ok_or_else(|| format!("'{disp}' ({tipo}) não é um microcontrolador com bancada"))?;
        let mut b = Bancada {
            disp: disp.to_string(),
            placa,
            mcu,
            circ: Circuito::novo(),
            pinos: vec![],
            pecas: vec![],
            destinos: HashMap::new(),
            fila: BinaryHeap::new(),
            seq: 0,
            eventos_mcu: VecDeque::new(),
            t: Instante::ZERO,
            fino_ate: 0,
            serial: vec![],
            ajustes: HashMap::new(),
            sondas_cfg: BTreeMap::new(),
            sondas: HashMap::new(),
            avisos_lab: vec![],
            led_rgb: None,
            uarts_extra: BTreeMap::new(),
        };
        b.reconstruir(lab);
        Ok(b)
    }

    pub fn placa(&self) -> &'static TipoPlaca {
        self.placa
    }

    pub fn agora(&self) -> Instante {
        self.mcu.agora()
    }

    pub fn mcu(&mut self) -> &mut dyn McuLigado {
        self.mcu.as_mut()
    }

    // ------------------------------------------------------------------ montagem

    /// Refaz a netlist a partir do laboratório (peça nova, fio novo…), mantendo o chip e o
    /// estado interno das peças que continuam existindo.
    pub fn atualizar(&mut self, lab: &Laboratorio) {
        self.reconstruir(lab);
    }

    fn reconstruir(&mut self, lab: &Laboratorio) {
        let disp = self.disp.clone();
        let placa = self.placa;
        let vdd = self.mcu.vdd();
        // modelos que sobrevivem
        let mut antigos: HashMap<String, (String, Box<dyn Peca>)> = HashMap::new();
        for v in std::mem::take(&mut self.pecas) {
            if let Kind::Modelo(m) = v.kind {
                antigos.insert(v.id, (v.tipo, m.peca));
            }
        }
        self.circ = Circuito::novo();
        self.pinos.clear();
        self.destinos.clear();
        self.fila.clear();
        self.sondas.clear();

        // nós: um por grupo; o GND é o nó 0
        let grupos = laboratorio::circuito::nos(lab, &disp);
        let mut no_de: HashMap<String, No> = HashMap::new();
        for membros in grupos.values() {
            let no = if membros.contains("placa:GND") {
                No::GND
            } else {
                self.circ.no()
            };
            for m in membros {
                no_de.insert(m.clone(), no);
            }
        }
        // alimentação da placa
        let mut alimentados: HashSet<(usize, u64)> = HashSet::new();
        for (nome, volts) in placa.alimentacao {
            if let Some(no) = no_de.get(&format!("placa:{nome}")).copied() {
                if alimentados.insert((no.0, (volts * 100.0) as u64)) {
                    self.circ.fonte(no, *volts);
                }
            }
        }

        // pinos do chip ligados a algum nó
        let mut nomes: Vec<&String> = no_de.keys().collect();
        nomes.sort();
        for chave in nomes {
            let Some(nome) = chave.strip_prefix("placa:") else {
                continue;
            };
            let Some(n) = placa.numero_do_pino(nome) else {
                continue;
            };
            let no = no_de[chave];
            let id = self.circ.pino(no, vdd);
            let pino = PinoId(n);
            let modo = self.mcu.modo_atual(pino);
            self.circ.definir_modo(id, modo_solver(modo));
            self.destinos.insert(id, Destino::Mcu(self.pinos.len()));
            self.pinos.push(PinoPlaca {
                nome: nome.to_string(),
                pino,
                id,
                no,
                modo,
                aplicado: None,
                adc: adc_do_pino(placa.chip, n),
                adc_mv: None,
                perto_de_reativa: false,
            });
        }

        // peças
        let mut no_extra = |circ: &mut Circuito, chave: String| -> No {
            *no_de.entry(chave).or_insert_with(|| circ.no())
        };
        let mut no_vdd: Option<No> = None;
        let mut com_pull_up: HashSet<No> = HashSet::new();
        let mut nos_reativos: HashSet<No> = HashSet::new();
        let lista: Vec<_> = lab
            .pecas
            .iter()
            .filter(|p| p.dispositivo == disp)
            .cloned()
            .collect();
        for p in &lista {
            let Some(t) = laboratorio::catalogo::tipo_peca(&p.tipo) else {
                continue;
            };
            let mut nos_p: HashMap<&str, No> = HashMap::new();
            for pino in t.pinos {
                let n = no_extra(&mut self.circ, format!("{}:{}", p.id, pino));
                nos_p.insert(pino, n);
            }
            let prop = |nome: &str| -> Option<f64> {
                self.ajustes
                    .get(&(p.id.clone(), nome.to_string()))
                    .or_else(|| p.propriedades.get(nome))
                    .and_then(valor_f64)
            };
            let kind = match p.tipo.as_str() {
                "led" => {
                    let cor = p
                        .propriedades
                        .get("cor")
                        .and_then(Value::as_str)
                        .unwrap_or("vermelho");
                    Kind::Led(self.circ.led(nos_p["A"], nos_p["K"], cor_led(cor)))
                }
                "led-rgb" => {
                    let anodo =
                        p.propriedades.get("comum").and_then(Value::as_str) == Some("anodo");
                    let cores = [("R", Cor::Vermelho), ("G", Cor::Verde), ("B", Cor::Azul)];
                    let mut ids = [Id(0); 3];
                    for (i, (pino, cor)) in cores.iter().enumerate() {
                        let (a, k) = if anodo {
                            (nos_p["COM"], nos_p[pino])
                        } else {
                            (nos_p[pino], nos_p["COM"])
                        };
                        ids[i] = self.circ.led(a, k, *cor);
                    }
                    Kind::LedRgb(ids)
                }
                "resistor" => Kind::Resistor(self.circ.resistor(
                    nos_p["1"],
                    nos_p["2"],
                    prop("ohms").unwrap_or(220.0),
                )),
                "botao" => {
                    let ms = prop("bounce_ms").unwrap_or(5.0).clamp(0.0, 50.0);
                    let rebote = Rebote {
                        duracao_us: (ms * 1000.0) as u64,
                        repeticoes: if ms > 0.0 { 2 } else { 0 },
                    };
                    let id = self.circ.botao(nos_p["1"], nos_p["2"], rebote);
                    if prop("pressionado").unwrap_or(0.0) >= 0.5 {
                        self.circ.botao_pressionar(id, self.t.ns() / 1000);
                    }
                    Kind::Botao(id)
                }
                "potenciometro" => Kind::Pot(self.circ.potenciometro(
                    nos_p["GND"],
                    nos_p["SIG"],
                    nos_p["VCC"],
                    prop("ohms").unwrap_or(10_000.0),
                    prop("posicao").unwrap_or(0.5),
                )),
                "ldr" => Kind::Ldr(self.circ.ldr(
                    nos_p["1"],
                    nos_p["2"],
                    prop("lux").unwrap_or(300.0),
                )),
                "ntc" => Kind::Ntc(self.circ.ntc(
                    nos_p["1"],
                    nos_p["2"],
                    prop("temperatura").unwrap_or(25.0),
                )),
                tipo => {
                    // modelo de pecas: reaproveita o que já existia com o mesmo id e tipo
                    let reaproveitada = match antigos.remove(&p.id) {
                        Some((t_antigo, peca)) if t_antigo == tipo => Some(peca),
                        _ => None,
                    };
                    let nova = reaproveitada.is_none();
                    let Some(mut peca) = reaproveitada.or_else(|| pecas::criar(tipo)) else {
                        self.avisos_lab
                            .push(format!("{}: sem modelo de comportamento", p.id));
                        continue;
                    };
                    let mut props = BTreeMap::new();
                    let nomes_validos: Vec<&str> =
                        peca.propriedades().iter().map(|i| i.nome).collect();
                    let mut todas: Vec<(String, f64)> = vec![];
                    for (k, v) in &p.propriedades {
                        let v = self.ajustes.get(&(p.id.clone(), k.clone())).unwrap_or(v);
                        if let Some(par) = traduzir(tipo, k, v) {
                            todas.push(par);
                        }
                    }
                    for ((id, k), v) in &self.ajustes {
                        if *id == p.id && !p.propriedades.contains_key(k) {
                            if let Some(par) = traduzir(tipo, k, v) {
                                todas.push(par);
                            }
                        }
                    }
                    for (k, v) in todas {
                        if !nomes_validos.contains(&k.as_str()) {
                            continue;
                        }
                        if nova || peca.propriedade(&k) != Some(v) {
                            let mut saidas = vec![];
                            if peca.definir_propriedade(0, &k, v, &mut saidas).is_ok() {
                                props.insert(k, v);
                            }
                        } else {
                            props.insert(k, v);
                        }
                    }
                    let idx = self.pecas.len();
                    let mut pinos = vec![];
                    let mut chaves = HashMap::new();
                    for (i, nome) in peca.pinos().iter().enumerate() {
                        let no = nos_p[nome];
                        let pa = papel(tipo, nome);
                        let id = if pa == Papel::Sinal {
                            let id = self.circ.pino(no, vdd);
                            self.circ.definir_modo(id, ModoPino::AltaImpedancia);
                            self.destinos.insert(id, Destino::Peca(idx, i));
                            if precisa_pull_up(tipo, nome) && com_pull_up.insert(no) {
                                let nv = *no_vdd.get_or_insert_with(|| {
                                    let n = self.circ.no();
                                    self.circ.fonte(n, vdd);
                                    n
                                });
                                self.circ.resistor(no, nv, PULL_UP_MODULO);
                            }
                            if reativa(tipo) {
                                nos_reativos.insert(no);
                            }
                            Some(id)
                        } else {
                            None
                        };
                        pinos.push(PinoModelo {
                            papel: pa,
                            no,
                            id,
                            nivel: NivelP::Baixo,
                        });
                    }
                    if tipo == "rele" {
                        let (com, nc, no_) = (
                            peca.indice_pino("COM").unwrap_or(4),
                            peca.indice_pino("NC").unwrap_or(3),
                            peca.indice_pino("NO").unwrap_or(5),
                        );
                        let c_nc = self.circ.botao(pinos[com].no, pinos[nc].no, Rebote::NENHUM);
                        self.circ.botao_pressionar(c_nc, 0);
                        let c_no = self
                            .circ
                            .botao(pinos[com].no, pinos[no_].no, Rebote::NENHUM);
                        chaves.insert((com, nc), c_nc);
                        chaves.insert((com, no_), c_no);
                    }
                    Kind::Modelo(Box::new(Modelo {
                        peca,
                        pinos,
                        energizada: false,
                        chaves,
                        props,
                    }))
                }
            };
            self.pecas.push(Viva {
                id: p.id.clone(),
                tipo: p.tipo.clone(),
                kind,
            });
        }
        for p in &mut self.pinos {
            p.perto_de_reativa = nos_reativos.contains(&p.no);
        }

        // pinos forçados de fora
        let cfg = self.sondas_cfg.clone();
        for (nome, s) in cfg {
            self.aplicar_sonda(&nome, s);
        }

        let t = self.t;
        self.resolver(t);
    }

    // ------------------------------------------------------------------ execução

    /// Anda o chip até `alvo`, processando peças e circuito pelo caminho.
    pub fn avancar_ate(&mut self, alvo: Instante) -> Estado {
        let mut estado = Estado::Rodando;
        let mut sem_avanco = 0;
        while self.mcu.agora() < alvo {
            let agora = self.mcu.agora();
            let mut fim = alvo.min(Instante(agora.ns() + self.fatia(agora.ns())));
            if let Some(t) = self.proximo_externo() {
                if t > agora.ns() {
                    fim = fim.min(Instante(t));
                }
            }
            estado = self.mcu.executar_ate(fim);
            self.eventos_mcu.extend(self.mcu.eventos_modo());
            let ate = self.mcu.agora().max(fim);
            self.processar(ate);
            self.drenar_serial();
            self.drenar_ws2812();
            if estado != Estado::Rodando {
                break;
            }
            if self.mcu.agora() <= agora {
                sem_avanco += 1;
                if sem_avanco > 4 {
                    break;
                }
            } else {
                sem_avanco = 0;
            }
        }
        estado
    }

    fn fatia(&self, agora_ns: u64) -> u64 {
        if agora_ns < self.fino_ate {
            return FATIA_FINA_NS;
        }
        if let Some(t) = self.proximo_externo() {
            if t < agora_ns + 1_000_000 {
                return FATIA_FINA_NS;
            }
        }
        FATIA_NORMAL_NS
    }

    fn proximo_timer_peca(&self) -> Option<(u64, usize)> {
        self.pecas
            .iter()
            .enumerate()
            .filter_map(|(i, v)| match &v.kind {
                Kind::Modelo(m) => m.peca.proximo_evento().map(|t| (t, i)),
                _ => None,
            })
            .min()
    }

    fn proximo_externo(&self) -> Option<u64> {
        [
            self.fila.peek().map(|a| a.t),
            self.proximo_timer_peca().map(|(t, _)| t),
            self.circ.proximo_evento_us().map(|us| us * 1000),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn processar(&mut self, ate: Instante) {
        enum Fonte {
            Timer(usize),
            Fila,
            Circuito,
            Mcu,
        }
        loop {
            let mut melhor: Option<(u64, u8, Fonte)> = None;
            let mut candidato = |t: u64, prio: u8, f: Fonte| {
                if t <= ate.ns()
                    && melhor
                        .as_ref()
                        .is_none_or(|(mt, mp, _)| (t, prio) < (*mt, *mp))
                {
                    melhor = Some((t, prio, f));
                }
            };
            if let Some((t, i)) = self.proximo_timer_peca() {
                candidato(t, 0, Fonte::Timer(i));
            }
            if let Some(a) = self.fila.peek() {
                candidato(a.t, 1, Fonte::Fila);
            }
            if let Some(us) = self.circ.proximo_evento_us() {
                candidato(us * 1000, 2, Fonte::Circuito);
            }
            if let Some(e) = self.eventos_mcu.front() {
                candidato(e.t.ns(), 3, Fonte::Mcu);
            }
            let Some((t, _, fonte)) = melhor else { break };
            let t = Instante(t.max(self.t.ns()));
            self.t = t;
            match fonte {
                Fonte::Timer(i) => {
                    let mut saidas = vec![];
                    if let Kind::Modelo(m) = &mut self.pecas[i].kind {
                        m.peca.avancar(t.ns(), &mut saidas);
                    }
                    self.agendar(i, saidas);
                }
                Fonte::Fila => {
                    let a = self.fila.pop().expect("a fila tem o elemento visto");
                    self.aplicar_evento_peca(a.peca, a.ev, t);
                }
                Fonte::Circuito => self.resolver(t),
                Fonte::Mcu => {
                    let e = self.eventos_mcu.pop_front().expect("há evento de pino");
                    self.aplicar_evento_mcu(e, t);
                }
            }
        }
        self.t = self.t.max(ate);
    }

    fn agendar(&mut self, peca: usize, saidas: Vec<EventoPeca>) {
        for ev in saidas {
            self.seq += 1;
            self.fila.push(Agendado {
                t: ev.t(),
                seq: self.seq,
                peca,
                ev,
            });
        }
    }

    fn aplicar_evento_mcu(&mut self, e: EventoModo, t: Instante) {
        let Some(i) = self.pinos.iter().position(|p| p.pino == e.pino) else {
            return;
        };
        let (id, reativa) = {
            let p = &mut self.pinos[i];
            p.modo = e.modo;
            if e.modo.eh_saida() {
                p.aplicado = None;
            }
            (p.id, p.perto_de_reativa)
        };
        if reativa {
            self.fino_ate = self.fino_ate.max(t.ns() + JANELA_FINA_NS);
        }
        self.circ.definir_modo(id, modo_solver(e.modo));
        self.resolver(t);
        if !e.modo.eh_saida() {
            self.pinos[i].aplicado = None;
            self.aplicar_ao_mcu(i);
        }
    }

    fn aplicar_evento_peca(&mut self, idx: usize, ev: EventoPeca, t: Instante) {
        let t_us = t.ns() / 1000;
        let Kind::Modelo(m) = &mut self.pecas[idx].kind else {
            return;
        };
        if !m.energizada {
            return;
        }
        match ev {
            EventoPeca::Pino { pino, saida, .. } => {
                if let Some(id) = m.pinos.get(pino).and_then(|p| p.id) {
                    let modo = match saida {
                        Saida::Solto => ModoPino::AltaImpedancia,
                        Saida::Baixo => ModoPino::Saida(false),
                        Saida::Alto => ModoPino::Saida(true),
                    };
                    self.circ.definir_modo(id, modo);
                }
            }
            EventoPeca::Chave { a, b, fechada, .. } => {
                let chave = m
                    .chaves
                    .get(&(a, b))
                    .or_else(|| m.chaves.get(&(b, a)))
                    .copied();
                let id = match chave {
                    Some(id) => id,
                    None => {
                        let (na, nb) = (m.pinos[a].no, m.pinos[b].no);
                        let id = self.circ.botao(na, nb, Rebote::NENHUM);
                        if let Kind::Modelo(m) = &mut self.pecas[idx].kind {
                            m.chaves.insert((a, b), id);
                        }
                        id
                    }
                };
                if fechada {
                    self.circ.botao_pressionar(id, t_us);
                } else {
                    self.circ.botao_soltar(id, t_us);
                }
            }
        }
        self.resolver(t);
    }

    /// Recalcula o circuito e entrega os níveis novos ao chip e às peças.
    fn resolver(&mut self, t: Instante) {
        let mut mud: Vec<(Id, NivelE)> = vec![];
        self.circ.avancar_ate(t.ns() / 1000);
        if !self.circ.resolver_com(|id, n| mud.push((id, n))) {
            return;
        }
        // 1. níveis guardados
        let mut para_pecas: Vec<(usize, usize, NivelP)> = vec![];
        let mut para_mcu: Vec<usize> = vec![];
        for (id, n) in mud {
            match self.destinos.get(&id) {
                Some(Destino::Mcu(i)) => para_mcu.push(*i),
                Some(Destino::Peca(pi, pin)) => {
                    let nivel = match n {
                        NivelE::Alto => Some(NivelP::Alto),
                        NivelE::Baixo => Some(NivelP::Baixo),
                        _ => None,
                    };
                    if let (Some(nivel), Kind::Modelo(m)) = (nivel, &mut self.pecas[*pi].kind) {
                        m.pinos[*pin].nivel = nivel;
                        para_pecas.push((*pi, *pin, nivel));
                    }
                }
                None => {}
            }
        }
        // 2. energia das peças
        let mut recem_ligadas: HashSet<usize> = HashSet::new();
        for i in 0..self.pecas.len() {
            let ligada = match &self.pecas[i].kind {
                Kind::Modelo(m) => Some(self.energizada(m)),
                _ => None,
            };
            let Some(ligada) = ligada else { continue };
            let Kind::Modelo(m) = &mut self.pecas[i].kind else {
                continue;
            };
            if ligada == m.energizada {
                continue;
            }
            m.energizada = ligada;
            if ligada {
                recem_ligadas.insert(i);
                let mut saidas = vec![];
                for (pin, p) in m.pinos.iter().enumerate() {
                    if p.papel == Papel::Sinal {
                        m.peca.ao_mudar_pino(t.ns(), pin, p.nivel, &mut saidas);
                    }
                }
                self.agendar(i, saidas);
            } else {
                // desligada: volta ao estado de fábrica e solta os pinos
                let ids: Vec<Id> = m.pinos.iter().filter_map(|p| p.id).collect();
                let info = m.peca.info();
                m.peca = (info.criar)();
                for (k, v) in m.props.clone() {
                    let _ = m.peca.definir_propriedade(0, &k, v, &mut vec![]);
                }
                for id in ids {
                    self.circ.definir_modo(id, ModoPino::AltaImpedancia);
                }
                self.fila.retain(|a| a.peca != i);
            }
        }
        // 3. entrega às peças já ligadas
        for (pi, pin, nivel) in para_pecas {
            if recem_ligadas.contains(&pi) {
                continue;
            }
            let mut saidas = vec![];
            if let Kind::Modelo(m) = &mut self.pecas[pi].kind {
                if m.energizada {
                    m.peca.ao_mudar_pino(t.ns(), pin, nivel, &mut saidas);
                }
            }
            self.agendar(pi, saidas);
        }
        // 4. entradas do chip e ADC
        for i in para_mcu {
            self.aplicar_ao_mcu(i);
        }
        self.atualizar_analogicos();
        if self.circ.sujo() {
            // uma peça mudou o circuito durante a entrega: resolve de novo
            self.resolver(t);
        }
    }

    fn energizada(&self, m: &Modelo) -> bool {
        let sup: Vec<f64> = m
            .pinos
            .iter()
            .filter(|p| p.papel == Papel::Alimentacao)
            .map(|p| self.circ.tensao(p.no))
            .collect();
        let gnd: Vec<f64> = m
            .pinos
            .iter()
            .filter(|p| p.papel == Papel::Terra)
            .map(|p| self.circ.tensao(p.no))
            .collect();
        if sup.is_empty() || gnd.is_empty() {
            return true;
        }
        let vs = sup.iter().copied().fold(f64::INFINITY, f64::min);
        let vg = gnd.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        vs - vg >= TENSAO_MINIMA
    }

    /// Manda ao chip o nível que o circuito resolveu para um pino de entrada.
    fn aplicar_ao_mcu(&mut self, i: usize) {
        let (id, pino, modo, aplicado) = {
            let p = &self.pinos[i];
            (p.id, p.pino, p.modo, p.aplicado)
        };
        if modo.eh_saida() {
            return;
        }
        let novo = match self.circ.nivel_pino(id) {
            NivelE::Alto => Some(Some(true)),
            NivelE::Baixo => Some(Some(false)),
            NivelE::Flutuante => Some(None),
            NivelE::Indefinido => None,
        };
        let Some(novo) = novo else { return };
        if aplicado == Some(novo) {
            return;
        }
        let r = match novo {
            Some(alto) => self.mcu.pino_definir(pino, Nivel::from(alto)),
            None => self.mcu.pino_soltar(pino),
        };
        if r.is_ok() {
            self.pinos[i].aplicado = Some(novo);
        }
    }

    fn atualizar_analogicos(&mut self) {
        for i in 0..self.pinos.len() {
            let p = &self.pinos[i];
            if !p.adc || p.modo.eh_saida() {
                continue;
            }
            let mv = (self.circ.tensao(p.no) * 1000.0).round().max(0.0) as u32;
            if p.adc_mv == Some(mv) {
                continue;
            }
            let pino = p.pino;
            let _ = self.mcu.analogico_definir(pino, mv);
            self.pinos[i].adc_mv = Some(mv);
        }
    }

    /// Quadros WS2812 que o chip mandou por periférico (RMT): acendem o LED RGB da placa e as
    /// NeoPixels com o DIN no mesmo nó do pino.
    fn drenar_ws2812(&mut self) {
        let quadros = self.mcu.quadros_ws2812();
        if quadros.is_empty() {
            return;
        }
        let led = laboratorio::catalogo::detalhes_de(self.placa.dispositivo)
            .filter(|d| d.led_rgb)
            .and_then(|d| d.led)
            .and_then(|n| self.placa.numero_do_pino(n));
        for (pino, cores) in quadros {
            if led == Some(pino.0) {
                if let Some(c) = cores.first() {
                    self.led_rgb = Some(*c);
                }
            }
            let Some(no) = self.pinos.iter().find(|p| p.pino == pino).map(|p| p.no) else {
                continue;
            };
            for v in &mut self.pecas {
                let Kind::Modelo(m) = &mut v.kind else {
                    continue;
                };
                let din = m.peca.indice_pino("DIN");
                if v.tipo != "neopixel"
                    || din.and_then(|i| m.pinos.get(i)).map(|p| p.no) != Some(no)
                {
                    continue;
                }
                if let Some(np) = m
                    .peca
                    .como_any_mut()
                    .and_then(|a| a.downcast_mut::<pecas::NeoPixel>())
                {
                    np.receber_quadro(&cores);
                }
            }
        }
    }

    fn drenar_serial(&mut self) {
        if let Ok(b) = self.mcu.uart_ler(0) {
            self.serial.extend(b);
        }
        let portas: Vec<u8> = self.uarts_extra.keys().copied().collect();
        for p in portas {
            if let Ok(b) = self.mcu.uart_ler(p) {
                if let Some(log) = self.uarts_extra.get_mut(&p) {
                    log.anexar(&b);
                }
            }
        }
    }

    /// Texto da UART `porta` (1 a 3). A primeira leitura liga o registro (no ESP32, a captura
    /// das UART1/2): o que saiu antes não aparece. `desde` (posição absoluta) não mexe no cursor;
    /// sem ele, volta o que é novo desde a última leitura (ou tudo, com `tudo`). Devolve o texto e
    /// a posição do fim.
    pub fn uart_extra(
        &mut self,
        porta: u8,
        tudo: bool,
        desde: Option<u64>,
    ) -> Result<(String, u64), String> {
        if porta == 0 {
            return Err("a UART0 é a serial principal (sem porta)".into());
        }
        if let std::collections::btree_map::Entry::Vacant(v) = self.uarts_extra.entry(porta) {
            self.mcu.uart_ler(porta).map_err(|e| e.to_string())?;
            v.insert(LogUart::default());
        }
        self.drenar_serial();
        let log = self
            .uarts_extra
            .get_mut(&porta)
            .expect("registro criado acima");
        Ok(log.ler(tudo, desde))
    }

    /// Bytes que o firmware escreveu na UART0 desde a última chamada.
    pub fn serial_novo(&mut self) -> Vec<u8> {
        self.drenar_serial();
        std::mem::take(&mut self.serial)
    }

    pub fn serial_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), String> {
        self.mcu
            .uart_escrever(porta, dados)
            .map_err(|e| e.to_string())
    }

    /// Aperta o reset: o chip recomeça; as peças e o circuito ficam como estão.
    pub fn reiniciar(&mut self) {
        self.mcu.reset();
        self.eventos_mcu.clear();
        for p in &mut self.pinos {
            p.modo = self.mcu.modo_atual(p.pino);
            p.aplicado = None;
            self.circ.definir_modo(p.id, modo_solver(p.modo));
        }
        let t = self.t.max(self.mcu.agora());
        self.t = t;
        self.resolver(t);
        for i in 0..self.pinos.len() {
            self.aplicar_ao_mcu(i);
        }
    }

    // ------------------------------------------------------------------ pinos

    fn achar_pino(&self, nome: &str) -> Result<(String, u16), String> {
        let n = self.placa.normalizar(nome).ok_or_else(|| {
            format!(
                "a placa não tem o pino '{nome}' (pinos: {})",
                self.placa.pinos().collect::<Vec<_>>().join(", ")
            )
        })?;
        let num = self
            .placa
            .numero_do_pino(n)
            .ok_or_else(|| format!("'{n}' não é um pino de entrada e saída"))?;
        Ok((n.to_string(), num))
    }

    pub fn pino_ler(&mut self, nome: &str) -> Result<Value, String> {
        let (n, num) = self.achar_pino(nome)?;
        let t = self.t;
        self.resolver(t);
        if let Some(p) = self.pinos.iter().find(|p| p.nome == n) {
            let nivel = match self.circ.nivel_pino(p.id) {
                NivelE::Alto => json!(1),
                NivelE::Baixo => json!(0),
                _ => Value::Null,
            };
            return Ok(json!({
                "pino": n, "nivel": nivel, "tensao_v": self.circ.tensao(p.no),
                "modo": p.modo.texto(), "ligado_ao_circuito": true,
            }));
        }
        let nivel = self.mcu.pino_ler(PinoId(num));
        Ok(json!({
            "pino": n, "nivel": nivel.map(|v| u8::from(v == Nivel::Alto)),
            "modo": self.mcu.modo_atual(PinoId(num)).texto(), "ligado_ao_circuito": false,
        }))
    }

    pub fn pino_definir(
        &mut self,
        nome: &str,
        nivel: Option<Option<bool>>,
        milivolts: Option<f64>,
    ) -> Result<String, String> {
        let (n, num) = self.achar_pino(nome)?;
        let ligado = self.pinos.iter().any(|p| p.nome == n);
        if ligado {
            let mut s = self.sondas_cfg.get(&n).copied().unwrap_or_default();
            if let Some(nv) = nivel {
                s.nivel = nv;
                if nv.is_some() {
                    s.milivolts = None;
                }
            }
            if let Some(mv) = milivolts {
                s.milivolts = Some(mv);
                s.nivel = None;
            }
            self.sondas_cfg.insert(n.clone(), s);
            self.aplicar_sonda(&n, s);
            let t = self.t;
            self.resolver(t);
            return Ok(format!("{n} forçado no circuito"));
        }
        let pino = PinoId(num);
        match (nivel, milivolts) {
            (Some(Some(b)), _) => self
                .mcu
                .pino_definir(pino, Nivel::from(b))
                .map_err(|e| e.to_string())?,
            (Some(None), _) => self.mcu.pino_soltar(pino).map_err(|e| e.to_string())?,
            (None, Some(mv)) => self
                .mcu
                .analogico_definir(pino, mv.max(0.0) as u32)
                .map_err(|e| e.to_string())?,
            (None, None) => return Err("informe nivel ou milivolts".into()),
        }
        Ok(format!("{n} definido direto no chip (pino sem fio)"))
    }

    fn aplicar_sonda(&mut self, nome: &str, s: Sonda) {
        if let Some(v) = self.sondas.remove(nome) {
            for id in [v.drv, v.fonte].into_iter().flatten() {
                self.circ.remover(id);
            }
        }
        let Some((no, vdd)) = self
            .pinos
            .iter()
            .find(|p| p.nome == nome)
            .map(|p| (p.no, self.mcu.vdd()))
        else {
            return;
        };
        let mut viva = SondaViva {
            drv: None,
            fonte: None,
        };
        if let Some(b) = s.nivel {
            let id = self.circ.pino(no, vdd);
            self.circ.definir_modo(id, ModoPino::Saida(b));
            viva.drv = Some(id);
        }
        if let Some(mv) = s.milivolts {
            viva.fonte = Some(self.circ.fonte(no, mv / 1000.0));
        }
        self.sondas.insert(nome.to_string(), viva);
    }

    // ------------------------------------------------------------------ peças

    /// Muda uma propriedade de uma peça com o circuito rodando (temperatura do DHT22, botão
    /// apertado, posição do potenciômetro…).
    pub fn peca_ajustar(&mut self, id: &str, nome: &str, valor: &Value) -> Result<String, String> {
        let i = self
            .pecas
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| format!("a peça '{id}' não está na bancada de {}", self.disp))?;
        let t = self.mcu.agora().max(self.t);
        let num = valor_f64(valor)
            .ok_or_else(|| format!("valor {valor} inválido para {nome} (use um número)"))?;
        let tipo = self.pecas[i].tipo.clone();
        let msg = match &mut self.pecas[i].kind {
            Kind::Botao(bid) => match nome {
                "pressionado" | "apertado" => {
                    if num >= 0.5 {
                        self.circ.botao_pressionar(*bid, t.ns() / 1000);
                    } else {
                        self.circ.botao_soltar(*bid, t.ns() / 1000);
                    }
                    format!("{id} {}", if num >= 0.5 { "apertado" } else { "solto" })
                }
                _ => return Err(format!("o botão só ajusta 'pressionado' (não '{nome}')")),
            },
            Kind::Pot(pid) if nome == "posicao" => {
                self.circ.definir_posicao(*pid, num);
                format!("{id}: posição {num}")
            }
            Kind::Ldr(lid) if nome == "lux" => {
                self.circ.definir_lux(*lid, num);
                format!("{id}: {num} lux")
            }
            Kind::Ntc(nid) if nome == "temperatura" => {
                self.circ.definir_temperatura(*nid, num);
                format!("{id}: {num} °C")
            }
            Kind::Resistor(rid) if nome == "ohms" => {
                self.circ.definir_resistencia(*rid, num);
                format!("{id}: {num} Ω")
            }
            Kind::Modelo(m) => {
                let (k, v) = traduzir(&tipo, nome, valor)
                    .ok_or_else(|| format!("valor {valor} inválido para {nome}"))?;
                let mut saidas = vec![];
                m.peca.definir_propriedade(t.ns(), &k, v, &mut saidas)?;
                m.props.insert(k, v);
                self.agendar(i, saidas);
                format!("{id}: {nome} = {valor}")
            }
            _ => {
                return Err(format!(
                    "a peça {id} ({tipo}) não tem '{nome}' ajustável com o circuito rodando; use peca_editar"
                ))
            }
        };
        self.ajustes
            .insert((id.to_string(), nome.to_string()), valor.clone());
        self.resolver(t);
        Ok(msg)
    }

    /// Imagem do display (SSD1306) ou texto do LCD.
    pub fn tela(&self, peca: Option<&str>, formato: &str) -> Result<Value, String> {
        let alvo = self.pecas.iter().find(|v| match peca {
            Some(id) => v.id == id,
            None => matches!(v.tipo.as_str(), "ssd1306" | "lcd1602-i2c" | "lcd2004-i2c"),
        });
        let v = alvo.ok_or_else(|| match peca {
            Some(id) => format!("a peça '{id}' não existe nesta bancada"),
            None => "não há display (ssd1306 ou LCD) nesta bancada".to_string(),
        })?;
        let Kind::Modelo(m) = &v.kind else {
            return Err(format!("{} ({}) não tem tela", v.id, v.tipo));
        };
        if !m.energizada {
            return Err(format!(
                "{} não está energizada (ligue VCC e GND nela)",
                v.id
            ));
        }
        if let Some(d) = m.peca.como_any().downcast_ref::<pecas::Ssd1306>() {
            let mut r = json!({ "peca": v.id, "tipo": v.tipo, "largura": 128, "altura": 64 });
            match formato {
                "png" => r["png_base64"] = json!(crate::base64::codificar(&d.para_png(4))),
                "bits" => r["bits_base64"] = json!(crate::base64::codificar(&d.bits())),
                _ => r["texto"] = json!(d.para_ascii()),
            }
            return Ok(r);
        }
        if let Some(l) = m.peca.como_any().downcast_ref::<pecas::Lcd>() {
            return Ok(
                json!({ "peca": v.id, "tipo": v.tipo, "texto": l.texto().join("\n"),
                "linhas": l.texto() }),
            );
        }
        Err(format!("{} ({}) não tem tela", v.id, v.tipo))
    }

    // ------------------------------------------------------------------ estado

    fn estado_peca(&self, v: &Viva) -> Value {
        match &v.kind {
            Kind::Led(id) => json!({
                "aceso": self.circ.led_aceso(*id), "brilho": self.circ.brilho_led(*id),
                "corrente_ma": self.circ.corrente(*id) * 1000.0,
            }),
            Kind::LedRgb(ids) => json!({
                "aceso": ids.iter().any(|i| self.circ.led_aceso(*i)),
                "r": self.circ.brilho_led(ids[0]), "g": self.circ.brilho_led(ids[1]),
                "b": self.circ.brilho_led(ids[2]),
            }),
            Kind::Resistor(id) => json!({ "corrente_ma": self.circ.corrente(*id) * 1000.0 }),
            Kind::Botao(id) => json!({ "fechado": self.circ.botao_fechado(*id) }),
            Kind::Pot(_) | Kind::Ldr(_) | Kind::Ntc(_) => {
                let mut o = Map::new();
                for ((p, k), val) in &self.ajustes {
                    if *p == v.id {
                        o.insert(k.clone(), val.clone());
                    }
                }
                Value::Object(o)
            }
            Kind::Modelo(m) => {
                let mut o = match visual_json(m.peca.estado_visual()) {
                    Value::Object(o) => o,
                    _ => Map::new(),
                };
                o.insert("energizada".into(), json!(m.energizada));
                let props: Map<String, Value> = m
                    .peca
                    .propriedades()
                    .iter()
                    .filter_map(|i| {
                        m.peca
                            .propriedade(i.nome)
                            .map(|x| (i.nome.to_string(), json!(x)))
                    })
                    .collect();
                o.insert("propriedades".into(), Value::Object(props));
                Value::Object(o)
            }
        }
    }

    /// Estado das peças e dos pinos ligados, para a interface e para o agente.
    pub fn estado(&mut self) -> Value {
        let t = self.t;
        self.resolver(t);
        let pecas: Map<String, Value> = self
            .pecas
            .iter()
            .map(|v| (v.id.clone(), self.estado_peca(v)))
            .collect();
        let pinos: Map<String, Value> = self
            .pinos
            .iter()
            .map(|p| {
                let nivel = match self.circ.nivel_pino(p.id) {
                    NivelE::Alto => json!(1),
                    NivelE::Baixo => json!(0),
                    _ => Value::Null,
                };
                (
                    p.nome.clone(),
                    json!({ "nivel": nivel, "tensao_v": self.circ.tensao(p.no), "modo": p.modo.texto() }),
                )
            })
            .collect();
        let mut avisos: Vec<String> = self.avisos_lab.clone();
        avisos.extend(self.circ.avisos().iter().map(|a| a.mensagem()));
        let led_rgb = self
            .led_rgb
            .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
        json!({
            "pinos": pinos, "pecas": pecas, "avisos_eletricos": avisos, "led_rgb_placa": led_rgb,
        })
    }
}
