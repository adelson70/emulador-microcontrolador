//! Comportamento das peças (fase 4): protocolos e modelos que reagem a eventos de pino datados
//! em ns. Não depende do núcleo do emulador: o integrador liga as peças ao circuito depois.
//!
//! - `Peca` (trait): recebe níveis resolvidos dos nós e devolve o que passa a dirigir.
//! - Barramentos: `i2c` (escravo e decodificador), `spi` (escravo e decodificador).
//! - Barramentos e protocolos genéricos: `uart` (8N1) e `umfio` (1-Wire, escravo com ROM).
//! - Peças: DHT22, HC-SR04, SSD1306, LCD I2C, servo, NeoPixel, MPU6050, buzzer, relé, botão,
//!   potenciômetro, LDR, NTC, cartão SD, L298N, motor DC, motor de passo 28BYJ-48 (ULN2003),
//!   A4988, touch do ESP32, encoder KY-040, teclado 4x4, display de 7 segmentos (1 e 4
//!   dígitos), BME280, DS18B20, GPS NMEA e terminal UART.
//! - `declarativa`: peças em JSON + SVG carregadas de uma pasta do usuário.
//! - Rádio (`radio`): SX1276 (LoRa) e nRF24L01+, ligados ao "ar" do crate `radio`.
//! - `Banco`: mini-circuito digital para testar peças sem o núcleo.
//!
//! Veja `pecas/README.md`, `docs/progresso/f4-pecas.md` e `docs/progresso/f4-pecas-mais.md`.

#[macro_use]
mod tipos;
mod agenda;
mod analogicas;
mod banco;
pub mod bme280;
mod botao;
mod buzzer;
pub mod declarativa;
mod dht22;
pub mod ds18b20;
pub mod entradas;
pub mod gps;
mod hcsr04;
pub mod i2c;
mod json;
mod lcd;
pub mod motores;
mod mpu6050;
mod neopixel;
pub mod passo;
pub mod png;
pub mod radio;
mod rele;
mod sdcard;
pub mod segmentos;
mod servo;
pub mod spi;
mod ssd1306;
pub mod uart;
pub mod umfio;

pub use agenda::Agenda;
pub use analogicas::{Ldr, Ntc, Potenciometro};
pub use banco::Banco;
pub use bme280::Bme280;
pub use botao::Botao;
pub use buzzer::Buzzer;
pub use declarativa::PecaDeclarativa;
pub use dht22::Dht22;
pub use ds18b20::Ds18b20;
pub use entradas::{Encoder, Teclado, Touch};
pub use gps::Gps;
pub use hcsr04::HcSr04;
pub use lcd::Lcd;
pub use motores::{L298n, MotorDc};
pub use mpu6050::Mpu6050;
pub use neopixel::NeoPixel;
pub use passo::{Motor28byj48, A4988};
pub use rele::Rele;
pub use sdcard::SdCard;
pub use segmentos::Display7Seg;
pub use servo::Servo;
pub use ssd1306::Ssd1306;
pub use tipos::*;
pub use uart::Uart;

/// Tipos de peça nativos (em Rust) deste crate, na ordem do catálogo. As declarativas
/// carregadas estão em `declarativa::tipos()`.
pub fn tipos() -> &'static [&'static InfoTipo] {
    &[
        &botao::INFO,
        &analogicas::INFO_POT,
        &analogicas::INFO_LDR,
        &analogicas::INFO_NTC,
        &buzzer::INFO,
        &rele::INFO,
        &dht22::INFO,
        &hcsr04::INFO,
        &servo::INFO,
        &ssd1306::INFO,
        &lcd::INFO_16X2,
        &lcd::INFO_20X4,
        &neopixel::INFO,
        &mpu6050::INFO,
        &sdcard::INFO,
        &radio::INFO_SX1276,
        &radio::INFO_NRF24,
        &motores::INFO_L298N,
        &motores::INFO_MOTOR,
        &passo::INFO_28BYJ48,
        &passo::INFO_A4988,
        &entradas::INFO_TOUCH,
        &entradas::INFO_ENCODER,
        &entradas::INFO_TECLADO,
        &segmentos::INFO_1,
        &segmentos::INFO_4,
        &bme280::INFO,
        &ds18b20::INFO,
        &gps::INFO,
        &uart::INFO,
    ]
}

/// Descrição de um tipo pelo id (o mesmo `id` do catálogo do laboratório). Procura nas
/// nativas e depois nas declarativas registradas.
pub fn info(id: &str) -> Option<&'static InfoTipo> {
    tipos()
        .iter()
        .copied()
        .find(|t| t.id == id)
        .or_else(|| declarativa::info(id))
}

/// Cria uma peça nova com as propriedades padrão.
pub fn criar(id: &str) -> Option<Box<dyn Peca>> {
    info(id).map(|t| (t.criar)())
}
