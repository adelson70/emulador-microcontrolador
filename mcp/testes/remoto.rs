//! MCP Remoto (EMU-SA-12): a chave da sessão só sai para quem prova conhecê-la.

use mcp::Executor;
use serde_json::json;
use servidor::App;
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Pasta privada de teste (a chave fica num arquivo só do usuário, como no app).
fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("emu-mcp-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    servidor::sessao::garantir_pasta_privada(&p).expect("pasta privada");
    p
}

#[tokio::test]
async fn remoto_fala_com_o_app_que_prova_a_chave() {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = l.local_addr().unwrap().port();
    let app = App::novo(laboratorio::Laboratorio::novo("teste"), None, porta);
    let dir = pasta("ok");
    servidor::sessao::gravar_chave(&dir, porta, app.chave()).unwrap();
    tokio::spawn(servidor::servir_sem_arquivo(app.clone(), l));
    let ex = Executor::Remoto {
        porta,
        pasta: Some(dir.clone()),
    };
    let r = ex.executar(json!({"acao": "laboratorio_estado"})).await;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(r.is_ok(), "app verdadeiro recusado: {r:?}");
}

#[tokio::test]
async fn remoto_nao_manda_a_chave_a_quem_ocupou_a_porta() {
    // Simula outro usuário que ocupou a porta depois de o app morrer, com o arquivo da chave
    // ainda no disco: ele não conhece a chave e responde uma prova qualquer.
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = l.local_addr().unwrap().port();
    let chave = servidor::sessao::gerar().unwrap();
    let dir = pasta("falso");
    servidor::sessao::gravar_chave(&dir, porta, &chave).unwrap();
    let recebido = tokio::spawn(async move {
        let mut tudo = Vec::new();
        // Atende até 2 conexões (prova e, se o MCP insistisse, o comando).
        for _ in 0..2 {
            let Ok(Ok((mut s, _))) =
                tokio::time::timeout(std::time::Duration::from_secs(2), l.accept()).await
            else {
                break;
            };
            let mut b = vec![0u8; 8192];
            let n = s.read(&mut b).await.unwrap_or(0);
            tudo.extend_from_slice(&b[..n]);
            let corpo = format!("{{\"prova\":\"{}\"}}", "0".repeat(64));
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                corpo.len()
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
        tudo
    });
    let ex = Executor::Remoto {
        porta,
        pasta: Some(dir.clone()),
    };
    let r = ex
        .executar(json!({"acao": "rede_wifi", "dispositivo": "roteador-1", "ssid": "x", "senha": "segredo-de-teste"}))
        .await;
    let visto = String::from_utf8_lossy(&recebido.await.unwrap()).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(r.is_err(), "MCP aceitou um ouvinte sem a chave");
    assert!(
        !visto.contains(&chave),
        "a chave vazou para o ouvinte falso"
    );
    assert!(
        !visto.contains("Bearer"),
        "mandou Authorization ao ouvinte falso"
    );
    assert!(
        !visto.contains("segredo-de-teste"),
        "o comando vazou ao ouvinte falso"
    );
}

#[test]
fn prova_e_hmac_sha256_da_chave() {
    // RFC 4231, caso 2 adaptado: confere só que a prova depende da chave e do desafio.
    let a = servidor::sessao::prova("chave-a", "d1");
    assert_eq!(a.len(), 64);
    assert_ne!(a, servidor::sessao::prova("chave-b", "d1"));
    assert_ne!(a, servidor::sessao::prova("chave-a", "d2"));
    assert_eq!(a, servidor::sessao::prova("chave-a", "d1"));
}
