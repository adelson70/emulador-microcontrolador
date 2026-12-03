//! Testes de ouro do ESP32: firmware real, saída serial comparada byte a byte.
//!
//! Precisam da ROM de máscara (D10), que não fica no repositório. Sem ela, o teste avisa no
//! stderr e passa; com `EMULADOR_EXIGIR_ROM=1` (no CI, depois de baixar as ROMs) ele falha.
//! Para rodar de verdade: `emulador-mcu rodar ...` uma vez (baixa as ROMs) ou aponte
//! `EMULADOR_ROM_DIR` para a pasta com `esp32_rev300_rom.elf`, `esp32s3_rev0_rom.elf`,
//! `esp32c3_rev3_rom.elf` e `esp32c6_rev0_rom.elf`.

use mcu_esp32::{amostras, rom, Chip, Esp32, Estado, Placa};
use nucleo::{Instante, Microcontrolador, Nivel};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn rom_ou_pula(chip: Chip) -> Option<PathBuf> {
    let achada = rom::localizar(chip);
    if achada.is_none() {
        assert!(
            std::env::var_os("EMULADOR_EXIGIR_ROM").is_none(),
            "EMULADOR_EXIGIR_ROM está ligado e a ROM {} não foi achada",
            chip.arquivo_rom()
        );
        eprintln!(
            "PULADO: ROM {} não encontrada (defina EMULADOR_ROM_DIR)",
            chip.arquivo_rom()
        );
    }
    achada
}

fn pasta(nome: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testes")
        .join(nome)
}

/// Roda o hello_world de `pasta` (bootloader, partições e app) na placa, pela ROM, por 3 s
/// emulados, e compara a UART0 byte a byte com `esperado-uart0.txt`. Devolve o chip para o
/// teste seguir. `EMULADOR_REGERAR_OURO=1` reescreve o arquivo esperado.
fn conferir_hello(chip: Chip, placa: &str, nome: &str) -> Option<Esp32> {
    let caminho_rom = rom_ou_pula(chip)?;
    let dir = pasta(nome);
    let ler = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let mut mcu = Esp32::da_placa(Placa::buscar(placa).unwrap());
    assert_eq!(mcu.chip(), chip);
    mcu.carregar_rom(&rom::ler_verificada(chip, &caminho_rom).unwrap())
        .unwrap();
    mcu.carregar_partes(
        &ler("bootloader.bin"),
        &ler("particoes.bin"),
        &ler("app.bin"),
    )
    .unwrap();
    assert_eq!(mcu.rodar_por(Duration::from_secs(3)), Estado::Rodando);
    let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(saida.contains("Hello world!"), "{saida}");
    let arquivo = dir.join("esperado-uart0.txt");
    if std::env::var_os("EMULADOR_REGERAR_OURO").is_some() {
        std::fs::write(&arquivo, &saida).unwrap();
    }
    // Bytes exatos: o firmware manda "\r\n" (ver testes/.gitattributes).
    let esperado = std::fs::read_to_string(&arquivo).unwrap();
    if saida != esperado {
        let atual = std::env::temp_dir().join(format!("{nome}.uart0.atual.txt"));
        std::fs::write(&atual, &saida).unwrap();
        for (n, (e, a)) in esperado.lines().zip(saida.lines()).enumerate() {
            assert_eq!(
                a,
                e,
                "linha {} difere (saída completa em {})",
                n + 1,
                atual.display()
            );
        }
        panic!(
            "tamanhos diferentes: esperado {} linhas, veio {} (saída em {})",
            esperado.lines().count(),
            saida.lines().count(),
            atual.display()
        );
    }
    Some(mcu)
}

/// hello_world do ESP-IDF 5.5.4 no ESP32 clássico (firmware e saída esperada vêm do esp32sim:
/// `web/wasm/fw/public/classic-hello-*` e `tests/golden/hello-classic.console.txt`).
/// ROM → bootloader → app, 3 s emulados.
#[test]
fn hello_world_classico() {
    let Some(mut mcu) = conferir_hello(Chip::Esp32, "devkit-v1", "hello-classico") else {
        return;
    };
    // O app segue vivo: a contagem regressiva continua.
    assert_eq!(mcu.rodar_por(Duration::from_secs(1)), Estado::Rodando);
    let mais = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(mais.contains("Restarting in 7 seconds..."), "{mais}");
}

/// O salto longo do tempo ocioso (docs/13, seção 6, item 1) não muda nada que se veja. Com e sem
/// ele, 12,7 s emulados do hello (boot, contagem, reinício) em fatias de 10 ms dão a mesma UART0
/// byte a byte, o mesmo número de instruções, o mesmo relógio e os mesmos reinícios. Com fatias
/// de tamanhos variados (o salto para e retoma em qualquer fronteira) a UART0 é a mesma.
///
/// O número de instruções depende de como o tempo é fatiado mesmo sem o salto: a fronteira de
/// uma fatia corta a rodada dos dois núcleos e muda quantas voltas um laço de espera dá (12 em
/// 12 milhões, medido em 03/12/2026). Por isso a comparação exata é com o mesmo fatiamento.
#[test]
fn salto_ocioso_nao_muda_a_execucao() {
    let Some(caminho_rom) = rom_ou_pula(Chip::Esp32) else {
        return;
    };
    let rom_elf = rom::ler_verificada(Chip::Esp32, &caminho_rom).unwrap();
    let dir = pasta("hello-classico");
    let ler = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let rodar = |salto: bool, fatias_ms: &[u64]| {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.usar_salto_ocioso(salto);
        mcu.carregar_rom(&rom_elf).unwrap();
        mcu.carregar_partes(
            &ler("bootloader.bin"),
            &ler("particoes.bin"),
            &ler("app.bin"),
        )
        .unwrap();
        let (mut saida, mut total) = (Vec::new(), 0);
        for ms in fatias_ms.iter().cycle() {
            if total >= 12_740 {
                break;
            }
            total += ms;
            assert_eq!(mcu.rodar_por(Duration::from_millis(*ms)), Estado::Rodando);
            saida.extend(mcu.uart_saida());
        }
        let tempo = mcu.tempo_emulado();
        let saida = String::from_utf8_lossy(&saida).into_owned();
        (
            saida,
            mcu.instrucoes(),
            tempo,
            mcu.reinicios(),
            mcu.saltos_ociosos(),
        )
    };
    let com = rodar(true, &[10]);
    let sem = rodar(false, &[10]);
    assert_eq!(sem.4, 0);
    assert!(
        com.4 > 100,
        "o salto ocioso não aconteceu ({} saltos)",
        com.4
    );
    assert!(com.3 >= 1, "esperava um reinício em 12,7 s");
    assert_eq!(com.0, sem.0);
    assert_eq!((com.1, com.2, com.3), (sem.1, sem.2, sem.3));
    let variado = rodar(true, &[1, 7, 250, 3, 1000, 13]);
    assert_eq!(variado.0, sem.0);
    assert_eq!((variado.2, variado.3), (sem.2, sem.3));
}

/// hello_world do ESP-IDF 5.5.4 no ESP32-S3 DevKitC-1 (firmware do esp32sim:
/// `web/wasm/fw/public/hello-*`; a saída esperada é igual a `tests/golden/hello-s3.console.txt`
/// do esp32sim, que roda o mesmo firmware com `--board none`).
#[test]
fn hello_world_s3() {
    let Some(mut mcu) = conferir_hello(Chip::Esp32S3, "s3-devkitc-1", "hello-s3") else {
        return;
    };
    assert_eq!(mcu.rodar_por(Duration::from_secs(1)), Estado::Rodando);
    let mais = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(mais.contains("Restarting in 7 seconds..."), "{mais}");
}

/// O mesmo app do S3 sem bootloader (boot direto no app em 0x10000). Antes da correção em
/// `Esp32::boot_direto`, o IDF parava em "Unhandled debug exception" (exceção dupla no
/// `WindowOverflow8`).
#[test]
fn hello_world_s3_boot_direto() {
    let Some(caminho_rom) = rom_ou_pula(Chip::Esp32S3) else {
        return;
    };
    let app = std::fs::read(pasta("hello-s3").join("app.bin")).unwrap();
    let mut mcu = Esp32::da_placa(Placa::buscar("s3-devkitc-1").unwrap());
    mcu.carregar_rom(&rom::ler_verificada(Chip::Esp32S3, &caminho_rom).unwrap())
        .unwrap();
    assert_eq!(
        mcu.carregar_firmware(&app).unwrap(),
        mcu_esp32::FormatoFirmware::App
    );
    assert_eq!(mcu.rodar_por(Duration::from_secs(2)), Estado::Rodando);
    let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(!saida.contains("Guru Meditation"), "{saida}");
    assert!(!saida.contains("RTC_XTAL_FREQ_REG"), "{saida}");
    assert!(saida.contains("Hello world!"), "{saida}");
    assert!(saida.contains("Restarting in 9 seconds..."), "{saida}");
    // O reset da placa volta ao app pelo mesmo caminho.
    mcu.reset();
    assert_eq!(mcu.rodar_por(Duration::from_secs(2)), Estado::Rodando);
    let depois = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(depois.contains("Hello world!"), "{depois}");
}

/// hello_world do ESP-IDF no ESP32-C3 DevKitM-1 (RISC-V; firmware do esp32sim,
/// `web/wasm/fw/public/c3-hello-*`). A saída difere da de ouro do esp32sim só na linha `rst:` e
/// em 1 ms de um carimbo: lá o teste imita um módulo real (`--reset-cause 0x15 --strap 0xd
/// --mac ...`). Ver docs/07.
#[test]
fn hello_world_c3() {
    let Some(mcu) = conferir_hello(Chip::Esp32C3, "c3-devkitm-1", "hello-c3") else {
        return;
    };
    assert_eq!(mcu.info().nucleos, 1);
    assert_eq!(mcu.info().frequencia_hz, 160_000_000);
}

/// hello_world do ESP-IDF no ESP32-C6 DevKitC-1 (RISC-V; firmware do esp32sim,
/// `web/wasm/fw/public/c6-hello-*`). Difere do ouro do esp32sim na linha `rst:`, em carimbos de
/// 1 ms e no tamanho da flash (a DevKitC-1 tem 8 MB; o teste deles usa 4 MB).
#[test]
fn hello_world_c6() {
    let Some(mcu) = conferir_hello(Chip::Esp32C6, "c6-devkitc-1", "hello-c6") else {
        return;
    };
    assert_eq!(mcu.info().nucleos, 1);
}

/// A mesma coisa vinda de uma imagem inteira da flash (como o `esptool merge_bin` gera).
#[test]
fn hello_world_classico_imagem_flash() {
    let Some(caminho_rom) = rom_ou_pula(Chip::Esp32) else {
        return;
    };
    let dir = pasta("hello-classico");
    let ler = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let mut flash = vec![0xFF; 0x10000];
    let boot = ler("bootloader.bin");
    let part = ler("particoes.bin");
    flash[0x1000..0x1000 + boot.len()].copy_from_slice(&boot);
    flash[0x8000..0x8000 + part.len()].copy_from_slice(&part);
    flash.extend_from_slice(&ler("app.bin"));
    let mut mcu = Esp32::novo(Chip::Esp32);
    mcu.carregar_rom(&rom::ler_verificada(Chip::Esp32, &caminho_rom).unwrap())
        .unwrap();
    assert_eq!(
        mcu.carregar_firmware(&flash).unwrap(),
        mcu_esp32::FormatoFirmware::ImagemFlash
    );
    assert_eq!(mcu.rodar_por(Duration::from_secs(3)), Estado::Rodando);
    let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(saida.contains("Hello world!"), "{saida}");
}

/// Flash persistente com firmware real: a primeira execução grava o arquivo; a segunda dá boot
/// só pelo arquivo, sem receber firmware nenhum.
#[test]
fn hello_world_classico_flash_persistente() {
    let Some(caminho_rom) = rom_ou_pula(Chip::Esp32) else {
        return;
    };
    let rom_elf = rom::ler_verificada(Chip::Esp32, &caminho_rom).unwrap();
    let dir = pasta("hello-classico");
    let ler = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let arquivo = std::env::temp_dir().join(format!("emu-ouro-flash-{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&arquivo);
    let placa = Placa::buscar("devkit-v1").unwrap();
    {
        let mut mcu = Esp32::da_placa(placa);
        assert!(!mcu.usar_flash_em_arquivo(&arquivo).unwrap());
        mcu.carregar_rom(&rom_elf).unwrap();
        mcu.carregar_partes(
            &ler("bootloader.bin"),
            &ler("particoes.bin"),
            &ler("app.bin"),
        )
        .unwrap();
        assert_eq!(mcu.rodar_por(Duration::from_secs(1)), Estado::Rodando);
        mcu.persistir().unwrap();
    }
    assert_eq!(
        std::fs::metadata(&arquivo).unwrap().len() as usize,
        placa.flash_bytes
    );
    // Só o arquivo: nem bootloader nem app passados de novo.
    let mut mcu = Esp32::da_placa(placa);
    assert!(mcu.usar_flash_em_arquivo(&arquivo).unwrap());
    mcu.carregar_rom(&rom_elf).unwrap();
    assert_eq!(mcu.rodar_por(Duration::from_secs(3)), Estado::Rodando);
    let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(saida.contains("Hello world!"), "{saida}");
    std::fs::remove_file(&arquivo).unwrap();
}

/// Ouro de GPIO: o firmware de amostra (montado à mão em `amostras`, sem ROM) pisca o GPIO2 e
/// os eventos datados saem idênticos à lista guardada em `testes/blink-gpio/esperado-eventos.txt`
/// (40 primeiros eventos, uma linha por evento: `<ns> GPIO<n> <alto|baixo>`). `EMULADOR_REGERAR_OURO=1` reescreve o
/// arquivo (só depois de entender por que o modelo de tempo do chip mudou).
#[test]
fn blink_gpio_eventos_datados() {
    let mut mcu = Esp32::da_placa(Placa::buscar("devkit-v1").unwrap());
    mcu.carregar(nucleo::Firmware::Arquivo(&amostras::elf_blink(2, 100)))
        .unwrap();
    mcu.observar_pinos(true);
    mcu.executar_ate(Instante::de_ms(1));
    let atual: String = mcu
        .eventos_pino()
        .iter()
        .take(40)
        .map(|e| {
            let nivel = if e.nivel == Nivel::Alto {
                "alto"
            } else {
                "baixo"
            };
            format!("{} {} {nivel}\n", e.t.ns(), e.pino)
        })
        .collect();
    let arquivo = pasta("blink-gpio").join("esperado-eventos.txt");
    if std::env::var_os("EMULADOR_REGERAR_OURO").is_some() {
        std::fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        std::fs::write(&arquivo, &atual).unwrap();
    }
    let esperado = std::fs::read_to_string(&arquivo).unwrap();
    assert_eq!(atual, esperado, "eventos de GPIO mudaram");
}

/// O `blink.elf` guardado (para rodar na linha de comando) é exatamente o que `amostras` gera.
#[test]
fn blink_elf_guardado_confere() {
    let guardado = std::fs::read(pasta("blink-gpio").join("blink.elf")).unwrap();
    if std::env::var_os("EMULADOR_REGERAR_OURO").is_some() {
        std::fs::write(
            pasta("blink-gpio").join("blink.elf"),
            amostras::elf_blink(2, 100),
        )
        .unwrap();
        return;
    }
    assert_eq!(guardado, amostras::elf_blink(2, 100));
}
