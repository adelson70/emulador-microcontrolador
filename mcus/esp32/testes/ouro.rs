//! Testes de ouro do ESP32: firmware real, saída serial comparada byte a byte.
//!
//! Precisam da ROM de máscara (D10), que não fica no repositório. Sem ela, o teste avisa no
//! stderr e passa; com `EMULADOR_EXIGIR_ROM=1` (no CI, depois de baixar as ROMs) ele falha.
//! Para rodar de verdade: `emulador-mcu rodar ...` uma vez (baixa a ROM) ou aponte
//! `EMULADOR_ROM_DIR` para a pasta com `esp32_rev300_rom.elf`.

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

/// hello_world do ESP-IDF 5.5.4 no ESP32 clássico (firmware e saída esperada vêm do esp32sim:
/// `web/wasm/fw/public/classic-hello-*` e `tests/golden/hello-classic.console.txt`).
/// ROM → bootloader → app, 3 s emulados.
#[test]
fn hello_world_classico() {
    let Some(caminho_rom) = rom_ou_pula(Chip::Esp32) else {
        return;
    };
    let dir = pasta("hello-classico");
    let ler = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let mut mcu = Esp32::da_placa(Placa::buscar("devkit-v1").unwrap());
    mcu.carregar_rom(&rom::ler_verificada(Chip::Esp32, &caminho_rom).unwrap())
        .unwrap();
    mcu.carregar_partes(
        &ler("bootloader.bin"),
        &ler("particoes.bin"),
        &ler("app.bin"),
    )
    .unwrap();
    assert_eq!(mcu.rodar_por(Duration::from_secs(3)), Estado::Rodando);
    let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    // Bytes exatos: o firmware manda "\r\n" (ver testes/.gitattributes).
    let esperado = std::fs::read_to_string(dir.join("esperado-uart0.txt")).unwrap();
    if saida != esperado {
        let atual = std::env::temp_dir().join("hello-classico.uart0.atual.txt");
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
    // O app segue vivo: a contagem regressiva continua.
    assert_eq!(mcu.rodar_por(Duration::from_secs(1)), Estado::Rodando);
    let mais = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
    assert!(mais.contains("Restarting in 7 seconds..."), "{mais}");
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
