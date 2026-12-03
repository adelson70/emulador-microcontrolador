//! Compila os esboços de `testes/esbocos/` com o `arduino-cli` que o app já baixou (pasta de
//! dados do app, núcleo arduino:avr isolado) e devolve o Intel HEX.
//!
//! Os HEX não ficam no repositório: eles levam o núcleo do Arduino (LGPL) compilado junto. Sem o
//! `arduino-cli` o teste é pulado com um aviso; com `EMU_EXIGIR_ARDUINO=1` ele falha.
//!
//! Onde procurar (nesta ordem):
//! - `EMU_ARDUINO_CLI` (o executável) e `EMU_ARDUINO_RAIZ` (a pasta isolada do núcleo, com
//!   `dados/`, `downloads/`, `usuario/` e `cache/`);
//! - a pasta de dados do app (a mesma do crate `compilar`): `EMULADOR_DADOS`, senão
//!   `%LOCALAPPDATA%\emulador-mcu` no Windows ou `$XDG_DATA_HOME/emulador-mcu` (ou
//!   `~/.local/share/emulador-mcu`) no Linux, com `ferramentas/arduino-cli-*/` e
//!   `arduino/arduino-avr-*/`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// Um arduino-cli por vez: todos usam a mesma pasta de cache.
static TRAVA: Mutex<()> = Mutex::new(());

fn pasta_dados() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("EMULADOR_DADOS") {
        return Some(PathBuf::from(p));
    }
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("emulador-mcu"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|p| p.join("emulador-mcu"))
    }
}

/// A subpasta de `pasta` cujo nome começa com `prefixo` (a de versão mais alta, pelo nome).
fn subpasta(pasta: &Path, prefixo: &str) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefixo))
        .map(|e| e.path())
        .collect();
    v.sort();
    v.pop()
}

fn localizar() -> Option<(PathBuf, PathBuf)> {
    if let (Some(cli), Some(raiz)) = (
        std::env::var_os("EMU_ARDUINO_CLI"),
        std::env::var_os("EMU_ARDUINO_RAIZ"),
    ) {
        return Some((cli.into(), raiz.into()));
    }
    let dados = pasta_dados()?;
    let exe = if cfg!(windows) {
        "arduino-cli.exe"
    } else {
        "arduino-cli"
    };
    let cli = subpasta(&dados.join("ferramentas"), "arduino-cli-")?.join(exe);
    let raiz = subpasta(&dados.join("arduino"), "arduino-avr-")?;
    (cli.is_file() && raiz.join("instalado.txt").is_file()).then_some((cli, raiz))
}

fn exigir() -> bool {
    std::env::var("EMU_EXIGIR_ARDUINO").is_ok_and(|v| v == "1")
}

/// Compila `testes/esbocos/<nome>` para a placa `fqbn` (com propriedades extras de build) e
/// devolve o HEX. `None` = sem arduino-cli (teste pulado).
pub fn compilar(nome: &str, fqbn: &str, propriedades: &[&str]) -> Option<String> {
    let Some((cli, raiz)) = localizar() else {
        assert!(
            !exigir(),
            "EMU_EXIGIR_ARDUINO=1, mas o arduino-cli do app não foi achado"
        );
        eprintln!("pulado: arduino-cli não encontrado (rode uma compilação AVR no app antes)");
        return None;
    };
    let esboco = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testes")
        .join("esbocos")
        .join(nome);
    let marca = format!("{fqbn}{propriedades:?}")
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
    let saida = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("esbocos-avr")
        .join(format!("{nome}-{marca:016x}"));
    let hex = saida.join(format!("{nome}.ino.hex"));
    let fonte = esboco.join(format!("{nome}.ino"));
    let _g = TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    let atual = |h: &Path| -> bool {
        let (Ok(a), Ok(b)) = (std::fs::metadata(h), std::fs::metadata(&fonte)) else {
            return false;
        };
        matches!((a.modified(), b.modified()), (Ok(x), Ok(y)) if x >= y)
    };
    if !atual(&hex) {
        let mut c = Command::new(&cli);
        // Com propriedades extras (ex.: `build.f_cpu`), o arduino-cli reaproveita os objetos e o
        // `core.a` do cache sem recompilar: o HEX "a 20 MHz" saía igual ao de 16 MHz. Então cada
        // combinação de propriedades ganha pasta de build e cache próprias.
        let cache = if propriedades.is_empty() {
            raiz.join("cache")
        } else {
            saida.join("cache")
        };
        c.env("ARDUINO_DIRECTORIES_DATA", raiz.join("dados"))
            .env("ARDUINO_DIRECTORIES_DOWNLOADS", raiz.join("downloads"))
            .env("ARDUINO_DIRECTORIES_USER", raiz.join("usuario"))
            .env("ARDUINO_BUILD_CACHE_PATH", cache)
            .env("ARDUINO_UPDATER_ENABLE_NOTIFICATION", "false")
            .env("ARDUINO_METRICS_ENABLED", "false")
            .args(["compile", "--no-color", "-b", fqbn, "--output-dir"])
            .arg(&saida);
        if !propriedades.is_empty() {
            c.arg("--build-path").arg(saida.join("build"));
        }
        for p in propriedades {
            c.args(["--build-property", p]);
        }
        c.arg(&esboco);
        let o = c.output().expect("não consegui rodar o arduino-cli");
        assert!(
            o.status.success(),
            "arduino-cli falhou em {nome}:\n{}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }
    Some(std::fs::read_to_string(&hex).expect("HEX não gerado"))
}
