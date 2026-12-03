//! Testes que baixam e compilam de verdade. Ligados por variável de ambiente, porque baixam
//! dezenas de MB (arduino-cli, núcleo AVR) e demoram:
//!
//! - `EMULADOR_TESTE_COMPILAR=1`: arduino-cli + `arduino:avr` (≈ 80 MB, só na primeira vez);
//!   compila um Blink, um erro e a imagem LittleFS.
//! - `EMULADOR_TESTE_ESP32=1`: núcleo `esp32:esp32` (> 300 MB, **não rodado na fase 2**); compila
//!   um Blink para o ESP32. `EMULADOR_ESP32_NUCLEO_VERSAO` troca a versão (ex.: 2.0.17).
//!
//! A pasta de dados é a de sempre (`EMULADOR_DADOS_DIR` troca), então o que foi baixado é
//! reaproveitado entre as execuções.

use compilar::{compilar, Pedido, TipoArtefato};
use std::path::PathBuf;

fn ligado(var: &str) -> bool {
    let ligado = std::env::var_os(var).is_some_and(|v| v == "1");
    if !ligado {
        eprintln!("pulado: defina {var}=1 para rodar");
    }
    ligado
}

fn sketch(nome: &str, codigo: &str) -> PathBuf {
    let pasta = std::env::temp_dir()
        .join(format!("compilar-real-{}-{nome}", std::process::id()))
        .join(nome);
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join(format!("{nome}.ino")), codigo).unwrap();
    pasta
}

const BLINK: &str = "void setup() { pinMode(LED_BUILTIN, OUTPUT); }\n\
    void loop() { digitalWrite(LED_BUILTIN, HIGH); delay(1000); digitalWrite(LED_BUILTIN, LOW); delay(1000); }\n";

fn avisar(m: &str) {
    eprintln!("[teste] {m}");
}

#[test]
fn blink_avr_gera_hex_de_verdade() {
    if !ligado("EMULADOR_TESTE_COMPILAR") {
        return;
    }
    let pasta = sketch("blink", BLINK);
    let mut p = Pedido::novo(&pasta);
    p.fqbn = Some("arduino:avr:uno".into());
    let r = compilar(&p, &avisar).unwrap();
    assert!(r.sucesso, "{}", r.saida);
    assert_eq!(r.nucleo.to_string(), "arduino:avr@1.8.8");
    let hex = r.primeiro(TipoArtefato::Hex).expect("sem .hex");
    let texto = std::fs::read_to_string(hex).unwrap();
    assert!(texto.starts_with(':'), "não parece Intel HEX");
    assert!(
        texto.trim_end().ends_with(":00000001FF"),
        "falta o registro de fim do HEX"
    );
    assert!(r.primeiro(TipoArtefato::Elf).is_some());
    let uso = r.uso.unwrap();
    assert_eq!(uso.flash_total, 32256);
    assert!(uso.flash_usada > 100 && uso.flash_usada < 2000, "{uso:?}");
    assert!(r.dicas.is_empty(), "{:?}", r.dicas);
    let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
}

#[test]
fn erro_de_compilacao_vira_resultado_com_dica_e_sem_artefato() {
    if !ligado("EMULADOR_TESTE_COMPILAR") {
        return;
    }
    let pasta = sketch(
        "quebrado",
        "#include <ArduinoJson.h>\nvoid setup() { JsonDocument doc; }\nvoid loop() {}\n",
    );
    let mut p = Pedido::novo(&pasta);
    p.fqbn = Some("arduino:avr:uno".into());
    let r = compilar(&p, &avisar).unwrap();
    assert!(!r.sucesso);
    assert!(r.artefatos.is_empty());
    assert!(
        r.dicas.iter().any(|d| d.codigo == "biblioteca-faltando"),
        "{:?}",
        r.dicas
    );
    // Compilar de novo depois de consertar não pode trazer sobra da falha.
    std::fs::write(pasta.join("quebrado.ino"), BLINK).unwrap();
    let r = compilar(&p, &avisar).unwrap();
    assert!(r.sucesso, "{}", r.saida);
    assert!(r.primeiro(TipoArtefato::Hex).is_some());
    let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
}

#[test]
fn sketch_com_nome_de_ino_diferente_da_pasta_compila() {
    if !ligado("EMULADOR_TESTE_COMPILAR") {
        return;
    }
    let pasta = sketch("meu_projeto", BLINK);
    std::fs::rename(pasta.join("meu_projeto.ino"), pasta.join("principal.ino")).unwrap();
    let mut p = Pedido::novo(&pasta);
    p.fqbn = Some("arduino:avr:uno".into());
    let r = compilar(&p, &avisar).unwrap();
    assert!(r.sucesso, "{}", r.saida);
    assert!(r.primeiro(TipoArtefato::Hex).unwrap().starts_with(&pasta));
    let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
}

#[test]
fn imagem_littlefs_de_data_tem_os_arquivos() {
    if !ligado("EMULADOR_TESTE_COMPILAR") {
        return;
    }
    let pasta = sketch("fs", BLINK);
    std::fs::create_dir_all(pasta.join("data")).unwrap();
    std::fs::write(pasta.join("data").join("ola.txt"), "olá, littlefs").unwrap();
    let mut p = Pedido::novo(&pasta);
    p.fqbn = Some("arduino:avr:uno".into());
    p.littlefs = Some(compilar::littlefs::TAMANHO_PADRAO);
    let r = compilar(&p, &avisar).unwrap();
    assert!(r.sucesso, "{}", r.saida);
    let img = r.primeiro(TipoArtefato::LittleFs).expect("sem imagem");
    assert_eq!(
        std::fs::metadata(img).unwrap().len(),
        u64::from(compilar::littlefs::TAMANHO_PADRAO)
    );
    let lista =
        compilar::littlefs::listar(img, compilar::littlefs::TAMANHO_PADRAO, &avisar).unwrap();
    assert!(lista.contains("ola.txt"), "{lista}");
    let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
}

#[test]
fn blink_esp32_gera_bin_e_elf() {
    if !ligado("EMULADOR_TESTE_ESP32") {
        return;
    }
    let pasta = sketch("blink_esp32", BLINK);
    let mut p = Pedido::novo(&pasta);
    p.fqbn = Some("esp32:esp32:esp32".into());
    p.nucleo_versao = std::env::var("EMULADOR_ESP32_NUCLEO_VERSAO").ok();
    let r = compilar(&p, &avisar).unwrap();
    assert!(r.sucesso, "{}", r.saida);
    assert!(r.primeiro(TipoArtefato::Bin).is_some());
    assert!(r.primeiro(TipoArtefato::Elf).is_some());
    let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
}
