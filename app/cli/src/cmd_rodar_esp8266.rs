//! `emulador-mcu rodar --chip esp8266 [--placa nodemcu|d1-mini|esp-01] [--rom rom.bin]`: roda um
//! firmware de ESP8266 (imagem `0xE9` do esptool, imagem inteira do núcleo Arduino ou ELF) sem
//! tela, mostra a UART0 no terminal e, com `--trace-gpio`, as mudanças de nível dos pinos.
//!
//! Sem `--rom` o boot é direto (a ROM do ESP8266 não pode ser baixada com licença livre): as
//! funções da ROM mais usadas são feitas em Rust e a execução para, com o nome, numa que falte.

use anyhow::{bail, Context, Result};
use mcu_esp8266::{Esp8266, Placa};
use nucleo::{Estado, Firmware, Instante, Microcontrolador, Nivel};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `--chip esp8266` (e apelidos).
pub fn eh_esp8266(chip: Option<&str>) -> bool {
    chip.is_some_and(|c| {
        matches!(
            c.to_ascii_lowercase().replace(['-', '_'], "").as_str(),
            "esp8266" | "esp8266ex" | "lx106"
        )
    })
}

pub struct Opcoes {
    pub firmware: Option<PathBuf>,
    pub placa: Option<String>,
    pub rom: Option<PathBuf>,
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
    let placa = match &o.placa {
        None => mcu_esp8266::placa::NODEMCU,
        Some(id) => Placa::por_id(id).with_context(|| {
            let ids: Vec<_> = mcu_esp8266::PLACAS.iter().map(|p| p.id).collect();
            format!(
                "placa {id} desconhecida para o ESP8266; use {}",
                ids.join(", ")
            )
        })?,
    };
    let caminho = o
        .firmware
        .as_ref()
        .context("informe o firmware do ESP8266 (.bin do esptool/Arduino ou .elf)")?;
    let dados = std::fs::read(caminho)
        .with_context(|| format!("não consegui ler {}", caminho.display()))?;

    let mut mcu = Esp8266::com_placa(placa);
    eprintln!("[emulador] placa: {}", placa.nome);
    let formato = mcu
        .carregar(Firmware::Arquivo(&dados))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    eprintln!("[emulador] firmware {} ({formato:?})", caminho.display());
    if let Some(rom) = &o.rom {
        let bytes =
            std::fs::read(rom).with_context(|| format!("não consegui ler {}", rom.display()))?;
        mcu.carregar_rom(&bytes).map_err(anyhow::Error::msg)?;
        mcu.iniciar_pela_rom().map_err(anyhow::Error::msg)?;
        eprintln!("[emulador] boot pela ROM {}", rom.display());
    } else {
        eprintln!("[emulador] boot direto (sem ROM; funções da ROM feitas em Rust)");
    }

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
        if let Some(t) = trace.as_mut() {
            for e in mcu.eventos_pino() {
                let nivel = if e.nivel == Nivel::Alto {
                    "alto"
                } else {
                    "baixo"
                };
                writeln!(t, "[gpio] {} {} {nivel}", e.t, e.pino)?;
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
    let desconhecidos = mcu.registradores_desconhecidos();
    if !desconhecidos.is_empty() {
        let lista: Vec<_> = desconhecidos.iter().map(|a| format!("{a:#010x}")).collect();
        eprintln!(
            "[emulador] registradores não modelados que o firmware usou: {}",
            lista.join(" ")
        );
    }
    match estado {
        Estado::Rodando => Ok(()),
        Estado::Parado(m) => Err(anyhow::anyhow!(m)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_o_chip() {
        assert!(eh_esp8266(Some("ESP8266")));
        assert!(eh_esp8266(Some("esp-8266")));
        assert!(!eh_esp8266(Some("esp32")));
        assert!(!eh_esp8266(None));
    }

    #[test]
    fn roda_o_exemplo_pisca() {
        let pasta = std::env::temp_dir().join(format!("emu-esp8266-cli-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let fw = pasta.join("pisca.bin");
        std::fs::write(
            &fw,
            include_bytes!("../../../mcus/esp8266/exemplos/pisca.bin"),
        )
        .unwrap();
        let trace = pasta.join("gpio.txt");
        executar(Opcoes {
            firmware: Some(fw),
            placa: Some("d1-mini".into()),
            rom: None,
            trace_gpio: Some(trace.clone()),
            segundos: 1.2,
            so_esp32: vec![],
        })
        .unwrap();
        let t = std::fs::read_to_string(&trace).unwrap();
        assert!(t.contains("GPIO2 alto"), "{t}");
        let erro = executar(Opcoes {
            firmware: None,
            placa: Some("uno".into()),
            rom: None,
            trace_gpio: None,
            segundos: 1.0,
            so_esp32: vec![],
        })
        .unwrap_err();
        assert!(erro.to_string().contains("nodemcu"), "{erro}");
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
