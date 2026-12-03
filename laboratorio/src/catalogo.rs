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
        id: "arduino-uno",
        nome: "Arduino Uno (ATmega328P)",
        categoria: Categoria::Microcontrolador,
        prefixo: "arduino",
        bancada: true,
        recebe_ip: false,
        descricao: "ATmega328P a 16 MHz, 5 V, sem rede. Pinos D0–D13 e A0–A5; D13 tem o LED da placa.",
    },
    TipoDispositivo {
        id: "raspberry-pi-pico",
        nome: "Raspberry Pi Pico (RP2040)",
        categoria: Categoria::Microcontrolador,
        prefixo: "pico",
        bancada: true,
        recebe_ip: false,
        descricao: "RP2040 (Cortex-M0+) a 125 MHz, 3,3 V, sem rede. Pinos GP0–GP22 e GP26–GP28; GP25 é o LED da placa.",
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
    TipoPeca { id: "rele", nome: "Módulo relé", pinos: &["VCC", "GND", "IN", "NC", "COM", "NO"], propriedades_json: r#"{"ativo_em_baixo":0,"atraso_ms":5}"#,
        descricao: "IN ativa a bobina; depois de atraso_ms o contato COM troca de NC para NO. ativo_em_baixo = 1 aciona com IN em nível baixo." },
    TipoPeca { id: "ldr", nome: "LDR (fotoresistor)", pinos: &["1", "2"], propriedades_json: r#"{"lux":300}"#,
        descricao: "Use em divisor com um resistor e leia no ADC." },
    TipoPeca { id: "ntc", nome: "Termistor NTC 10 kΩ", pinos: &["1", "2"], propriedades_json: r#"{"temperatura":25}"#,
        descricao: "Resistência cai com a temperatura (°C, propriedade temperatura). Use em divisor com um resistor de 10 kΩ e leia no ADC." },
    TipoPeca { id: "lcd1602-i2c", nome: "LCD 16x2 com módulo I2C (PCF8574)", pinos: &["GND", "VCC", "SDA", "SCL"], propriedades_json: r#"{"endereco":"0x27"}"#,
        descricao: "HD44780 em 4 bits por I2C. No Uno SDA = A4 e SCL = A5." },
    TipoPeca { id: "lcd2004-i2c", nome: "LCD 20x4 com módulo I2C (PCF8574)", pinos: &["GND", "VCC", "SDA", "SCL"], propriedades_json: r#"{"endereco":"0x27"}"#,
        descricao: "HD44780 20x4 em 4 bits por I2C." },
    TipoPeca { id: "neopixel", nome: "NeoPixel WS2812 (pixel ou tira)", pinos: &["VDD", "DOUT", "VSS", "DIN"], propriedades_json: r#"{"pixels":1}"#,
        descricao: "DIN recebe os dados (800 kHz); a tira inteira é uma peça só (propriedade pixels)." },
    TipoPeca { id: "mpu6050", nome: "Acelerômetro/giroscópio MPU6050 (I2C)", pinos: &["VCC", "GND", "SCL", "SDA", "XDA", "XCL", "AD0", "INT"], propriedades_json: r#"{"ax":0,"ay":0,"az":1,"gx":0,"gy":0,"gz":0,"temperatura":25}"#,
        descricao: "Endereço 0x68 (AD0 em nível alto = 0x69). ax/ay/az em g, gx/gy/gz em °/s." },
    TipoPeca { id: "sdcard", nome: "Cartão microSD (SPI)", pinos: &["CS", "SCK", "DI", "DO", "VCC", "GND"], propriedades_json: r#"{"blocos":2048}"#,
        descricao: "Modo SPI; cartão em branco de 1 MiB por padrão (propriedade blocos de 512 B)." },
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

/// Descrição da placa de um dispositivo com bancada: pinos, tensão e como o nome do pino vira o
/// número do chip (`PinoId`).
#[derive(Clone, Debug, Serialize)]
pub struct TipoPlaca {
    /// Id do tipo de dispositivo (`esp32-devkit-v1`, `arduino-uno`, `raspberry-pi-pico`).
    pub dispositivo: &'static str,
    /// Família do chip: `esp32`, `avr` ou `rp2040`.
    pub familia: &'static str,
    /// Chip que a execução cria (`esp32`, `atmega328p`, `rp2040`).
    pub chip: &'static str,
    /// Tensão lógica dos pinos, em volts.
    pub vdd: f64,
    pub pinos_esquerda: &'static [&'static str],
    pub pinos_direita: &'static [&'static str],
    /// Pinos de alimentação e a tensão que entregam.
    pub alimentacao: &'static [(&'static str, f64)],
    pub apelidos: &'static str,
}

pub const PINOS_UNO_ESQUERDA: &[&str] = &[
    "RESET", "3V3", "5V", "GND", "GND2", "VIN", "A0", "A1", "A2", "A3", "A4", "A5",
];
pub const PINOS_UNO_DIREITA: &[&str] = &[
    "D13", "D12", "D11", "D10", "D9", "D8", "D7", "D6", "D5", "D4", "D3", "D2", "D1", "D0", "GND3",
    "AREF",
];
pub const PINOS_PICO_ESQUERDA: &[&str] = &[
    "GP0", "GP1", "GND", "GP2", "GP3", "GP4", "GP5", "GND2", "GP6", "GP7", "GP8", "GP9", "GND3",
    "GP10", "GP11", "GP12", "GP13", "GND4", "GP14", "GP15",
];
pub const PINOS_PICO_DIREITA: &[&str] = &[
    "VBUS", "VSYS", "GND5", "3V3", "GP28", "GP27", "GP26", "RUN", "GP22", "GND6", "GP21", "GP20",
    "GP19", "GP18", "GND7", "GP17", "GP16", "GP25",
];

pub const PLACAS: &[TipoPlaca] = &[
    TipoPlaca {
        dispositivo: "esp32-devkit-v1",
        familia: "esp32",
        chip: "esp32",
        vdd: 3.3,
        pinos_esquerda: PINOS_ESP32_ESQUERDA,
        pinos_direita: PINOS_ESP32_DIREITA,
        alimentacao: &[("3V3", 3.3), ("VIN", 5.0)],
        apelidos: "D2 = 2 = GPIO2; VP = GPIO36; VN = GPIO39; TX0 = GPIO1; RX0 = GPIO3; TX2 = GPIO17; RX2 = GPIO16; 5V = VIN",
    },
    TipoPlaca {
        dispositivo: "arduino-uno",
        familia: "avr",
        chip: "atmega328p",
        vdd: 5.0,
        pinos_esquerda: PINOS_UNO_ESQUERDA,
        pinos_direita: PINOS_UNO_DIREITA,
        alimentacao: &[("3V3", 3.3), ("5V", 5.0), ("VIN", 7.0)],
        apelidos: "13 = D13 = PB5 = LED = SCK; 14..19 = A0..A5 (A4 = SDA, A5 = SCL); D0 = RX, D1 = TX; D11 = MOSI, D12 = MISO, D10 = SS",
    },
    TipoPlaca {
        dispositivo: "raspberry-pi-pico",
        familia: "rp2040",
        chip: "rp2040",
        vdd: 3.3,
        pinos_esquerda: PINOS_PICO_ESQUERDA,
        pinos_direita: PINOS_PICO_DIREITA,
        alimentacao: &[("3V3", 3.3), ("VBUS", 5.0), ("VSYS", 5.0)],
        apelidos: "5 = GPIO5 = GP5; LED = GP25 (LED da placa); GP0 = TX da UART0, GP1 = RX da UART0",
    },
];

/// A placa de um tipo de dispositivo.
pub fn placa_de(tipo_dispositivo: &str) -> Option<&'static TipoPlaca> {
    PLACAS.iter().find(|p| p.dispositivo == tipo_dispositivo)
}

impl TipoPlaca {
    pub fn pinos(&self) -> impl Iterator<Item = &'static str> {
        self.pinos_esquerda
            .iter()
            .chain(self.pinos_direita.iter())
            .copied()
    }

    /// Normaliza o nome de um pino desta placa (`D2`, `2`, `gpio2` → `GPIO2` no ESP32;
    /// `13`, `PB5`, `LED` → `D13` no Uno; `5`, `GPIO5` → `GP5` no Pico).
    pub fn normalizar(&self, nome: &str) -> Option<&'static str> {
        match self.familia {
            "esp32" => normalizar_pino_placa(nome),
            "avr" => self.normalizar_uno(nome),
            _ => self.normalizar_pico(nome),
        }
    }

    fn achar(&self, alvo: &str) -> Option<&'static str> {
        self.pinos().find(|p| *p == alvo)
    }

    fn normalizar_uno(&self, nome: &str) -> Option<&'static str> {
        let n = nome.trim().to_uppercase().replace(['.', ' '], "");
        let digitos = |t: &str| t.parse::<u32>().ok();
        let alvo = match n.as_str() {
            "LED" | "LED_BUILTIN" | "SCK" | "PB5" => "D13".to_string(),
            "MISO" | "PB4" => "D12".to_string(),
            "MOSI" | "PB3" => "D11".to_string(),
            "SS" | "PB2" => "D10".to_string(),
            "SDA" => "A4".to_string(),
            "SCL" => "A5".to_string(),
            "RX" | "RX0" | "RXD" => "D0".to_string(),
            "TX" | "TX0" | "TXD" => "D1".to_string(),
            "3.3V" | "3V" | "33V" => "3V3".to_string(),
            "VCC" | "+5V" => "5V".to_string(),
            "GND1" => "GND".to_string(),
            "RST" => "RESET".to_string(),
            s if s.len() == 3 && s.starts_with("PB") => {
                format!("D{}", 8 + digitos(&s[2..])?)
            }
            s if s.len() == 3 && s.starts_with("PC") => format!("A{}", digitos(&s[2..])?),
            s if s.len() == 3 && s.starts_with("PD") => format!("D{}", digitos(&s[2..])?),
            s if s.starts_with("GPIO") => format!("D{}", digitos(&s[4..])?),
            s if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
                let v = digitos(s)?;
                if v <= 13 {
                    format!("D{v}")
                } else {
                    format!("A{}", v.checked_sub(14)?)
                }
            }
            s => s.to_string(),
        };
        self.achar(&alvo)
    }

    fn normalizar_pico(&self, nome: &str) -> Option<&'static str> {
        let n = nome.trim().to_uppercase().replace(['.', ' '], "");
        let alvo = match n.as_str() {
            "LED" | "LED_BUILTIN" => "GP25".to_string(),
            "3.3V" | "3V" | "33V" | "3V3_OUT" => "3V3".to_string(),
            "5V" | "VCC" => "VBUS".to_string(),
            "GND1" => "GND".to_string(),
            s if s.starts_with("GPIO") => format!("GP{}", &s[4..]),
            s if s.starts_with('D')
                && s.len() > 1
                && s[1..].chars().all(|c| c.is_ascii_digit()) =>
            {
                format!("GP{}", &s[1..])
            }
            s if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => format!("GP{s}"),
            s => s.to_string(),
        };
        self.achar(&alvo)
    }

    /// Pino de entrada e saída (não é alimentação, GND, reset nem referência).
    pub fn eh_io(&self, pino: &str) -> bool {
        self.numero_do_pino(pino).is_some()
    }

    /// Número do pino no chip (`PinoId`): GPIO2 → 2; D13 → 13, A0 → 14; GP25 → 25.
    pub fn numero_do_pino(&self, pino: &str) -> Option<u16> {
        match self.familia {
            "esp32" => pino.strip_prefix("GPIO")?.parse().ok(),
            "avr" => {
                if let Some(n) = pino.strip_prefix('D') {
                    n.parse().ok().filter(|v| *v <= 13)
                } else {
                    let n: u16 = pino.strip_prefix('A')?.parse().ok()?;
                    (n <= 5).then_some(14 + n)
                }
            }
            _ => pino.strip_prefix("GP")?.parse().ok(),
        }
    }

    /// Nome do pino a partir do número do chip (o inverso de `numero_do_pino`).
    pub fn nome_do_pino(&self, numero: u16) -> String {
        match self.familia {
            "esp32" => format!("GPIO{numero}"),
            "avr" if numero >= 14 => format!("A{}", numero - 14),
            "avr" => format!("D{numero}"),
            _ => format!("GP{numero}"),
        }
    }

    /// Tensão de um pino de alimentação desta placa (`3V3`, `5V`…).
    pub fn tensao_do_pino(&self, pino: &str) -> Option<f64> {
        self.alimentacao
            .iter()
            .find(|(p, _)| *p == pino)
            .map(|(_, v)| *v)
    }

    /// O pino é um GND (`GND`, `GND2`, …)?
    pub fn eh_gnd(pino: &str) -> bool {
        pino.strip_prefix("GND")
            .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
    }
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
        "placas": PLACAS.iter().map(|p| json!({
            "dispositivo": p.dispositivo, "familia": p.familia, "chip": p.chip, "vdd": p.vdd,
            "pinos_esquerda": p.pinos_esquerda, "pinos_direita": p.pinos_direita,
            "alimentacao": p.alimentacao.iter().map(|(n, v)| json!({"pino": n, "volts": v})).collect::<Vec<_>>(),
            "apelidos": p.apelidos,
        })).collect::<Vec<_>>(),
        "protoboard": {
            "colunas": COLUNAS_PROTOBOARD,
            "furos": "a1..j30 (a–e ligados por coluna; f–j ligados por coluna; canal no meio separa e de f); trilhas t+1..t+30, t-1..t-30 (topo) e b+1..b+30, b-1..b-30 (base), cada trilha inteira é um nó",
        },
        "pontos_de_ligacao": "placa:<pino> (ex.: placa:GPIO2 no ESP32, placa:D13 no Uno, placa:GP25 no Pico; placa:GND, placa:3V3; veja `placas`), protoboard:<furo> (ex.: protoboard:a12, protoboard:t-5), <id-da-peça>:<pino> (ex.: led-1:A)",
        "coordenadas": {
            "mapa": "área 1400 x 800; dispositivos são cartões centrados em (x, y)",
            "bancada": "área 1400 x 800; placa ESP32 à esquerda (x 60–230), protoboard de x 330 a 1290 e y 190 a 570; peças soltas costumam ficar em y 80–150 ou y 620–760",
        },
        "cores_de_fio": ["vermelho", "preto", "amarelo", "verde", "azul", "laranja", "branco", "roxo", "cinza"],
    })
}
