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
        id: "esp32-s3-devkitc-1",
        nome: "ESP32-S3-DevKitC-1 (44 pinos)",
        categoria: Categoria::Microcontrolador,
        prefixo: "esp32s3",
        bancada: true,
        recebe_ip: true,
        descricao: "ESP32-S3-WROOM-1 N8R2 (2× Xtensa LX7, 240 MHz), Wi-Fi e BLE, USB nativo. LED RGB no GPIO38, BOOT no GPIO0; console na UART0 (TX = GPIO43, RX = GPIO44).",
    },
    TipoDispositivo {
        id: "esp32-c3-devkitm-1",
        nome: "ESP32-C3-DevKitM-1 (30 pinos)",
        categoria: Categoria::Microcontrolador,
        prefixo: "esp32c3",
        bancada: true,
        recebe_ip: true,
        descricao: "ESP32-C3-MINI-1 (RISC-V, 160 MHz), Wi-Fi e BLE. LED RGB no GPIO8, BOOT no GPIO9; console na UART0 (TX = GPIO21, RX = GPIO20). Emulação em rascunho no esp32sim.",
    },
    TipoDispositivo {
        id: "esp32-c6-devkitc-1",
        nome: "ESP32-C6-DevKitC-1 (32 pinos)",
        categoria: Categoria::Microcontrolador,
        prefixo: "esp32c6",
        bancada: true,
        recebe_ip: true,
        descricao: "ESP32-C6-WROOM-1 N8 (RISC-V, 160 MHz), Wi-Fi 6, BLE e 802.15.4. LED RGB no GPIO8, BOOT no GPIO9; console na UART0 (TX = GPIO16, RX = GPIO17). Emulação em rascunho no esp32sim.",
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
        id: "arduino-mega",
        nome: "Arduino Mega 2560 (ATmega2560)",
        categoria: Categoria::Microcontrolador,
        prefixo: "mega",
        bancada: true,
        recebe_ip: false,
        descricao: "ATmega2560 a 16 MHz, 5 V, sem rede. Pinos D0–D53 e A0–A15; 4 seriais (D0/D1, D18/D19, D16/D17, D14/D15); I2C em D20/D21, SPI em D50–D53; D13 tem o LED da placa.",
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
        descricao: "Modo SPI; cartão em branco de 1 MiB por padrão (propriedade blocos de 512 B)." },    TipoPeca { id: "l298n", nome: "Ponte H dupla L298N (módulo)", pinos: &["ENA", "IN1", "IN2", "IN3", "IN4", "ENB", "OUT1", "OUT2", "OUT3", "OUT4", "VCC", "GND"], propriedades_json: r#"{"jumper_ena":1,"jumper_enb":1}"#,
        descricao: "IN1/IN2 e IN3/IN4 escolhem o sentido de cada motor; ENA/ENB com PWM controlam a velocidade (com o jumper, ficam sempre ligados). OUT1/OUT2 e OUT3/OUT4 vão aos motores." },
    TipoPeca { id: "motor-dc", nome: "Motor DC", pinos: &["M1", "M2"], propriedades_json: r#"{"rpm_max":200,"constante_ms":50}"#,
        descricao: "Gira conforme a tensão média entre M1 e M2 (use uma ponte H, nunca direto no pino)." },
    TipoPeca { id: "motor-passo-28byj48", nome: "Motor de passo 28BYJ-48 com driver ULN2003", pinos: &["IN1", "IN2", "IN3", "IN4", "VCC", "GND"], propriedades_json: r#"{"meios_passos_volta":4096,"freq_max_hz":900}"#,
        descricao: "IN1–IN4 na sequência de meio passo ou passo completo (biblioteca Stepper). 4096 meios passos por volta." },
    TipoPeca { id: "a4988", nome: "Driver de passo A4988 com motor bipolar", pinos: &["EN", "MS1", "MS2", "MS3", "RST", "SLP", "STEP", "DIR", "VMOT", "VDD", "GND"], propriedades_json: r#"{"passos_volta":200}"#,
        descricao: "Um pulso em STEP = um passo no sentido de DIR. MS1–MS3 escolhem o micropasso; EN em nível baixo liga; RST e SLP em nível alto." },
    TipoPeca { id: "touch-esp32", nome: "Eletrodo de toque (touch do ESP32)", pinos: &["T"], propriedades_json: r#"{"tocado":0,"capacitancia_pf":20,"dedo_pf":80}"#,
        descricao: "Ligue T num pino de touch do ESP32 (touchRead). Propriedade tocado = 1 simula o dedo." },
    TipoPeca { id: "encoder-ky040", nome: "Encoder rotativo KY-040", pinos: &["CLK", "DT", "SW", "VCC", "GND"], propriedades_json: r#"{"posicao":0,"pressionado":0,"passo_ms":2}"#,
        descricao: "CLK e DT em quadratura (20 posições por volta); SW fecha para GND ao apertar o eixo." },
    TipoPeca { id: "teclado-4x4", nome: "Teclado matricial 4x4 (membrana)", pinos: &["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"], propriedades_json: r#"{"tecla":0}"#,
        descricao: "Linhas R1–R4 e colunas C1–C4 (biblioteca Keypad). Propriedade tecla: 0 = nenhuma, 1–16 = 1 2 3 A / 4 5 6 B / 7 8 9 C / * 0 # D." },
    TipoPeca { id: "display-7seg", nome: "Display de 7 segmentos (1 dígito)", pinos: &["A", "B", "C", "D", "E", "F", "G", "DP", "COM"], propriedades_json: r#"{"anodo_comum":0}"#,
        descricao: "Cátodo comum: COM no GND e um resistor por segmento. anodo_comum = 1 para o tipo ânodo comum (COM no VCC)." },
    TipoPeca { id: "display-7seg-4", nome: "Display de 7 segmentos (4 dígitos multiplexados)", pinos: &["A", "B", "C", "D", "E", "F", "G", "DP", "DIG1", "DIG2", "DIG3", "DIG4"], propriedades_json: r#"{"anodo_comum":0}"#,
        descricao: "Segmentos compartilhados; DIG1–DIG4 escolhem o dígito (multiplexação, biblioteca SevSeg)." },
    TipoPeca { id: "bme280", nome: "Sensor BME280 (temperatura, pressão e umidade, I2C)", pinos: &["VCC", "GND", "SCL", "SDA", "CSB", "SDO"], propriedades_json: r#"{"temperatura":25.0,"pressao":1013.25,"umidade":50.0}"#,
        descricao: "I2C no endereço 0x76 (SDO em GND) ou 0x77 (SDO em VCC); CSB em VCC. Pressão em hPa." },
    TipoPeca { id: "ds18b20", nome: "Termômetro DS18B20 (1-Wire)", pinos: &["GND", "DQ", "VCC"], propriedades_json: r#"{"temperatura":22.0,"serie":1}"#,
        descricao: "DQ precisa de um resistor de 4,7 kΩ para VCC (biblioteca DallasTemperature). serie muda o número de série (vários no mesmo fio)." },
    TipoPeca { id: "gps-neo6m", nome: "Módulo GPS (NEO-6M, NMEA por UART)", pinos: &["VCC", "GND", "TX", "RX"], propriedades_json: r#"{"latitude":-28.6775,"longitude":-49.3697,"altitude":46.0,"velocidade_kmh":0,"curso":0,"satelites":8,"fixo":1,"baud":9600}"#,
        descricao: "Envia frases NMEA (GGA, RMC) uma vez por segundo pelo TX; ligue no RX de uma serial da placa (TinyGPS++)." },
    TipoPeca { id: "uart", nome: "Terminal serial (UART genérica)", pinos: &["TX", "RX", "GND"], propriedades_json: r#"{"baud":115200,"enviar_byte":0}"#,
        descricao: "Recebe no RX o que a placa transmite e envia pelo TX (propriedade enviar_byte). Para falar com uma segunda serial da placa." },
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
        "LED" | "LED_BUILTIN" => "GPIO2".to_string(),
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
/// Mega 2560: à esquerda alimentação, A0–A15 e os pares do conector duplo (D22, D24… D52); à
/// direita AREF, D13–D0, D14–D21 e os ímpares do conector duplo (D23… D53).
pub const PINOS_MEGA_ESQUERDA: &[&str] = &[
    "RESET", "3V3", "5V", "GND", "GND2", "VIN", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7",
    "A8", "A9", "A10", "A11", "A12", "A13", "A14", "A15", "D22", "D24", "D26", "D28", "D30", "D32",
    "D34", "D36", "D38", "D40", "D42", "D44", "D46", "D48", "D50", "D52", "GND3",
];
pub const PINOS_MEGA_DIREITA: &[&str] = &[
    "AREF", "GND4", "D13", "D12", "D11", "D10", "D9", "D8", "D7", "D6", "D5", "D4", "D3", "D2",
    "D1", "D0", "D14", "D15", "D16", "D17", "D18", "D19", "D20", "D21", "D23", "D25", "D27", "D29",
    "D31", "D33", "D35", "D37", "D39", "D41", "D43", "D45", "D47", "D49", "D51", "D53", "5V_2",
];
pub const PINOS_PICO_ESQUERDA: &[&str] = &[
    "GP0", "GP1", "GND", "GP2", "GP3", "GP4", "GP5", "GND2", "GP6", "GP7", "GP8", "GP9", "GND3",
    "GP10", "GP11", "GP12", "GP13", "GND4", "GP14", "GP15",
];
pub const PINOS_PICO_DIREITA: &[&str] = &[
    "VBUS", "VSYS", "GND5", "3V3", "GP28", "GP27", "GP26", "RUN", "GP22", "GND6", "GP21", "GP20",
    "GP19", "GP18", "GND7", "GP17", "GP16", "GP25",
];

/// ESP32-S3-DevKitC-1 v1.1: J1 (esquerda) e J3 (direita), do pino 1 ao 22, como no guia da
/// Espressif. Pinos repetidos levam sufixo (`3V3_2`, `GND2`…).
pub const PINOS_S3_ESQUERDA: &[&str] = &[
    "3V3", "3V3_2", "RST", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO15", "GPIO16", "GPIO17",
    "GPIO18", "GPIO8", "GPIO3", "GPIO46", "GPIO9", "GPIO10", "GPIO11", "GPIO12", "GPIO13",
    "GPIO14", "5V", "GND",
];
pub const PINOS_S3_DIREITA: &[&str] = &[
    "GND2", "GPIO43", "GPIO44", "GPIO1", "GPIO2", "GPIO42", "GPIO41", "GPIO40", "GPIO39", "GPIO38",
    "GPIO37", "GPIO36", "GPIO35", "GPIO0", "GPIO45", "GPIO48", "GPIO47", "GPIO21", "GPIO20",
    "GPIO19", "GND3", "GND4",
];
/// ESP32-C3-DevKitM-1: J1 e J3, do pino 1 ao 15.
pub const PINOS_C3_ESQUERDA: &[&str] = &[
    "GND", "3V3", "3V3_2", "GPIO2", "GPIO3", "GND2", "RST", "GND3", "GPIO0", "GPIO1", "GPIO10",
    "GND4", "5V", "5V_2", "GND5",
];
pub const PINOS_C3_DIREITA: &[&str] = &[
    "GND6", "GPIO21", "GPIO20", "GND7", "GPIO9", "GPIO8", "GND8", "GPIO7", "GPIO6", "GPIO5",
    "GPIO4", "GND9", "GPIO18", "GPIO19", "GND10",
];
/// ESP32-C6-DevKitC-1: J1 e J3, do pino 1 ao 16 (o 16 de cada lado não é ligado).
pub const PINOS_C6_ESQUERDA: &[&str] = &[
    "3V3", "RST", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO0", "GPIO1", "GPIO8", "GPIO10",
    "GPIO11", "GPIO2", "GPIO3", "5V", "GND", "NC",
];
pub const PINOS_C6_DIREITA: &[&str] = &[
    "GND2", "GPIO16", "GPIO17", "GPIO15", "GPIO23", "GPIO22", "GPIO21", "GPIO20", "GPIO19",
    "GPIO18", "GPIO9", "GND3", "GPIO13", "GPIO12", "GND4", "NC2",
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
        dispositivo: "esp32-s3-devkitc-1",
        familia: "esp32",
        chip: "esp32s3",
        vdd: 3.3,
        pinos_esquerda: PINOS_S3_ESQUERDA,
        pinos_direita: PINOS_S3_DIREITA,
        alimentacao: &[("3V3", 3.3), ("3V3_2", 3.3), ("5V", 5.0)],
        apelidos: "4 = IO4 = D4 = GPIO4; TX = GPIO43; RX = GPIO44; LED = RGB = GPIO38; BOOT = GPIO0; EN = RST; VIN = 5V",
    },
    TipoPlaca {
        dispositivo: "esp32-c3-devkitm-1",
        familia: "esp32",
        chip: "esp32c3",
        vdd: 3.3,
        pinos_esquerda: PINOS_C3_ESQUERDA,
        pinos_direita: PINOS_C3_DIREITA,
        alimentacao: &[("3V3", 3.3), ("3V3_2", 3.3), ("5V", 5.0), ("5V_2", 5.0)],
        apelidos: "4 = IO4 = D4 = GPIO4; TX = GPIO21; RX = GPIO20; LED = RGB = GPIO8; BOOT = GPIO9; EN = RST; VIN = 5V",
    },
    TipoPlaca {
        dispositivo: "esp32-c6-devkitc-1",
        familia: "esp32",
        chip: "esp32c6",
        vdd: 3.3,
        pinos_esquerda: PINOS_C6_ESQUERDA,
        pinos_direita: PINOS_C6_DIREITA,
        alimentacao: &[("3V3", 3.3), ("5V", 5.0)],
        apelidos: "4 = IO4 = D4 = GPIO4; TX = GPIO16; RX = GPIO17; LED = RGB = GPIO8; BOOT = GPIO9; EN = RST; VIN = 5V",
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
        dispositivo: "arduino-mega",
        familia: "avr",
        chip: "atmega2560",
        vdd: 5.0,
        pinos_esquerda: PINOS_MEGA_ESQUERDA,
        pinos_direita: PINOS_MEGA_DIREITA,
        alimentacao: &[("3V3", 3.3), ("5V", 5.0), ("5V_2", 5.0), ("VIN", 7.0)],
        apelidos: "13 = D13 = PB7 = LED; 54..69 = A0..A15; D0/D1 = RX0/TX0, D19/D18 = RX1/TX1, D17/D16 = RX2/TX2, D15/D14 = RX3/TX3; D20 = SDA, D21 = SCL; D50 = MISO, D51 = MOSI, D52 = SCK, D53 = SS",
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
    /// `13`, `PB5`, `LED` → `D13` no Uno; `5`, `GPIO5` → `GP5` no Pico; `IO4`, `TX`, `LED` →
    /// `GPIO4`, `GPIO43`, `GPIO38` na DevKitC-1 do S3).
    pub fn normalizar(&self, nome: &str) -> Option<&'static str> {
        match self.familia {
            "esp32" if self.dispositivo == "esp32-devkit-v1" => normalizar_pino_placa(nome),
            "esp32" => self.normalizar_esp32(nome),
            "avr" if self.dispositivo == "arduino-mega" => self.normalizar_mega(nome),
            "avr" => self.normalizar_uno(nome),
            _ => self.normalizar_pico(nome),
        }
    }

    /// DevKits do S3, C3 e C6: a serigrafia mostra o número (`4`, `IO4`) e TX/RX da UART0.
    fn normalizar_esp32(&self, nome: &str) -> Option<&'static str> {
        let d = detalhes_de(self.dispositivo)?;
        let n = nome.trim().to_uppercase().replace(['.', ' '], "");
        let numero = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
        let alvo = match n.as_str() {
            "TX" | "TX0" | "TXD" | "TXD0" | "U0TXD" => d.uart0.0.to_string(),
            "RX" | "RX0" | "RXD" | "RXD0" | "U0RXD" => d.uart0.1.to_string(),
            "LED" | "LED_BUILTIN" | "RGB" | "RGB_BUILTIN" => d.led?.to_string(),
            "BOOT" => d.botao_boot?.to_string(),
            "33V" | "3V" | "VCC" => "3V3".to_string(),
            "VIN" | "VBUS" => "5V".to_string(),
            "EN" | "RESET" | "CHIP_PU" => "RST".to_string(),
            "GND1" | "G" => "GND".to_string(),
            s if s.starts_with("GPIO") => s.to_string(),
            s if s.starts_with("IO") && numero(&s[2..]) => format!("GPIO{}", &s[2..]),
            s if s.starts_with('D') && numero(&s[1..]) => format!("GPIO{}", &s[1..]),
            s if numero(s) => format!("GPIO{s}"),
            s => s.to_string(),
        };
        self.achar(&alvo)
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

    fn normalizar_mega(&self, nome: &str) -> Option<&'static str> {
        let n = nome.trim().to_uppercase().replace(['.', ' '], "");
        let digitos = |t: &str| t.parse::<u32>().ok();
        let alvo = match n.as_str() {
            "LED" | "LED_BUILTIN" | "PB7" => "D13".to_string(),
            "MISO" => "D50".to_string(),
            "MOSI" => "D51".to_string(),
            "SCK" => "D52".to_string(),
            "SS" => "D53".to_string(),
            "SDA" => "D20".to_string(),
            "SCL" => "D21".to_string(),
            "RX" | "RX0" | "RXD" => "D0".to_string(),
            "TX" | "TX0" | "TXD" => "D1".to_string(),
            "RX1" => "D19".to_string(),
            "TX1" => "D18".to_string(),
            "RX2" => "D17".to_string(),
            "TX2" => "D16".to_string(),
            "RX3" => "D15".to_string(),
            "TX3" => "D14".to_string(),
            "3.3V" | "3V" | "33V" => "3V3".to_string(),
            "VCC" | "+5V" => "5V".to_string(),
            "GND1" => "GND".to_string(),
            "RST" => "RESET".to_string(),
            s if s.starts_with("GPIO") => format!("D{}", digitos(&s[4..])?),
            s if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
                let v = digitos(s)?;
                if v <= 53 {
                    format!("D{v}")
                } else {
                    format!("A{}", v.checked_sub(54)?)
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

    /// Número do pino no chip (`PinoId`): GPIO2 → 2; D13 → 13, A0 → 14 (Uno) ou 54 (Mega);
    /// GP25 → 25.
    pub fn numero_do_pino(&self, pino: &str) -> Option<u16> {
        match self.familia {
            "esp32" => pino.strip_prefix("GPIO")?.parse().ok(),
            "avr" if self.dispositivo == "arduino-mega" => {
                if let Some(n) = pino.strip_prefix('D') {
                    n.parse().ok().filter(|v| *v <= 53)
                } else {
                    let n: u16 = pino.strip_prefix('A')?.parse().ok()?;
                    (n <= 15).then_some(54 + n)
                }
            }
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
            "avr" if self.dispositivo == "arduino-mega" && numero >= 54 => {
                format!("A{}", numero - 54)
            }
            "avr" if self.dispositivo == "arduino-mega" => format!("D{numero}"),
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

/// Pino de strapping: lido pelo chip no boot. Preso no nível errado, o chip não inicia ou entra
/// no modo de gravação.
#[derive(Clone, Debug, Serialize)]
pub struct Strapping {
    pub pino: &'static str,
    /// `true` = o problema é o pino preso na alimentação; `false` = preso no GND.
    pub alto: bool,
    /// Nível do aviso: `erro` ou `alerta`.
    pub nivel: &'static str,
    pub mensagem: &'static str,
}

/// O que é elétrico e específico de cada placa da família ESP32: LED, botão BOOT, console,
/// I2C padrão, pinos só-entrada, ADC2, strapping e pinos que a placa já usa.
#[derive(Clone, Debug, Serialize)]
pub struct DetalhesPlaca {
    pub dispositivo: &'static str,
    /// Nome curto do chip para mensagens (`ESP32-S3`).
    pub chip_nome: &'static str,
    /// LED da placa (`None` = não tem).
    pub led: Option<&'static str>,
    /// O LED é RGB endereçável (WS2812), não um LED comum.
    pub led_rgb: bool,
    /// Botão BOOT (`None` = o GPIO dele não sai no conector, como no DevKit V1 de 30 pinos).
    pub botao_boot: Option<&'static str>,
    /// UART0 (console do monitor serial): TX e RX.
    pub uart0: (&'static str, &'static str),
    /// SDA e SCL padrão do `Wire` no núcleo Arduino desta placa.
    pub i2c_padrao: (&'static str, &'static str),
    pub so_entrada: &'static [&'static str],
    /// Pinos do ADC2 (não leem com o Wi-Fi ligado).
    pub adc2: &'static [&'static str],
    /// Sugestão de pinos analógicos que funcionam com o Wi-Fi (ADC1).
    pub adc1_sugestao: &'static str,
    pub strapping: &'static [Strapping],
    /// Pinos que a placa já usa (USB, console) e o motivo.
    pub reservados: &'static [(&'static str, &'static str)],
}

const MSG_USB: &str = "é do USB nativo (D-/D+); usar como GPIO derruba a porta USB";
const MSG_CONSOLE: &str = "é da UART0, o console do monitor serial";

pub const DETALHES: &[DetalhesPlaca] = &[
    DetalhesPlaca {
        dispositivo: "esp32-devkit-v1",
        chip_nome: "ESP32",
        led: Some("GPIO2"),
        led_rgb: false,
        botao_boot: None,
        uart0: ("GPIO1", "GPIO3"),
        i2c_padrao: ("GPIO21", "GPIO22"),
        so_entrada: SO_ENTRADA,
        adc2: ADC2,
        adc1_sugestao: "GPIO32–39",
        strapping: &[
            Strapping { pino: "GPIO12", alto: true, nivel: "erro",
                mensagem: "GPIO12 em nível alto no boot muda a tensão da flash e o ESP32 não inicia (pino de strapping)." },
        ],
        reservados: &[("GPIO1", MSG_CONSOLE), ("GPIO3", MSG_CONSOLE)],
    },
    DetalhesPlaca {
        dispositivo: "esp32-s3-devkitc-1",
        chip_nome: "ESP32-S3",
        led: Some("GPIO38"),
        led_rgb: true,
        botao_boot: Some("GPIO0"),
        uart0: ("GPIO43", "GPIO44"),
        i2c_padrao: ("GPIO8", "GPIO9"),
        so_entrada: &[],
        adc2: &["GPIO11", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO16", "GPIO17", "GPIO18", "GPIO19", "GPIO20"],
        adc1_sugestao: "GPIO1–10",
        strapping: &[
            Strapping { pino: "GPIO45", alto: true, nivel: "erro",
                mensagem: "GPIO45 em nível alto no boot põe o VDD_SPI em 1,8 V; a flash de 3,3 V da DevKitC-1 não responde e o ESP32-S3 não inicia (pino de strapping)." },
            Strapping { pino: "GPIO0", alto: false, nivel: "alerta",
                mensagem: "GPIO0 em GND no boot: o ESP32-S3 entra no modo de gravação e não roda o programa (pino de strapping; é o botão BOOT)." },
            Strapping { pino: "GPIO46", alto: true, nivel: "alerta",
                mensagem: "GPIO46 em nível alto no boot (strapping): com o GPIO0 em GND o modo de boot fica inválido; deixe o GPIO46 solto ou em GND." },
        ],
        reservados: &[("GPIO19", MSG_USB), ("GPIO20", MSG_USB), ("GPIO43", MSG_CONSOLE), ("GPIO44", MSG_CONSOLE)],
    },
    DetalhesPlaca {
        dispositivo: "esp32-c3-devkitm-1",
        chip_nome: "ESP32-C3",
        led: Some("GPIO8"),
        led_rgb: true,
        botao_boot: Some("GPIO9"),
        uart0: ("GPIO21", "GPIO20"),
        i2c_padrao: ("GPIO8", "GPIO9"),
        so_entrada: &[],
        adc2: &["GPIO5"],
        adc1_sugestao: "GPIO0–4",
        strapping: &[
            Strapping { pino: "GPIO9", alto: false, nivel: "alerta",
                mensagem: "GPIO9 em GND no boot: o ESP32-C3 entra no modo de gravação e não roda o programa (pino de strapping; é o botão BOOT)." },
            Strapping { pino: "GPIO8", alto: false, nivel: "alerta",
                mensagem: "GPIO8 em GND no boot (strapping): com o GPIO9 em GND a gravação pela serial não funciona. O GPIO8 também liga o LED RGB da placa." },
            Strapping { pino: "GPIO2", alto: false, nivel: "alerta",
                mensagem: "GPIO2 em GND no boot (strapping): o ESP32-C3 pode não iniciar; deixe-o em nível alto." },
        ],
        reservados: &[("GPIO18", MSG_USB), ("GPIO19", MSG_USB), ("GPIO20", MSG_CONSOLE), ("GPIO21", MSG_CONSOLE)],
    },
    DetalhesPlaca {
        dispositivo: "esp32-c6-devkitc-1",
        chip_nome: "ESP32-C6",
        led: Some("GPIO8"),
        led_rgb: true,
        botao_boot: Some("GPIO9"),
        uart0: ("GPIO16", "GPIO17"),
        i2c_padrao: ("GPIO23", "GPIO22"),
        so_entrada: &[],
        adc2: &[],
        adc1_sugestao: "GPIO0–6",
        strapping: &[
            Strapping { pino: "GPIO9", alto: false, nivel: "alerta",
                mensagem: "GPIO9 em GND no boot: o ESP32-C6 entra no modo de gravação e não roda o programa (pino de strapping; é o botão BOOT)." },
            Strapping { pino: "GPIO8", alto: false, nivel: "alerta",
                mensagem: "GPIO8 em GND no boot (strapping): com o GPIO9 em GND a gravação pela serial não funciona. O GPIO8 também liga o LED RGB da placa." },
        ],
        reservados: &[("GPIO12", MSG_USB), ("GPIO13", MSG_USB), ("GPIO16", MSG_CONSOLE), ("GPIO17", MSG_CONSOLE)],
    },
];

/// Detalhes elétricos da placa de um tipo de dispositivo (só a família ESP32 por enquanto).
pub fn detalhes_de(tipo_dispositivo: &str) -> Option<&'static DetalhesPlaca> {
    DETALHES.iter().find(|d| d.dispositivo == tipo_dispositivo)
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
            "detalhes": detalhes_de(p.dispositivo),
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

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn placas_esp32_tem_pinos_unicos_e_detalhes_que_existem() {
        for d in DETALHES {
            let placa = placa_de(d.dispositivo).expect("toda placa com detalhes está em PLACAS");
            assert_eq!(placa.familia, "esp32");
            assert!(tipo_dispositivo(d.dispositivo).is_some_and(|t| t.bancada));
            let pinos: Vec<_> = placa.pinos().collect();
            let unicos: BTreeSet<_> = pinos.iter().collect();
            assert_eq!(
                pinos.len(),
                unicos.len(),
                "pino repetido em {}",
                d.dispositivo
            );
            let existe = |p: &str| pinos.contains(&p) && placa.eh_io(p);
            let mut usados = vec![d.uart0.0, d.uart0.1, d.i2c_padrao.0, d.i2c_padrao.1];
            usados.extend(d.led);
            usados.extend(d.botao_boot);
            usados.extend(d.so_entrada.iter().copied());
            usados.extend(d.adc2.iter().copied());
            usados.extend(d.strapping.iter().map(|s| s.pino));
            usados.extend(d.reservados.iter().map(|r| r.0));
            for p in usados {
                assert!(
                    existe(p),
                    "{}: {p} não é pino de E/S da placa",
                    d.dispositivo
                );
            }
            for (p, _) in placa.alimentacao {
                assert!(pinos.contains(p), "{}: alimentação {p}", d.dispositivo);
            }
        }
    }

    #[test]
    fn pinagem_das_devkits_bate_com_o_guia_da_espressif() {
        let s3 = placa_de("esp32-s3-devkitc-1").unwrap();
        assert_eq!((s3.pinos_esquerda.len(), s3.pinos_direita.len()), (22, 22));
        assert_eq!(s3.chip, "esp32s3");
        let c3 = placa_de("esp32-c3-devkitm-1").unwrap();
        assert_eq!((c3.pinos_esquerda.len(), c3.pinos_direita.len()), (15, 15));
        let c6 = placa_de("esp32-c6-devkitc-1").unwrap();
        assert_eq!((c6.pinos_esquerda.len(), c6.pinos_direita.len()), (16, 16));
        // GPIOs que cada DevKit põe no conector (os da flash/PSRAM ficam de fora).
        let gpios = |p: &TipoPlaca| -> BTreeSet<u16> {
            p.pinos().filter_map(|n| p.numero_do_pino(n)).collect()
        };
        let s3_esperado: BTreeSet<u16> = (0..=21).chain(35..=48).collect();
        assert_eq!(gpios(s3), s3_esperado);
        assert_eq!(gpios(c3), (0..=10).chain(18..=21).collect());
        assert_eq!(
            gpios(c6),
            (0..=23).filter(|n| !(14..=14).contains(n)).collect()
        );
    }

    #[test]
    fn apelidos_das_devkits_novas() {
        let s3 = placa_de("esp32-s3-devkitc-1").unwrap();
        assert_eq!(s3.normalizar("IO4"), Some("GPIO4"));
        assert_eq!(s3.normalizar("4"), Some("GPIO4"));
        assert_eq!(s3.normalizar("d48"), Some("GPIO48"));
        assert_eq!(s3.normalizar("TX"), Some("GPIO43"));
        assert_eq!(s3.normalizar("rx"), Some("GPIO44"));
        assert_eq!(s3.normalizar("LED"), Some("GPIO38"));
        assert_eq!(s3.normalizar("BOOT"), Some("GPIO0"));
        assert_eq!(s3.normalizar("EN"), Some("RST"));
        assert_eq!(s3.normalizar("3.3V"), Some("3V3"));
        assert_eq!(s3.normalizar("VIN"), Some("5V"));
        assert_eq!(
            s3.normalizar("GPIO26"),
            None,
            "GPIO26–34 são da flash/PSRAM"
        );
        let c3 = placa_de("esp32-c3-devkitm-1").unwrap();
        assert_eq!(c3.normalizar("TX"), Some("GPIO21"));
        assert_eq!(c3.normalizar("LED"), Some("GPIO8"));
        assert_eq!(c3.normalizar("BOOT"), Some("GPIO9"));
        assert_eq!(c3.normalizar("GPIO11"), None);
        let c6 = placa_de("esp32-c6-devkitc-1").unwrap();
        assert_eq!(c6.normalizar("RX"), Some("GPIO17"));
        assert_eq!(c6.normalizar("23"), Some("GPIO23"));
        assert_eq!(c6.normalizar("GPIO14"), None);
        // O DevKit V1 continua com os apelidos dele, e ganha LED.
        let v1 = placa_de("esp32-devkit-v1").unwrap();
        assert_eq!(v1.normalizar("VP"), Some("GPIO36"));
        assert_eq!(v1.normalizar("LED"), Some("GPIO2"));
        assert_eq!(
            v1.normalizar("BOOT"),
            None,
            "o GPIO0 não sai no conector de 30 pinos"
        );
    }

    #[test]
    fn catalogo_json_leva_os_detalhes() {
        let j = catalogo_json();
        let s3 = j["placas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["dispositivo"] == "esp32-s3-devkitc-1")
            .unwrap();
        assert_eq!(s3["chip"], "esp32s3");
        assert_eq!(s3["detalhes"]["led"], "GPIO38");
        assert_eq!(s3["detalhes"]["strapping"][0]["pino"], "GPIO45");
        let uno = j["placas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["dispositivo"] == "arduino-uno")
            .unwrap();
        assert!(uno["detalhes"].is_null());
    }
}
