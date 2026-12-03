//! Dicas de erro testadas com saídas **gravadas** do compilador (`testes/saidas/`).
//! Os arquivos `avr-*` e `linux-*` vêm de builds reais com o arduino-cli 1.6.0 (usuário e pastas
//! trocados por «fulano»). Os `esp32-3x-*` foram escritos à mão (o núcleo esp32 não foi baixado).

use compilar::compilacao::extrair_uso;
use compilar::dicas::{dicas, extrair_mensagens, verificar_includes, Contexto};
use compilar::{Dica, Gravidade, Nucleo};
use std::path::PathBuf;

fn saida(nome: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testes")
        .join("saidas")
        .join(nome);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("compilar-teste-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn codigos(d: &[Dica]) -> Vec<&'static str> {
    d.iter().map(|d| d.codigo).collect()
}

#[test]
fn mensagem_do_windows_com_unidade_e_coluna() {
    let m = extrair_mensagens(&saida("avr-sem-biblioteca.txt"));
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].gravidade, Gravidade::Erro);
    assert!(m[0].arquivo.starts_with("C:\\"), "{}", m[0].arquivo);
    assert!(m[0].arquivo.ends_with("semlib.ino"));
    assert_eq!((m[0].linha, m[0].coluna), (1, Some(10)));
    assert_eq!(m[0].texto, "DHT.h: No such file or directory");
}

#[test]
fn mensagem_do_linux() {
    let m = extrair_mensagens(&saida("linux-include-caixa-sistema.txt"));
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].arquivo, "/home/fulano/sketch/caixa/caixa.ino");
    assert_eq!((m[0].linha, m[0].coluna), (1, Some(10)));
}

#[test]
fn notas_e_avisos_tem_gravidade_propria() {
    let m = extrair_mensagens(&saida("avr-ledc-api-esp32.txt"));
    assert!(m.iter().any(|m| m.gravidade == Gravidade::Nota));
    assert_eq!(
        m.iter().filter(|m| m.gravidade == Gravidade::Erro).count(),
        3
    );
}

#[test]
fn biblioteca_faltando_diz_o_comando_para_instalar() {
    let d = dicas(&saida("avr-sem-biblioteca.txt"), &Contexto::default());
    assert_eq!(codigos(&d), ["biblioteca-faltando"], "{d:#?}");
    assert!(d[0].titulo.contains("DHT sensor library"));
    assert!(d[0]
        .correcao
        .as_deref()
        .unwrap()
        .contains("--biblioteca \"DHT sensor library\""));
    assert_eq!(d[0].linha, Some(1));
    assert!(d[0].arquivo.as_deref().unwrap().ends_with("semlib.ino"));
}

#[test]
fn caixa_errada_em_biblioteca_do_nucleo_no_windows() {
    // No Windows o erro também aparece para bibliotecas (o arduino-cli compara a caixa).
    let d = dicas(&saida("avr-caixa-wire.txt"), &Contexto::default());
    assert_eq!(codigos(&d), ["include-caixa-errada"], "{d:#?}");
    assert!(d[0].titulo.contains("«Wire.h»"), "{}", d[0].titulo);
    assert_eq!(d[0].correcao.as_deref(), Some("#include <Wire.h>"));
}

#[test]
fn caixa_errada_em_cabecalho_do_sistema_no_linux() {
    let d = dicas(
        &saida("linux-include-caixa-sistema.txt"),
        &Contexto::default(),
    );
    assert_eq!(codigos(&d), ["include-caixa-errada"]);
    assert_eq!(d[0].correcao.as_deref(), Some("#include <Arduino.h>"));
}

#[test]
fn caixa_errada_em_arquivo_local_precisa_da_pasta_do_sketch() {
    let texto = saida("linux-include-caixa-local.txt");
    // Sem a pasta não dá para saber se o arquivo existe com outra caixa.
    let sem = dicas(&texto, &Contexto::default());
    assert_eq!(codigos(&sem), ["include-nao-encontrado"]);
    let pasta = pasta_temporaria("local");
    std::fs::write(pasta.join("meu.h"), "void piscar();").unwrap();
    let com = dicas(
        &texto,
        &Contexto {
            nucleo: None,
            pasta_sketch: Some(&pasta),
        },
    );
    assert_eq!(codigos(&com), ["include-caixa-errada"], "{com:#?}");
    assert!(com[0].titulo.contains("«meu.h»"), "{}", com[0].titulo);
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn migracao_ledc_do_esp32_2x_para_3x() {
    let n = Nucleo::do_fqbn("esp32:esp32:esp32", None).unwrap();
    let ctx = Contexto {
        nucleo: Some(&n),
        pasta_sketch: None,
    };
    // Saída real do g++ para estes identificadores (gravada com o núcleo AVR, mesma mensagem).
    let d = dicas(&saida("avr-ledc-api-esp32.txt"), &ctx);
    let ledc: Vec<_> = d.iter().filter(|d| d.codigo == "esp32-3x-ledc").collect();
    assert_eq!(
        ledc.len(),
        1,
        "ledcSetup e ledcAttachPin viram uma dica só: {d:#?}"
    );
    assert!(
        ledc[0].titulo.contains("esp32:esp32@3.3.13"),
        "{}",
        ledc[0].titulo
    );
    let c = ledc[0].correcao.as_deref().unwrap();
    assert!(c.contains("ledcAttach(pino, freq, bits)"), "{c}");
    assert!(c.contains("--nucleo-versao 2.0.17"), "{c}");
    assert_eq!(ledc[0].linha, Some(3));
    // ledcWrite sozinho cai na dica geral.
    assert!(d.iter().any(|d| d.codigo == "nao-declarado"));
}

#[test]
fn migracao_nao_vale_para_outra_arquitetura() {
    let n = Nucleo::do_fqbn("arduino:avr:uno", None).unwrap();
    let d = dicas(
        &saida("avr-ledc-api-esp32.txt"),
        &Contexto {
            nucleo: Some(&n),
            pasta_sketch: None,
        },
    );
    assert!(
        d.iter().all(|d| !d.codigo.starts_with("esp32-3x")),
        "{d:#?}"
    );
}

#[test]
fn migracao_do_timer_do_esp32() {
    let d = dicas(
        &saida("esp32-3x-timer-escrito-a-mao.txt"),
        &Contexto::default(),
    );
    let titulos: Vec<&str> = d.iter().map(|d| d.titulo.as_str()).collect();
    assert!(
        titulos.iter().any(|t| t.contains("timerBegin")),
        "{titulos:?}"
    );
    assert!(titulos.iter().any(|t| t.contains("timerAttachInterrupt")));
    assert!(titulos.iter().any(|t| t.contains("timerAlarmWrite")));
    assert!(d.iter().all(|d| d.codigo == "esp32-3x-timer"));
    let begin = d.iter().find(|d| d.titulo.contains("timerBegin")).unwrap();
    assert!(begin
        .correcao
        .as_deref()
        .unwrap()
        .contains("timerBegin(1000000)"));
}

#[test]
fn migracao_do_watchdog_do_esp32() {
    let d = dicas(
        &saida("esp32-3x-watchdog-escrito-a-mao.txt"),
        &Contexto::default(),
    );
    assert_eq!(codigos(&d), ["esp32-3x-watchdog"], "{d:#?}");
    assert_eq!(d[0].linha, Some(7));
}

#[test]
fn ponto_e_virgula_aparece_uma_vez() {
    let d = dicas(&saida("avr-sintaxe.txt"), &Contexto::default());
    assert_eq!(codigos(&d), ["falta-ponto-e-virgula"], "{d:#?}");
}

#[test]
fn estouro_de_flash_e_o_uso_mesmo_com_falha() {
    let texto = saida("avr-estouro-flash.txt");
    let d = dicas(&texto, &Contexto::default());
    assert_eq!(codigos(&d), ["memoria-estourou"]);
    let u = extrair_uso(&texto).unwrap();
    assert_eq!((u.flash_usada, u.flash_total), (41610, 32256));
    assert_eq!((u.ram_usada, u.ram_total), (Some(184), Some(2048)));
}

#[test]
fn fqbn_invalido() {
    let d = dicas(&saida("avr-fqbn-invalido.txt"), &Contexto::default());
    assert_eq!(codigos(&d), ["fqbn-invalido"]);
}

#[test]
fn build_que_passou_nao_gera_dica() {
    let texto = saida("avr-blink-ok.txt");
    assert!(dicas(&texto, &Contexto::default()).is_empty());
    assert_eq!(extrair_uso(&texto).unwrap().flash_usada, 924);
}

#[test]
fn verificacao_previa_avisa_caixa_errada_mesmo_onde_o_windows_aceita() {
    let pasta = pasta_temporaria("previa");
    std::fs::write(pasta.join("meu.h"), "void piscar();").unwrap();
    std::fs::write(
        pasta.join("previa.ino"),
        "#include <arduino.h>\n#include \"Meu.h\"\n#include \"meu.h\"\n#include <Arduino.h>\n#  include <wire.h>\nvoid setup(){}\nvoid loop(){}\n",
    )
    .unwrap();
    let a = verificar_includes(&pasta);
    let corrigir: Vec<_> = a.iter().filter_map(|d| d.correcao.as_deref()).collect();
    assert_eq!(
        corrigir,
        [
            "#include <Arduino.h>",
            "#include \"meu.h\"",
            "#include <Wire.h>"
        ],
        "{a:#?}"
    );
    assert_eq!(a[0].linha, Some(1));
    assert_eq!(a[0].arquivo.as_deref(), Some("previa.ino"));
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn verificacao_previa_nao_reclama_de_sketch_correto() {
    let pasta = pasta_temporaria("certo");
    std::fs::write(pasta.join("a.h"), "").unwrap();
    std::fs::write(
        pasta.join("certo.ino"),
        "#include <Arduino.h>\n#include \"a.h\"\n#include <DHT.h>\n",
    )
    .unwrap();
    assert!(verificar_includes(&pasta).is_empty());
    let _ = std::fs::remove_dir_all(&pasta);
}
