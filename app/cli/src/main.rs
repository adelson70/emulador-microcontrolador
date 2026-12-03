//! `emulador-mcu`: um executável só.
//!
//! - `emulador-mcu abrir [arquivo.json]` — abre o laboratório na interface (navegador local).
//! - `emulador-mcu mcp` — servidor MCP por stdio para agentes de IA. Se o app já estiver aberto,
//!   comanda esse app (o usuário vê o agente ao vivo); senão, abre um e mostra a interface.
//! - `emulador-mcu rodar <firmware> [--placa devkit-v1] [--flash arquivo.bin] [--trace-gpio]` —
//!   executa um firmware de ESP32 (imagem da flash, app `.bin` ou ELF) sem tela e mostra a UART0
//!   no terminal (fase 1).
//!   Com `--chip atmega328p` (Arduino Uno) ou `--chip rp2040` (Raspberry Pi Pico) roda o firmware
//!   do AVR (`.hex`/`.bin`) ou do RP2040 (`.uf2`/`.bin`) do mesmo jeito (fase 3).
//!   Com `--chip esp8266 [--placa nodemcu|d1-mini|esp-01]` roda firmware de ESP8266 (imagem do
//!   esptool, imagem inteira do Arduino ou ELF) com boot direto (fase 6).
//! - `emulador-mcu compilar <pasta> [--fqbn ...]` — compila um sketch Arduino com o arduino-cli
//!   baixado sob demanda (fase 2).

mod cmd_compilar;
mod cmd_rodar_esp8266;
mod cmd_rodar_outros;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use servidor::App;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PORTA_PADRAO: u16 = 4810;

#[derive(Parser)]
#[command(
    name = "emulador-mcu",
    version,
    about = "Emulador de microcontroladores: laboratório com protoboard, rede e MCP para agentes de IA"
)]
struct Cli {
    #[command(subcommand)]
    comando: Cmd,
}

// Só vive um instante, no parse da linha de comando: o tamanho da variante não importa.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum Cmd {
    /// Abre o laboratório na interface.
    Abrir {
        /// Arquivo .json do laboratório (criado ao salvar se não existir).
        arquivo: Option<PathBuf>,
        #[arg(long, default_value_t = PORTA_PADRAO)]
        porta: u16,
        /// Não abre o navegador automaticamente.
        #[arg(long)]
        sem_navegador: bool,
    },
    /// Servidor MCP (stdio) para agentes de IA.
    Mcp {
        #[arg(long, default_value_t = PORTA_PADRAO)]
        porta: u16,
        /// Não abre o navegador quando o app ainda não está aberto.
        #[arg(long)]
        sem_navegador: bool,
        /// Laboratório a abrir quando o app ainda não está aberto.
        #[arg(long)]
        arquivo: Option<PathBuf>,
    },
    /// Executa um firmware de ESP32 sem tela e mostra a UART0 no terminal.
    Rodar {
        /// Imagem inteira da flash (esptool merge_bin), app (.bin) ou ELF. Com --bootloader e
        /// --particoes, é o app do build. Pode faltar se --flash apontar para um arquivo que já
        /// tem o firmware.
        #[arg(required_unless_present = "flash")]
        firmware: Option<PathBuf>,
        /// Placa (define o chip e o tamanho da flash e da PSRAM): devkit-v1, esp32-wrover,
        /// s3-devkitc-1 ou s3-devkitc-1-n16r8. Padrão: devkit-v1. Com --chip esp8266: nodemcu
        /// (padrão), d1-mini ou esp-01.
        #[arg(long)]
        placa: Option<String>,
        /// Chip: esp32, esp32s3, esp32c3, esp32c6, esp8266, atmega328p (Arduino Uno) ou rp2040
        /// (Pico).
        /// Sem --placa, escolhe a placa padrão do chip.
        #[arg(long)]
        chip: Option<String>,
        /// Arquivo que guarda a flash entre execuções: o que o firmware grava (NVS, SPIFFS)
        /// volta para ele. Se já tiver conteúdo, vira a flash da placa.
        #[arg(long)]
        flash: Option<PathBuf>,
        /// Mostra as mudanças de nível dos pinos, datadas no relógio emulado. Sem valor, vai
        /// para o stderr; com `--trace-gpio=arquivo.txt`, para esse arquivo.
        #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "-", value_name = "ARQUIVO")]
        trace_gpio: Option<PathBuf>,
        /// Tempo emulado, em segundos.
        #[arg(long, default_value_t = 5.0)]
        segundos: f64,
        /// Bootloader do build (vai para 0x1000 no esp32, 0x0 no esp32s3, esp32c3 e esp32c6).
        #[arg(long, requires = "particoes")]
        bootloader: Option<PathBuf>,
        /// Tabela de partições do build (vai para 0x8000).
        #[arg(long, requires = "bootloader")]
        particoes: Option<PathBuf>,
        /// ROM de máscara (ELF). Sem isto, procura na pasta de dados e baixa se faltar. Com
        /// --chip esp8266: ROM binária (64 KB) do próprio usuário; sem ela, boot direto.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Não baixa a ROM se ela faltar.
        #[arg(long)]
        sem_baixar: bool,
    },
    /// Compila um sketch Arduino (baixa o arduino-cli e o núcleo na primeira vez).
    Compilar(cmd_compilar::Argumentos),
}

fn abrir_navegador(url: &str) {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    // stdio nulo: no modo MCP o stdout é do protocolo.
    if let Err(e) = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        eprintln!("abra {url} no navegador ({e})");
    }
}

/// Abre a interface já com a chave da sessão (EMU-SA-02). No Linux/macOS a linha de comando de
/// um processo é visível para os outros usuários (`ps`), então a chave não vai nela: o navegador
/// abre uma página local só do usuário (0600) que redireciona para a URL com a chave.
fn abrir_interface(porta: u16, chave: &str) {
    let url = servidor::url_com_chave(porta, chave);
    #[cfg(unix)]
    {
        match pagina_de_entrada(porta, &url) {
            Ok(p) => abrir_navegador(&p.to_string_lossy()),
            Err(e) => {
                eprintln!("não consegui abrir o navegador sem expor a chave ({e}); abra {url}")
            }
        }
    }
    #[cfg(not(unix))]
    abrir_navegador(&url);
}

#[cfg(unix)]
fn pagina_de_entrada(porta: u16, url: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let pasta = servidor::sessao::pasta_do_usuario()?;
    servidor::sessao::garantir_pasta_privada(&pasta)?;
    let arq = pasta.join(format!("abrir-{porta}.html"));
    let _ = std::fs::remove_file(&arq);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&arq)
        .map_err(|e| format!("{}: {e}", arq.display()))?;
    write!(
        f,
        "<!DOCTYPE html><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\">\
         <meta http-equiv=\"refresh\" content=\"0;url={url}\"><a href=\"{url}\">Abrir o emulador</a>"
    )
    .map_err(|e| format!("{}: {e}", arq.display()))?;
    Ok(arq)
}

async fn carregar(arquivo: &Option<PathBuf>) -> Result<laboratorio::Laboratorio> {
    match arquivo {
        Some(a) if a.exists() => servidor::ler_arquivo(a).await.map_err(anyhow::Error::msg),
        _ => Ok(laboratorio::Laboratorio::novo("Laboratório")),
    }
}

/// Opções de `emulador-mcu rodar`.
struct OpcoesRodar {
    firmware: Option<PathBuf>,
    placa: Option<String>,
    chip: Option<String>,
    flash: Option<PathBuf>,
    trace_gpio: Option<PathBuf>,
    segundos: f64,
    bootloader: Option<PathBuf>,
    particoes: Option<PathBuf>,
    rom: Option<PathBuf>,
    sem_baixar: bool,
}

fn ler(caminho: &PathBuf) -> Result<Vec<u8>> {
    std::fs::read(caminho).with_context(|| format!("não consegui ler {}", caminho.display()))
}

/// Acha a ROM do chip; se faltar, baixa para a pasta de dados (D10).
fn achar_rom(chip: mcu_esp32::Chip, sem_baixar: bool) -> Result<PathBuf> {
    use mcu_esp32::rom;
    if let Some(p) = rom::localizar(chip) {
        return Ok(p);
    }
    let pasta = rom::pasta_padrao().context("não sei onde fica a pasta de dados do app")?;
    if sem_baixar {
        anyhow::bail!(
            "ROM {} não encontrada; passe --rom ou tire --sem-baixar",
            chip.arquivo_rom()
        );
    }
    eprintln!(
        "[emulador] baixando as ROMs da Espressif (esp-rom-elfs {}, ~5 MB) para {}",
        rom::VERSAO,
        pasta.display()
    );
    rom::baixar(&pasta).map_err(anyhow::Error::msg)?;
    Ok(pasta.join(chip.arquivo_rom()))
}

/// Escolhe a placa pelos pedidos `--placa` e `--chip`.
fn escolher_placa(
    placa: &Option<String>,
    chip: &Option<String>,
) -> Result<&'static mcu_esp32::Placa> {
    use mcu_esp32::{Chip, Placa};
    let chip: Option<Chip> = chip
        .as_deref()
        .map(str::parse)
        .transpose()
        .map_err(anyhow::Error::msg)?;
    let escolhida = match placa {
        Some(id) => Placa::buscar(id)
            .with_context(|| format!("placa desconhecida: {id} (use {})", Placa::ids()))?,
        None => Placa::padrao(chip.unwrap_or(Chip::Esp32)),
    };
    if let Some(c) = chip {
        if c != escolhida.chip {
            anyhow::bail!(
                "a placa {} é {}, mas --chip pediu {c}",
                escolhida.id,
                escolhida.chip
            );
        }
    }
    Ok(escolhida)
}

fn rodar(o: OpcoesRodar) -> Result<()> {
    use mcu_esp32::{Esp32, Estado, FormatoFirmware};
    use nucleo::{Instante, Microcontrolador};
    use std::io::Write;
    use std::time::{Duration, Instant};

    if !(o.segundos.is_finite() && o.segundos > 0.0) {
        anyhow::bail!("--segundos precisa ser um número maior que zero");
    }
    let placa = escolher_placa(&o.placa, &o.chip)?;
    let chip = placa.chip;
    let mut mcu = Esp32::da_placa(placa);
    eprintln!("[emulador] placa: {}", placa.nome);
    if let Some(f) = &o.flash {
        let tinha = mcu.usar_flash_em_arquivo(f).map_err(anyhow::Error::msg)?;
        eprintln!(
            "[emulador] flash em {} ({})",
            f.display(),
            if tinha {
                "conteúdo existente"
            } else {
                "arquivo novo"
            }
        );
    }
    if let Some(caminho) = &o.firmware {
        let firmware = ler(caminho)?;
        match (&o.bootloader, &o.particoes) {
            (Some(b), Some(p)) => mcu
                .carregar_partes(&ler(b)?, &ler(p)?, &firmware)
                .map_err(anyhow::Error::msg)?,
            _ => {
                let formato = mcu
                    .carregar_firmware(&firmware)
                    .map_err(anyhow::Error::msg)?;
                if formato == FormatoFirmware::Elf {
                    eprintln!("[emulador] firmware ELF carregado");
                }
            }
        }
    }
    // Boot direto no app (S3) ou ELF só de RAM usa a ROM se houver: o app chama funções dela.
    let caminho_rom = match o.rom.clone() {
        Some(p) => Some(p),
        None if mcu.precisa_rom() => Some(achar_rom(chip, o.sem_baixar)?),
        None => mcu_esp32::rom::localizar(chip),
    };
    if let Some(p) = &caminho_rom {
        let elf = if o.rom.is_some() {
            ler(p)?
        } else {
            mcu_esp32::rom::ler_verificada(chip, p).map_err(anyhow::Error::msg)?
        };
        mcu.carregar_rom(&elf).map_err(anyhow::Error::msg)?;
        eprintln!("[emulador] ROM: {}", p.display());
    }

    // O trace vai para o stderr (`-`) ou para um arquivo.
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
    let mut ultimo_salvar = Instant::now();
    let mut stdout = std::io::stdout().lock();
    let mut estado = Estado::Rodando;
    while mcu.agora() < alvo {
        estado = mcu.executar_ate((mcu.agora() + fatia).min(alvo));
        stdout.write_all(&mcu.uart_ler(0).map_err(|e| anyhow::anyhow!("{e}"))?)?;
        stdout.flush()?;
        if let Some(t) = trace.as_mut() {
            for e in mcu.eventos_pino() {
                let nivel = if e.nivel == nucleo::Nivel::Alto {
                    "alto"
                } else {
                    "baixo"
                };
                writeln!(t, "[gpio] {} {} {nivel}", e.t, e.pino)?;
            }
        }
        if o.flash.is_some() && ultimo_salvar.elapsed() >= Duration::from_secs(1) {
            mcu.persistir().map_err(|e| anyhow::anyhow!("{e}"))?;
            ultimo_salvar = Instant::now();
        }
        if estado != Estado::Rodando {
            break;
        }
    }
    if let Some(t) = trace.as_mut() {
        t.flush()?;
    }
    mcu.persistir().map_err(|e| anyhow::anyhow!("{e}"))?;
    let real = inicio.elapsed().as_secs_f64();
    let emulado = mcu.agora().segundos();
    eprintln!(
        "\n[emulador] {}: {emulado:.3} s emulados em {real:.2} s reais ({:.2}x), {} instruções, {} reinícios",
        match &estado {
            Estado::Rodando => "fim do tempo".to_string(),
            Estado::Parado(m) => format!("parou ({m})"),
        },
        emulado / real.max(1e-9),
        mcu.instrucoes(),
        mcu.reinicios()
    );
    match estado {
        Estado::Rodando => Ok(()),
        Estado::Parado(m) => Err(anyhow::anyhow!(m)),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.comando {
        Cmd::Rodar {
            firmware,
            placa,
            chip,
            flash,
            trace_gpio,
            segundos,
            bootloader,
            particoes,
            rom,
            sem_baixar,
        } => {
            if cmd_rodar_esp8266::eh_esp8266(chip.as_deref()) {
                let mut so_esp32 = vec![];
                for (nome, usado) in [
                    ("--flash", flash.is_some()),
                    ("--bootloader", bootloader.is_some()),
                    ("--particoes", particoes.is_some()),
                    ("--sem-baixar", sem_baixar),
                ] {
                    if usado {
                        so_esp32.push(nome);
                    }
                }
                let opcoes = cmd_rodar_esp8266::Opcoes {
                    firmware,
                    placa,
                    rom,
                    trace_gpio,
                    segundos,
                    so_esp32,
                };
                tokio::task::spawn_blocking(move || cmd_rodar_esp8266::executar(opcoes)).await??;
                return Ok(());
            }
            if cmd_rodar_outros::eh_outro_chip(chip.as_deref()) {
                let mut so_esp32 = vec![];
                for (nome, usado) in [
                    ("--placa", placa.is_some()),
                    ("--flash", flash.is_some()),
                    ("--bootloader", bootloader.is_some()),
                    ("--particoes", particoes.is_some()),
                    ("--rom", rom.is_some()),
                ] {
                    if usado {
                        so_esp32.push(nome);
                    }
                }
                let opcoes = cmd_rodar_outros::Opcoes {
                    firmware,
                    chip: chip.unwrap_or_default(),
                    trace_gpio,
                    segundos,
                    so_esp32,
                };
                tokio::task::spawn_blocking(move || cmd_rodar_outros::executar(opcoes)).await??;
                return Ok(());
            }
            // Emulação é trabalho de CPU, síncrono: sai da thread do runtime.
            let opcoes = OpcoesRodar {
                firmware,
                placa,
                chip,
                flash,
                trace_gpio,
                segundos,
                bootloader,
                particoes,
                rom,
                sem_baixar,
            };
            tokio::task::spawn_blocking(move || rodar(opcoes)).await??;
        }
        Cmd::Compilar(argumentos) => {
            // Download e compilação são trabalho bloqueante.
            tokio::task::spawn_blocking(move || cmd_compilar::executar(argumentos)).await??;
        }
        Cmd::Abrir {
            arquivo,
            porta,
            sem_navegador,
        } => {
            let url = format!("http://127.0.0.1:{porta}/");
            let listener = match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
                Ok(l) => l,
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    eprintln!("já existe um emulador aberto em {url}");
                    if !sem_navegador {
                        // A chave da sessão aberta está no arquivo só do usuário (EMU-SA-02).
                        // Só abre o navegador com a chave se quem ouve provar ser o app (EMU-SA-12).
                        match servidor::sessao::ler_chave(None, porta) {
                            Ok(chave) => match mcp::conferir_servidor(porta, &chave).await {
                                Ok(()) => abrir_interface(porta, &chave),
                                Err(e) => eprintln!("{e}"),
                            },
                            Err(e) => eprintln!("{e}"),
                        }
                    }
                    return Ok(());
                }
                Err(e) => return Err(e).context("não consegui abrir a porta"),
            };
            let lab = carregar(&arquivo).await?;
            let app = App::novo(lab, arquivo, porta);
            // Como no Jupyter: o endereço com a chave aparece só no terminal de quem abriu.
            eprintln!(
                "emulador-mcu aberto em {} (Ctrl+C para fechar)",
                app.url_com_chave()
            );
            if !sem_navegador {
                abrir_interface(porta, app.chave());
            }
            // Ctrl+C encerra `servir`, que apaga o arquivo da chave ao sair.
            tokio::select! {
                r = servidor::servir(app, listener) => r?,
                _ = tokio::signal::ctrl_c() => {}
            }
        }
        Cmd::Mcp {
            porta,
            sem_navegador,
            arquivo,
        } => {
            let executor = match tokio::net::TcpListener::bind(("127.0.0.1", porta)).await {
                Ok(listener) => {
                    let lab = carregar(&arquivo).await?;
                    let app = App::novo(lab, arquivo, porta);
                    eprintln!(
                        "emulador-mcu: app aberto em {} para acompanhar o agente",
                        app.url_com_chave()
                    );
                    tokio::spawn(servidor::servir(app.clone(), listener));
                    if !sem_navegador {
                        abrir_interface(porta, app.chave());
                    }
                    mcp::Executor::Local(app)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    eprintln!("emulador-mcu: usando o app já aberto em http://127.0.0.1:{porta}/");
                    // A chave é lida a cada chamada; aqui só avisa cedo se faltar.
                    if let Err(e) = servidor::sessao::ler_chave(None, porta) {
                        eprintln!("emulador-mcu: aviso: {e}");
                    }
                    mcp::Executor::Remoto { porta, pasta: None }
                }
                Err(e) => return Err(e).context("não consegui abrir a porta"),
            };
            mcp::rodar(executor).await?;
        }
    }
    Ok(())
}
