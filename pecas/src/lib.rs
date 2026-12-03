//! Comportamento das peças (fase 4): protocolos e modelos que reagem a eventos de pino datados
//! em ns. Não depende do núcleo do emulador: o integrador liga as peças ao circuito depois.
//!
//! - `Peca` (trait): recebe níveis resolvidos dos nós e devolve o que passa a dirigir.
//! - Barramentos: `i2c` (escravo e decodificador), `spi` (escravo e decodificador).
//! - Peças: DHT22, HC-SR04, SSD1306, LCD I2C, servo, NeoPixel, MPU6050, buzzer, relé, botão,
//!   potenciômetro, LDR, NTC, cartão SD.
//! - Rádio (`radio`): SX1276 (LoRa) e nRF24L01+, ligados ao "ar" do crate `radio`.
//! - `Banco`: mini-circuito digital para testar peças sem o núcleo.
//!
//! Veja `pecas/README.md` e `docs/progresso/f4-pecas.md`.

#[macro_use]
mod tipos;
mod agenda;
mod analogicas;
mod banco;
mod botao;
mod buzzer;
mod dht22;
mod hcsr04;
pub mod i2c;
mod lcd;
mod mpu6050;
mod neopixel;
pub mod png;
pub mod radio;
mod rele;
mod sdcard;
mod servo;
pub mod spi;
mod ssd1306;

pub use agenda::Agenda;
pub use analogicas::{Ldr, Ntc, Potenciometro};
pub use banco::Banco;
pub use botao::Botao;
pub use buzzer::Buzzer;
pub use dht22::Dht22;
pub use hcsr04::HcSr04;
pub use lcd::Lcd;
pub use mpu6050::Mpu6050;
pub use neopixel::NeoPixel;
pub use rele::Rele;
pub use sdcard::SdCard;
pub use servo::Servo;
pub use ssd1306::Ssd1306;
pub use tipos::*;

/// Todos os tipos de peça deste crate, na ordem do catálogo.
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
    ]
}

/// Descrição de um tipo pelo id (o mesmo `id` do catálogo do laboratório).
pub fn info(id: &str) -> Option<&'static InfoTipo> {
    tipos().iter().copied().find(|t| t.id == id)
}

/// Cria uma peça nova com as propriedades padrão.
pub fn criar(id: &str) -> Option<Box<dyn Peca>> {
    info(id).map(|t| (t.criar)())
}
