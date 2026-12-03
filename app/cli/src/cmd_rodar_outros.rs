//! `emulador-mcu rodar --chip atmega328p|rp2040`: o mesmo comando do ESP32, para o Arduino Uno
//! (AVR) e o Raspberry Pi Pico (RP2040). Sem tela: roda o firmware, mostra a UART0 no terminal
//! e, com `--trace-gpio`, as mudanças de modo e nível dos pinos.

use anyhow::{bail, Context, Result};
use execucao::{criar_por_chip, ler_firmware, McuLigado, ModoMcu};
use nucleo::{Estado, Instante};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Chips tratados aqui (o resto do `rodar` é do ESP32).
pub fn eh_outro_chip(chip: Option<&str>) -> bool {
    chip.is_some_and(|c| {
        matches!(
            c.to_ascii_lowercase().replace(['-', '_'], "").as_str(),
            "atmega328p" | "avr" | "arduinouno" | "rp2040" | "pico"
        )
    })
}

pub struct Opcoes {
    pub firmware: Option<PathBuf>,
    pub chip: String,
    pub trace_gpio: Option<PathBuf>,
    pub segundos: f64,
    /// Opções que só o ESP32 usa: se vierem, o pedido está errado.
    pub so_esp32: Vec<&'static str>,
}

pub fn executar(o: Opcoes) -> Result<()> {
    if !(o.segundos.is_finite() && o.segundos > 0.0) {
        bail!("--segundos precisa ser um número maior que zero");
    }
    if !o.so_esp32.is_empty() {
        bail!(
            "{} só vale para a família ESP32 (--chip esp32, esp32s3, esp32c3 ou esp32c6)",
            o.so_esp32.join(", ")
        );
    }
    let caminho = o
        .firmware
        .as_ref()
        .context("informe o firmware (.hex ou .bin no AVR; .uf2 ou .bin no RP2040)")?;
    let mut mcu: Box<dyn McuLigado> = criar_por_chip(&o.chip, None).map_err(anyhow::Error::msg)?;
    let info = mcu.info();
    eprintln!("[emulador] placa: {}", info.placa.nome);
    let fw = ler_firmware(info.familia, caminho.to_str(), None, None, None, None)
        .map_err(anyhow::Error::msg)?;
    let formato = execucao::firmware::carregar(mcu.as_mut(), &fw).map_err(anyhow::Error::msg)?;
    eprintln!("[emulador] firmware {} ({formato:?})", fw.nome);

    let mut trace: Option<Box<dyn Write>> = match &o.trace_gpio {
        None => None,
        Some(p) if p.as_os_str() == "-" => Some(Box::new(std::io::stderr())),
        Some(p) => Some(Box::new(std::io::BufWriter::new(
            std::fs::File::create(p)
                .with_context(|| format!("não consegui criar {}", p.display()))?,
        ))),
    };
    mcu.observar_pinos(trace.is_some());

    let inicio = Instant::now();
    let alvo = Instante::de_segundos(o.segundos);
    let fatia = Duration::from_millis(50);
    let mut stdout = std::io::stdout().lock();
    let mut estado = Estado::Rodando;
    while mcu.agora() < alvo {
        estado = mcu.executar_ate((mcu.agora() + fatia).min(alvo));
        stdout.write_all(&mcu.uart_ler(0).map_err(|e| anyhow::anyhow!("{e}"))?)?;
        stdout.flush()?;
        // o chip guarda os eventos mesmo sem trace; sem trace, descarta para não acumular
        let eventos = mcu.eventos_modo();
        if let Some(t) = trace.as_mut() {
            for e in eventos {
                let texto = match e.modo {
                    ModoMcu::Saida(true) => "alto",
                    ModoMcu::Saida(false) => "baixo",
                    ModoMcu::Entrada => "entrada",
                    ModoMcu::EntradaPullUp => "entrada_pull_up",
                    ModoMcu::EntradaPullDown => "entrada_pull_down",
                };
                writeln!(t, "[gpio] {} {} {texto}", e.t, e.pino)?;
            }
        }
        if estado != Estado::Rodando {
            break;
        }
    }
    if let Some(t) = trace.as_mut() {
        t.flush()?;
    }
    let real = inicio.elapsed().as_secs_f64();
    let emulado = mcu.agora().segundos();
    eprintln!(
        "\n[emulador] {}: {emulado:.3} s emulados em {real:.2} s reais ({:.2}x)",
        match &estado {
            Estado::Rodando => "fim do tempo".to_string(),
            Estado::Parado(m) => format!("parou ({m})"),
        },
        emulado / real.max(1e-9),
    );
    match estado {
        Estado::Rodando => Ok(()),
        Estado::Parado(m) => Err(anyhow::anyhow!(m)),
    }
}
