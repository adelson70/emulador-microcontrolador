//! Auditoria de segurança (docs/seguranca/auditoria-03-12-2026.md, achado EMU-SA-01): um
//! dispositivo da rede virtual (firmware) não pode alcançar a API do próprio emulador pelo NAT
//! (`10.0.N.2:<porta do app>` vira `127.0.0.1:<porta do app>` no PC).

use laboratorio::Laboratorio;
use rede::{ConfigRede, Modo, Rede, TipoPorta};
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
