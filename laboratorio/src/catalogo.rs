//! Catálogo de tipos: dispositivos do Mapa, peças da bancada, pinos da placa e furos da protoboard.

use serde::Serialize;
use serde_json::{json, Value};

/// Categoria de um dispositivo no Mapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Categoria {
    Microcontrolador,
    Rede,
    Servidor,
    Computador,
    Nuvem,
}

#[derive(Clone, Debug, Serialize)]
pub struct TipoDispositivo {
    pub id: &'static str,
    pub nome: &'static str,
    pub categoria: Categoria,
    /// Prefixo dos ids gerados (`esp32-1`, `roteador-1`…).
    pub prefixo: &'static str,
    /// Tem bancada (placa + protoboard) onde se colocam peças.
    pub bancada: bool,
    /// Recebe IP quando ligado a um roteador.
    pub recebe_ip: bool,
    pub descricao: &'static str,
}

pub const DISPOSITIVOS: &[TipoDispositivo] = &[
    TipoDispositivo {
        id: "esp32-devkit-v1",
        nome: "ESP32 DevKit V1 (30 pinos)",
        categoria: Categoria::Microcontrolador,
        prefixo: "esp32",
        bancada: true,
        recebe_ip: true,
        descricao: "ESP32-WROOM-32, dual-core 240 MHz, Wi-Fi e BLE. Emulação do chip chega na fase 1.",
    },
    TipoDispositivo {
        id: "roteador-wifi",
        nome: "Roteador Wi-Fi",
        categoria: Categoria::Rede,
        prefixo: "roteador",
        bancada: false,
        recebe_ip: false,
        descricao: "Ponto de acesso + DHCP + DNS + NAT. Cada roteador tem sua sub-rede (10.0.2.0/24, 10.0.3.0/24…).",
    },
    TipoDispositivo {
        id: "switch",
        nome: "Switch",
        categoria: Categoria::Rede,
        prefixo: "switch",
        bancada: false,
        recebe_ip: false,
        descricao: "Liga vários dispositivos por cabo; transparente para o DHCP do roteador.",
    },
    TipoDispositivo {
        id: "broker-mqtt",
        nome: "Broker MQTT",
        categoria: Categoria::Servidor,
        prefixo: "broker",
        bancada: false,
        recebe_ip: true,
        descricao: "Broker MQTT virtual (porta 1883).",
    },
    TipoDispositivo {
        id: "servidor-http",
        nome: "Servidor HTTP",
        categoria: Categoria::Servidor,
        prefixo: "servidor",
        bancada: false,
        recebe_ip: true,
        descricao: "Servidor HTTP/WebSocket virtual para o firmware consumir.",
    },
    TipoDispositivo {
        id: "pc-virtual",
        nome: "PC virtual",
        categoria: Categoria::Computador,
        prefixo: "pc",
        bancada: false,
        recebe_ip: true,
        descricao: "Computador com navegador e terminal dentro do laboratório.",
    },
    TipoDispositivo {
        id: "celular",
        nome: "Celular virtual",
        categoria: Categoria::Computador,
        prefixo: "celular",
        bancada: false,
        recebe_ip: true,
        descricao: "Celular com navegador e cliente MQTT.",
    },
    TipoDispositivo {
        id: "nuvem-internet",
        nome: "Nuvem Internet",
        categoria: Categoria::Nuvem,
        prefixo: "internet",
        bancada: false,
        recebe_ip: false,
        descricao: "Saída real para a internet pelo PC (NAT).",
    },
    TipoDispositivo {
        id: "nuvem-rede-pc",
        nome: "Nuvem Rede do PC",
        categoria: Categoria::Nuvem,
        prefixo: "lan",
        bancada: false,
        recebe_ip: false,
        descricao: "Ponte com a rede local real pela placa de rede do PC (docs/12).",
    },
];

pub fn tipo_dispositivo(id: &str) -> Option<&'static TipoDispositivo> {
    DISPOSITIVOS.iter().find(|t| t.id == id)
}

#[derive(Clone, Debug, Serialize)]
pub struct TipoPeca {
    pub id: &'static str,
    pub nome: &'static str,
    pub pinos: &'static [&'static str],
    /// JSON com as propriedades padrão.
    #[serde(skip)]
    pub propriedades_json: &'static str,
    pub descricao: &'static str,
}

impl TipoPeca {
    pub fn propriedades_padrao(&self) -> Value {
        serde_json::from_str(self.propriedades_json).unwrap_or_else(|_| json!({}))
    }
}

pub const PECAS: &[TipoPeca] = &[
    TipoPeca { id: "led", nome: "LED", pinos: &["A", "K"], propriedades_json: r#"{"cor":"vermelho"}"#,
        descricao: "A = ânodo (perna longa, positivo), K = cátodo (negativo). Cores: vermelho, verde, azul, amarelo, branco." },
    TipoPeca { id: "resistor", nome: "Resistor", pinos: &["1", "2"], propriedades_json: r#"{"ohms":220}"#,
        descricao: "Valor em ohms (propriedade ohms)." },
    TipoPeca { id: "botao", nome: "Botão (push button)", pinos: &["1", "2"], propriedades_json: r#"{"bounce_ms":5}"#,
        descricao: "Fecha 1↔2 quando apertado." },
    TipoPeca { id: "potenciometro", nome: "Potenciômetro", pinos: &["GND", "SIG", "VCC"], propriedades_json: r#"{"ohms":10000,"posicao":0.5}"#,
        descricao: "SIG vai num pino de ADC (prefira GPIO32–39)." },
    TipoPeca { id: "buzzer", nome: "Buzzer", pinos: &["+", "-"], propriedades_json: r#"{"tipo":"passivo"}"#,
        descricao: "Passivo (toca com PWM/tone) ou ativo." },
    TipoPeca { id: "led-rgb", nome: "LED RGB (cátodo comum)", pinos: &["R", "COM", "G", "B"], propriedades_json: r#"{"comum":"catodo"}"#,
        descricao: "COM no GND (cátodo comum); um resistor por cor." },
    TipoPeca { id: "dht22", nome: "Sensor DHT22", pinos: &["VCC", "SDA", "NC", "GND"], propriedades_json: r#"{"temperatura":24.0,"umidade":55.0}"#,
        descricao: "Temperatura e umidade; SDA = dados (1-wire próprio)." },
    TipoPeca { id: "ssd1306", nome: "Display OLED SSD1306 128x64 (I2C)", pinos: &["GND", "VCC", "SCL", "SDA"], propriedades_json: r#"{"endereco":"0x3C"}"#,
        descricao: "I2C; no ESP32 o padrão é SDA=GPIO21, SCL=GPIO22." },
    TipoPeca { id: "hc-sr04", nome: "Sensor ultrassônico HC-SR04", pinos: &["VCC", "TRIG", "ECHO", "GND"], propriedades_json: r#"{"distancia_cm":100}"#,
        descricao: "ECHO sai em 5 V: use divisor de tensão no ESP32." },
    TipoPeca { id: "servo", nome: "Servo SG90", pinos: &["GND", "V+", "PWM"], propriedades_json: r#"{}"#,
        descricao: "PWM de 50 Hz." },
    TipoPeca { id: "rele", nome: "Módulo relé", pinos: &["VCC", "GND", "IN"], propriedades_json: r#"{}"#,
        descricao: "IN ativa o relé." },
    TipoPeca { id: "ldr", nome: "LDR (fotoresistor)", pinos: &["1", "2"], propriedades_json: r#"{"lux":300}"#,
        descricao: "Use em divisor com um resistor e leia no ADC." },
];

pub fn tipo_peca(id: &str) -> Option<&'static TipoPeca> {
    PECAS.iter().find(|t| t.id == id)
}

/// Pinos do ESP32 DevKit V1 (30 pinos), de cima para baixo, lado esquerdo e direito.
pub const PINOS_ESP32_ESQUERDA: &[&str] = &[
    "EN", "GPIO36", "GPIO39", "GPIO34", "GPIO35", "GPIO32", "GPIO33", "GPIO25", "GPIO26", "GPIO27",
    "GPIO14", "GPIO12", "GPIO13", "GND", "VIN",
];
pub const PINOS_ESP32_DIREITA: &[&str] = &[
    "GPIO23", "GPIO22", "GPIO1", "GPIO3", "GPIO21", "GPIO19", "GPIO18", "GPIO5", "GPIO17",
    "GPIO16", "GPIO4", "GPIO2", "GPIO15", "GND2", "3V3",
];

/// GPIOs só de entrada no ESP32.
pub const SO_ENTRADA: &[&str] = &["GPIO34", "GPIO35", "GPIO36", "GPIO39"];
/// GPIOs do ADC2 (não funcionam como ADC com o Wi-Fi ligado).
pub const ADC2: &[&str] = &[
    "GPIO2", "GPIO4", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO25", "GPIO26", "GPIO27",
];

pub fn pinos_placa() -> impl Iterator<Item = &'static str> {
    PINOS_ESP32_ESQUERDA
        .iter()
        .chain(PINOS_ESP32_DIREITA.iter())
        .copied()
}

/// Normaliza o nome de um pino da placa: `D2`, `2`, `gpio2` → `GPIO2`; `VP` → `GPIO36`; `TX0` → `GPIO1`…
pub fn normalizar_pino_placa(nome: &str) -> Option<&'static str> {
    let n = nome.trim().to_uppercase().replace(['.', ' '], "");
    let alvo = match n.as_str() {
        "VP" => "GPIO36".to_string(),
        "VN" => "GPIO39".to_string(),
        "TX0" | "TX" | "TXD0" => "GPIO1".to_string(),
        "RX0" | "RX" | "RXD0" => "GPIO3".to_string(),
        "TX2" => "GPIO17".to_string(),
        "RX2" => "GPIO16".to_string(),
        "3V3" | "33V" | "3V" | "VCC" => "3V3".to_string(),
        "5V" | "VIN" => "VIN".to_string(),
        "GND" | "GND1" => "GND".to_string(),
        "GND2" => "GND2".to_string(),
        "EN" | "RST" | "RESET" => "EN".to_string(),
        s if s.starts_with("GPIO") => s.to_string(),
        s if s.starts_with('D') && s[1..].chars().all(|c| c.is_ascii_digit()) && s.len() > 1 => {
            format!("GPIO{}", &s[1..])
        }
        s if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => format!("GPIO{s}"),
        s => s.to_string(),
    };
    pinos_placa().find(|p| *p == alvo)
}

/// Um furo da protoboard já validado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Furo {
    /// Linha `a`–`j`, coluna 1–30.
    Terminal { linha: char, coluna: u32 },
    /// Trilha de alimentação: `t` (topo) ou `b` (base), `+` ou `-`, coluna 1–30.
    Trilha {
        lado: char,
        sinal: char,
        coluna: u32,
    },
}

pub const COLUNAS_PROTOBOARD: u32 = 30;

impl Furo {
    pub fn ler(nome: &str) -> Option<Furo> {
        let s = nome.trim().to_lowercase();
        let mut cs = s.chars();
        let primeiro = cs.next()?;
        let resto: String = cs.collect();
        let coluna_ok = |t: &str| {
            t.parse::<u32>()
                .ok()
                .filter(|c| (1..=COLUNAS_PROTOBOARD).contains(c))
        };
        let trilha = resto.starts_with('+') || resto.starts_with('-');
        // "b-23" é trilha (não a linha b): testar trilha antes de terminal.
        if !trilha && ('a'..='j').contains(&primeiro) {
            return Some(Furo::Terminal {
                linha: primeiro,
                coluna: coluna_ok(&resto)?,
            });
        }
        if trilha && (primeiro == 't' || primeiro == 'b') {
            let mut r = resto.chars();
            let sinal = r.next()?;
            if sinal != '+' && sinal != '-' {
                return None;
            }
            let col: String = r.collect();
            return Some(Furo::Trilha {
                lado: primeiro,
                sinal,
                coluna: coluna_ok(&col)?,
            });
        }
        None
    }

    pub fn nome(&self) -> String {
        match self {
            Furo::Terminal { linha, coluna } => format!("{linha}{coluna}"),
            Furo::Trilha {
                lado,
                sinal,
                coluna,
            } => format!("{lado}{sinal}{coluna}"),
        }
    }

    /// Nó elétrico interno: colunas a–e e f–j ligadas por dentro; cada trilha inteira é um nó.
    pub fn no(&self) -> String {
        match self {
            Furo::Terminal { linha, coluna } if *linha <= 'e' => format!("pb:{coluna}:topo"),
            Furo::Terminal { coluna, .. } => format!("pb:{coluna}:base"),
            Furo::Trilha { lado, sinal, .. } => format!("pb:{lado}{sinal}"),
        }
    }
}

/// Catálogo completo em JSON (para a interface e para o MCP).
pub fn catalogo_json() -> Value {
    json!({
        "dispositivos": DISPOSITIVOS,
        "pecas": PECAS.iter().map(|p| json!({
            "id": p.id, "nome": p.nome, "pinos": p.pinos,
            "propriedades_padrao": p.propriedades_padrao(), "descricao": p.descricao,
        })).collect::<Vec<_>>(),
        "placa_esp32_devkit_v1": {
            "pinos_esquerda": PINOS_ESP32_ESQUERDA,
            "pinos_direita": PINOS_ESP32_DIREITA,
            "apelidos": "D2 = 2 = GPIO2; VP = GPIO36; VN = GPIO39; TX0 = GPIO1; RX0 = GPIO3; TX2 = GPIO17; RX2 = GPIO16; 5V = VIN",
            "so_entrada": SO_ENTRADA,
            "adc2_nao_funciona_com_wifi": ADC2,
        },
        "protoboard": {
            "colunas": COLUNAS_PROTOBOARD,
            "furos": "a1..j30 (a–e ligados por coluna; f–j ligados por coluna; canal no meio separa e de f); trilhas t+1..t+30, t-1..t-30 (topo) e b+1..b+30, b-1..b-30 (base), cada trilha inteira é um nó",
        },
        "pontos_de_ligacao": "placa:<pino> (ex.: placa:GPIO2, placa:GND, placa:3V3), protoboard:<furo> (ex.: protoboard:a12, protoboard:t-5), <id-da-peça>:<pino> (ex.: led-1:A)",
        "coordenadas": {
            "mapa": "área 1400 x 800; dispositivos são cartões centrados em (x, y)",
            "bancada": "área 1400 x 800; placa ESP32 à esquerda (x 60–230), protoboard de x 330 a 1290 e y 190 a 570; peças soltas costumam ficar em y 80–150 ou y 620–760",
        },
        "cores_de_fio": ["vermelho", "preto", "amarelo", "verde", "azul", "laranja", "branco", "roxo", "cinza"],
    })
}
