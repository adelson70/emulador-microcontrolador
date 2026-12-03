//! Gera os firmwares de exemplo do ESP8266 (código nosso, MIT OR Apache-2.0):
//!
//! ```text
//! cargo run -p mcu-esp8266 --example gerar -- mcus/esp8266/exemplos
//! ```
//!
//! Um teste de ouro confere que `exemplos/pisca.bin` é igual ao que este gerador produz.

#[path = "../testes/comum/montador.rs"]
mod montador;
#[path = "../testes/comum/programas.rs"]
mod programas;

fn main() -> std::io::Result<()> {
    let pasta = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let caminho = std::path::Path::new(&pasta).join("pisca.bin");
    std::fs::write(&caminho, programas::pisca().serializar())?;
    println!("{}", caminho.display());
    Ok(())
}
