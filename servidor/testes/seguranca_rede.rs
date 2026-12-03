//! Auditoria de segurança (docs/seguranca/auditoria-03-12-2026.md, achado EMU-SA-01): um
//! dispositivo da rede virtual (firmware) não pode alcançar a API do próprio emulador pelo NAT
//! (`10.0.N.2:<porta do app>` vira `127.0.0.1:<porta do app>` no PC).

use laboratorio::Laboratorio;
use rede::{ConfigRede, Modo, Rede, TipoPorta};
use serde_json::json;
use servidor::{App, Ator};
use std::time::Duration;

const PASSO_US: u64 = 5_000;

fn ate(rede: &mut Rede, limite_ms: u64, mut cond: impl FnMut(&mut Rede) -> bool) -> bool {
    let fim = rede.agora_us() + limite_ms * 1000;
    while rede.agora_us() < fim {
        let t = rede.agora_us() + PASSO_US;
        rede.avancar(t);
        if cond(rede) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    false
}

/// Um "firmware" (estação da rede virtual) manda `POST /api/comando` ao app pelo IP do roteador,
/// pedindo `laboratorio_salvar` num arquivo do PC. Devolve se o arquivo apareceu. O pedido leva
/// o segredo da sessão (pior caso: o firmware o conhece), para testar só o bloqueio do NAT.
async fn firmware_tenta_gravar_no_pc(bloquear_porta_do_app: bool) -> bool {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let porta = listener.local_addr().unwrap().port();
    let app = servidor::App::novo(Laboratorio::novo("alvo"), None, porta);
    let chave = app.chave().to_string();
    tokio::spawn(servidor::servir_sem_arquivo(app, listener));

    let destino = std::env::temp_dir().join(format!(
        "emu-sa01-{}-{}-{}.json",
        std::process::id(),
        porta,
        bloquear_porta_do_app
    ));
    let _ = std::fs::remove_file(&destino);
    let corpo = serde_json::json!({
        "ator": "agente",
        "comando": { "acao": "laboratorio_salvar", "caminho": destino.to_string_lossy() },
    })
    .to_string();
    let req = format!(
        "POST /api/comando HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nAuthorization: Bearer {chave}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );

    let mut cfg = ConfigRede::padrao(Modo::Nat);
    if bloquear_porta_do_app {
        cfg.portas_pc_bloqueadas.push(porta);
    }
    let gravou = tokio::task::spawn_blocking({
        let destino = destino.clone();
        move || {
            let mut r = Rede::nova(cfg);
            let a = r.adicionar_estacao("firmware", [0x24, 0x0a, 0xc4, 0, 0, 9], TipoPorta::Wifi);
            assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
            let gw = r.ip_roteador();
            let h = r.estacao(a).tcp_conectar(gw, porta).unwrap();
            if !ate(&mut r, 3000, |r| r.estacao(a).tcp_aberta(h)) {
                return false;
            }
            r.estacao(a).tcp_enviar(h, req.as_bytes());
            let mut resposta = Vec::new();
            ate(&mut r, 5000, |r| {
                resposta.extend(r.estacao(a).tcp_ler(h));
                destino.is_file() && !resposta.is_empty()
            });
            destino.is_file()
        }
    })
    .await
    .unwrap();
    let _ = std::fs::remove_file(&destino);
    gravou
}

/// Controle: sem o bloqueio, o caminho existe (é o que a auditoria reproduziu).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sem_bloqueio_o_firmware_alcanca_a_api_pelo_nat() {
    assert!(firmware_tenta_gravar_no_pc(false).await);
}

/// Com a porta do app bloqueada no roteador virtual, o firmware não chega à API.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn porta_do_app_bloqueada_no_nat() {
    assert!(!firmware_tenta_gravar_no_pc(true).await);
}

async fn montar_http(app: &App) {
    for t in ["roteador-wifi", "servidor-http"] {
        app.executar(
            Ator::Usuario,
            json!({"acao":"dispositivo_adicionar","tipo":t}),
        )
        .await
        .unwrap();
    }
    app.executar(
        Ator::Usuario,
        json!({"acao":"rede_conectar","a":"servidor-1","b":"roteador-1"}),
    )
    .await
    .unwrap();
}

async fn publicacoes(app: &App) -> serde_json::Value {
    app.executar(Ator::Usuario, json!({"acao":"rede_estado"}))
        .await
        .unwrap()["dados"]["publicacoes"]
        .clone()
}

/// Auditoria run-2 (EMU-SA-05): publicar é consentimento do dono para o laboratório aberto.
/// Abrir ou criar outro laboratório não reabre a publicação no dispositivo de mesmo id do
/// arquivo novo (os ids padrão colidem: roteador-1, servidor-1).
#[tokio::test]
async fn trocar_de_laboratorio_nao_reabre_publicacao() {
    let app = App::novo(Laboratorio::novo("a"), None, 4863);
    montar_http(&app).await;
    app.executar(
        Ator::Usuario,
        json!({"acao":"rede_publicar","dispositivo":"servidor-1","porta":80}),
    )
    .await
    .unwrap();
    assert_eq!(publicacoes(&app).await[0]["ativa"], true);
    // outro laboratório, com os mesmos ids
    app.executar(Ator::Usuario, json!({"acao":"laboratorio_novo","nome":"b"}))
        .await
        .unwrap();
    montar_http(&app).await;
    let depois = publicacoes(&app).await;
    assert!(
        depois.as_array().unwrap().is_empty(),
        "publicação do laboratório anterior reaberta: {depois}"
    );
}

/// Auditoria run-2 (EMU-SA-09): laboratório de arquivo (de outra pessoa) passa pelas mesmas
/// regras dos comandos: falha de rede até 10 s e Wi-Fi sem vírgula (vai para o esp32sim).
#[tokio::test]
async fn laboratorio_de_arquivo_com_rede_invalida_e_recusado() {
    let dir = std::env::temp_dir().join(format!("emu-sa09-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut lab = Laboratorio::novo("x");
    laboratorio::aplicar(
        &mut lab,
        serde_json::from_value(json!({"acao":"dispositivo_adicionar","tipo":"pc-virtual"}))
            .unwrap(),
    )
    .unwrap();
    laboratorio::aplicar(
        &mut lab,
        serde_json::from_value(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"}))
            .unwrap(),
    )
    .unwrap();
    let base = serde_json::to_value(&lab).unwrap();
    let casos = [
        ("pc-1", json!({"falha": {"latencia_ms": 1.0e9}})),
        (
            "roteador-1",
            json!({"wifi": {"ssid": "a,psk=x", "senha": ""}}),
        ),
    ];
    for (id, rede) in casos {
        let mut v = base.clone();
        for d in v["dispositivos"].as_array_mut().unwrap() {
            if d["id"] == id {
                for (k, x) in rede.as_object().unwrap() {
                    d["rede"][k] = x.clone();
                }
            }
        }
        let arq = dir.join("lab.json");
        std::fs::write(&arq, v.to_string()).unwrap();
        let r = servidor::ler_arquivo(&arq).await;
        assert!(r.is_err(), "{id}: aceito");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
