//! `emulador-mcu compilar <pasta> [--fqbn ...]`: compila um sketch Arduino com o arduino-cli
//! baixado sob demanda (crate `compilar`, D9). Fica num arquivo próprio para não misturar com os
//! outros subcomandos.

use anyhow::{bail, Result};
use clap::Args;
use compilar::{Pedido, TipoArtefato};
use std::path::PathBuf;

#[derive(Args)]
pub struct Argumentos {
    /// Pasta do sketch (ou um arquivo .ino dentro dela).
    pasta: PathBuf,
    /// Placa (FQBN), ex.: arduino:avr:uno, esp32:esp32:esp32. Sem isto vale o `default_fqbn` do
    /// sketch.yaml, ou esp32:esp32:esp32.
    #[arg(long)]
    fqbn: Option<String>,
    /// Versão do núcleo para este projeto, ex.: 2.0.17. Sem isto vale a versão fixada do app.
    #[arg(long)]
    nucleo_versao: Option<String>,
    /// Biblioteca do gerenciador do Arduino a instalar antes (pode repetir).
    #[arg(long = "biblioteca")]
    bibliotecas: Vec<String>,
    /// Pasta de saída dos artefatos. Padrão: <pasta>/build/<fqbn>.
    #[arg(long)]
    saida: Option<PathBuf>,
    /// Não baixa nada: usa só o que já está na pasta de dados.
    #[arg(long)]
    sem_baixar: bool,
    /// Gera a imagem LittleFS de <pasta>/data com este tamanho em bytes (padrão do ESP32 de 4 MB:
    /// 1441792). Sem valor, usa o padrão.
    #[arg(long, num_args = 0..=1, default_missing_value = "1441792")]
    littlefs: Option<u32>,
}

pub fn executar(a: Argumentos) -> Result<()> {
    let mut pedido = Pedido::novo(a.pasta);
    pedido.fqbn = a.fqbn;
    pedido.nucleo_versao = a.nucleo_versao;
    pedido.bibliotecas = a.bibliotecas;
    pedido.saida = a.saida;
    pedido.permitir_download = !a.sem_baixar;
    pedido.littlefs = a.littlefs;

    let r = compilar::compilar(&pedido, &|m| eprintln!("[compilar] {m}"))
        .map_err(anyhow::Error::msg)?;

    print!("{}", r.saida);
    if !r.saida.ends_with('\n') {
        println!();
    }
    for d in &r.dicas {
        eprintln!("\n[dica] {}", d.formatar());
    }
    if r.sucesso {
        eprintln!("\n[compilar] pronto: {} ({})", r.fqbn, r.nucleo);
        for art in &r.artefatos {
            let tipo = match art.tipo {
                TipoArtefato::Hex => "hex",
                TipoArtefato::Bin => "bin",
                TipoArtefato::Elf => "elf",
                TipoArtefato::Mapa => "map",
                TipoArtefato::Uf2 => "uf2",
                TipoArtefato::LittleFs => "littlefs",
                TipoArtefato::Outro => "outro",
            };
            eprintln!(
                "  {tipo:8} {:>9} bytes  {}",
                art.tamanho,
                art.caminho.display()
            );
        }
        if let Some(u) = r.uso {
            eprintln!(
                "  flash {}/{} bytes{}",
                u.flash_usada,
                u.flash_total,
                match (u.ram_usada, u.ram_total) {
                    (Some(a), Some(t)) => format!(", RAM {a}/{t} bytes"),
                    _ => String::new(),
                }
            );
        }
        Ok(())
    } else {
        bail!("a compilação falhou")
    }
}
