//! Modo aula e gravação de sessão pelo servidor (o mesmo caminho da interface e do MCP).

use serde_json::{json, Value};
use servidor::{ler_arquivo, App, Ator};
use std::path::Path;

async fn rodar(app: &App, v: Value) -> Value {
    app.executar(Ator::Usuario, v.clone())
        .await
        .unwrap_or_else(|e| panic!("{v}: {e}"))
}

#[tokio::test]
async fn aula_corrige_a_montagem_e_diz_o_que_falta() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../exemplos/aulas/pisca-led-gpio2");
    let lab = ler_arquivo(&dir.join("montagem-certa.json")).await.unwrap();
    let app = App::novo(lab, None, 4831);
    let r = rodar(
        &app,
        json!({"acao":"aula_abrir","caminho": dir.join("roteiro.json")}),
    )
    .await;
    assert_eq!(r["dados"]["titulo"], "Pisca LED no GPIO2");
    assert!(r["dados"]["checagens"].as_array().unwrap().len() >= 4);
    let r = rodar(&app, json!({"acao":"aula_corrigir"})).await;
    let itens = r["dados"]["itens"].as_array().unwrap().clone();
    let ok = |id: &str| {
        itens
            .iter()
            .find(|i| i["id"] == id)
            .unwrap_or_else(|| panic!("item {id}"))["ok"]
            .as_bool()
            .unwrap()
    };
    assert!(ok("placa") && ok("led-resistor"), "{r}");
    // sem firmware, o que depende de execução não passa e o relatório avisa
    assert!(!ok("serial"));
    assert_eq!(r["dados"]["aprovado"], false);
    assert!(r["dados"]["texto"]
        .as_str()
        .unwrap()
        .contains("só a montagem"));
    // aula fechada: corrigir pede para abrir
    rodar(&app, json!({"acao":"aula_fechar"})).await;
    let e = app
        .executar(Ator::Usuario, json!({"acao":"aula_corrigir"}))
        .await
        .unwrap_err();
    assert!(e.contains("aula_abrir"), "{e}");
}

#[tokio::test]
async fn sessao_grava_salva_e_reproduz_igual() {
    let app = App::novo(laboratorio::Laboratorio::novo("gravar"), None, 4832);
    rodar(&app, json!({"acao":"sessao_gravar"})).await;
    rodar(
        &app,
        json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
    )
    .await;
    rodar(
        &app,
        json!({"acao":"peca_adicionar","dispositivo":"arduino-1","tipo":"led"}),
    )
    .await;
    let nome = format!("teste-servidor-{}", std::process::id());
    let r = rodar(&app, json!({"acao":"sessao_parar","nome":nome})).await;
    let caminho = r["dados"]["caminho"].as_str().unwrap().to_string();
    assert_eq!(r["dados"]["comandos"], 2, "{r}");
    assert!(Path::new(&caminho).is_file());
    let r = rodar(&app, json!({"acao":"sessao_reproduzir","caminho":nome})).await;
    assert_eq!(r["dados"]["igual"], true, "{r}");
    let _ = std::fs::remove_file(&caminho);
    let e = app
        .executar(Ator::Usuario, json!({"acao":"sessao_parar"}))
        .await
        .unwrap_err();
    assert!(e.contains("não há gravação"), "{e}");
}

/// Projeto `.zip`: salvar empacota o laboratório e o código do editor; abrir de volta dá o mesmo
/// laboratório, e o salvamento automático continua no `.zip`.
#[tokio::test]
async fn projeto_zip_salva_e_abre() {
    let dir = std::env::temp_dir().join(format!("emu-projeto-zip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arquivo = dir.join("aula.zip");
    let app = App::novo(laboratorio::Laboratorio::novo("Aula"), None, 4832);
    let id = rodar(
        &app,
        json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
    )
    .await["dados"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    rodar(
        &app,
        json!({"acao":"codigo_definir","dispositivo":id,"codigo":"void setup(){}\nvoid loop(){}\n"}),
    )
    .await;
    rodar(&app, json!({"acao":"laboratorio_salvar","caminho":arquivo})).await;
    let bytes = std::fs::read(&arquivo).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let lido = ler_arquivo(&arquivo).await.unwrap();
    assert_eq!(lido.dispositivos.len(), 1);
    assert_eq!(
        lido.dispositivos[0].codigo.as_deref(),
        Some("void setup(){}\nvoid loop(){}\n")
    );
    // abrir pelo comando e mudar algo: o salvamento automático regrava o .zip
    rodar(&app, json!({"acao":"laboratorio_abrir","caminho":arquivo})).await;
    rodar(
        &app,
        json!({"acao":"dispositivo_adicionar","tipo":"arduino-mega"}),
    )
    .await;
    let depois = ler_arquivo(&arquivo).await.unwrap();
    assert_eq!(
        depois.dispositivos.len(),
        2,
        "salvamento automático no .zip"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
