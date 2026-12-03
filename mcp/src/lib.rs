//! Servidor MCP por stdio (JSON-RPC 2.0, uma mensagem por linha). Cada ferramenta vira um
//! comando no app aberto: se o app está rodando, o agente aparece ao vivo na tela do usuário.

mod ferramentas;

use serde_json::{json, Value};
use servidor::{App, Ator};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const VERSOES: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCOES: &str = "Você controla o emulador-microcontrolador AO VIVO: o usuário vê o seu cursor \
na tela e cada ação acontece na hora. Fluxo típico: (1) laboratorio_estado e catalogo; (2) no Mapa, \
dispositivo_adicionar (esp32-devkit-v1, roteador-wifi, broker-mqtt…) e rede_conectar para dar IP; \
(3) na bancada de cada ESP32, peca_adicionar com 'encaixe' nos furos da protoboard e fio_ligar entre \
placa:<pino>, protoboard:<furo> e <peça>:<pino>; (4) circuito_verificar e corrija os avisos. Use \
'dizer' para narrar em frases curtas o que vai fazer. Projeto do Wokwi, Fritzing, SimulIDE, Arduino IDE ou PlatformIO entra \
como um ESP32 novo com laboratorio_importar; laboratorio_exportar gera diagram.json ou netlist KiCad. Tudo pode ser desfeito com 'desfazer'. A \
execução do firmware: firmware_carregar (ou compilar com 'dispositivo') grava o firmware e deixa PAUSADO; \
executar põe para rodar (velocidade 1 = tempo real, 0 = máximo; por_segundos + esperar para andar um \
trecho); serial_esperar('texto') espera a saída; pino_ler/pino_definir, peca_ajustar (DHT22, botão, \
potenciômetro…) e tela_capturar (SSD1306) mexem e olham o circuito rodando; pausar e reiniciar controlam \
o relógio. Placas: esp32-devkit-v1, arduino-uno (D0–D13, A0–A5) e raspberry-pi-pico (GP0–GP28); o \
catalogo lista os pinos. Pino LED no circuito: placa:<pino> → resistor → LED → placa:GND. Rede: o ESP32 ligado a um roteador-wifi no Mapa (rede_conectar) pega IP pelo DHCP do roteador quando o firmware roda; rede_wifi ajusta SSID/senha do AP para bater com o sketch; rede_publicar abre a porta do ESP32 (ex.: servidor web) no PC; rede_estado mostra IPs e portas; eventos lista os pacotes; simulacao liga o modo Simulação (relógio parado, passo a passo, filtro por protocolo).";

/// Para onde as ferramentas mandam os comandos.
pub enum Executor {
    /// App neste mesmo processo.
    Local(Arc<App>),
    /// App já aberto em outro processo (`emulador-mcu abrir`), na porta dada. O segredo da
    /// sessão vem do arquivo só do usuário (`servidor::sessao`), lido a cada chamada; `pasta`
    /// `None` = pasta padrão.
    Remoto {
        porta: u16,
        pasta: Option<std::path::PathBuf>,
    },
}

impl Executor {
    pub async fn executar(&self, comando: Value) -> Result<Value, String> {
        match self {
            Executor::Local(app) => app.executar(Ator::Agente, comando).await,
            Executor::Remoto { porta, pasta } => {
                let chave = servidor::sessao::ler_chave(pasta.as_deref(), *porta)?;
                conferir_servidor(*porta, &chave).await?;
                post_comando(*porta, &chave, comando).await
            }
        }
    }
}

/// Maior resposta HTTP aceita do app local.
const MAX_RESPOSTA: u64 = 64 << 20;

/// Requisição HTTP/1.1 mínima ao app local; devolve (status, corpo).
async fn http_local(porta: u16, req: String) -> Result<(String, String), String> {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", porta))
        .await
        .map_err(|e| format!("o emulador não está aberto na porta {porta}: {e}"))?;
    s.write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut resp = Vec::new();
    s.take(MAX_RESPOSTA)
        .read_to_end(&mut resp)
        .await
        .map_err(|e| e.to_string())?;
    let txt = String::from_utf8_lossy(&resp);
    let (cabecalho, corpo) = txt.split_once("\r\n\r\n").ok_or("resposta HTTP inválida")?;
    let status = cabecalho.split(' ').nth(1).unwrap_or("").to_string();
    Ok((status, corpo.to_string()))
}

/// Confere que quem ouve em `127.0.0.1:<porta>` é o app desta sessão, antes de mandar a chave
/// (EMU-SA-12): manda um desafio aleatório e exige o HMAC dele com a chave do arquivo. Um
/// programa que ocupou a porta depois de o app morrer não conhece a chave e é recusado sem
/// receber nada além do desafio.
pub async fn conferir_servidor(porta: u16, chave: &str) -> Result<(), String> {
    let desafio = servidor::sessao::gerar()?;
    let req = format!(
        "GET /api/prova?desafio={desafio} HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nConnection: close\r\n\r\n"
    );
    let (status, corpo) = http_local(porta, req).await?;
    let prova = serde_json::from_str::<Value>(corpo.trim())
        .ok()
        .and_then(|v| v["prova"].as_str().map(str::to_string));
    match prova {
        Some(p)
            if status == "200"
                && servidor::sessao::iguais(&p, &servidor::sessao::prova(chave, &desafio)) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "quem ouve em 127.0.0.1:{porta} não provou ser o emulador desta sessão (a chave do \
             arquivo pode ser de uma sessão que já fechou); a chave não foi enviada. Feche o programa que ocupa a porta ou abra o emulador de novo com \
             `emulador-mcu abrir --porta {porta}`"
        )),
    }
}

/// POST /api/comando no app local (HTTP/1.1 mínimo, sem dependências), com o segredo da sessão
/// no `Authorization: Bearer` (EMU-SA-02). Chamar depois de [`conferir_servidor`].
async fn post_comando(porta: u16, chave: &str, comando: Value) -> Result<Value, String> {
    let corpo = json!({ "ator": "agente", "comando": comando }).to_string();
    let req = format!(
        "POST /api/comando HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nAuthorization: Bearer {chave}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
    let (status, corpo) = http_local(porta, req).await?;
    match status.as_str() {
        "401" => {
            return Err(format!(
                "o app na porta {porta} recusou a chave da sessão (401). Feche e abra o emulador \
                 de novo com `emulador-mcu abrir --porta {porta}`, com o mesmo usuário"
            ))
        }
        "403" => return Err(format!("o app na porta {porta} recusou a origem (403)")),
        _ => {}
    }
    let v: Value =
        serde_json::from_str(corpo.trim()).map_err(|e| format!("resposta inválida do app: {e}"))?;
    if v["ok"].as_bool() == Some(true) {
        Ok(v["resultado"].clone())
    } else {
        Err(v["erro"]
            .as_str()
            .unwrap_or("erro desconhecido")
            .to_string())
    }
}

fn resposta(id: Value, resultado: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": resultado })
}

fn erro(id: Value, codigo: i64, mensagem: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensagem } })
}

/// Trata uma mensagem JSON-RPC. Notificações devolvem `None`.
pub async fn tratar(executor: &Executor, msg: Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let metodo = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let id = id?; // sem id = notificação (initialized, cancelled…)
    Some(match metodo {
        "initialize" => {
            let pedida = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(VERSOES[1]);
            let versao = if VERSOES.contains(&pedida) {
                pedida
            } else {
                VERSOES[1]
            };
            resposta(
                id,
                json!({
                    "protocolVersion": versao,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "emulador-microcontrolador", "title": "Emulador de Microcontroladores", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCOES,
                }),
            )
        }
        "ping" => resposta(id, json!({})),
        "tools/list" => resposta(id, json!({ "tools": ferramentas::lista() })),
        "resources/list" => resposta(id, json!({ "resources": [] })),
        "resources/templates/list" => resposta(id, json!({ "resourceTemplates": [] })),
        "prompts/list" => resposta(id, json!({ "prompts": [] })),
        "tools/call" => {
            let nome = params.get("name").and_then(Value::as_str).unwrap_or("");
            if !ferramentas::lista().iter().any(|f| f["name"] == nome) {
                return Some(erro(
                    id,
                    -32602,
                    &format!("ferramenta desconhecida: {nome}"),
                ));
            }
            let mut comando = params
                .get("arguments")
                .cloned()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            comando["acao"] = json!(nome);
            match executor.executar(comando).await {
                Ok(r) => {
                    let mensagem = r["mensagem"].as_str().unwrap_or("").to_string();
                    let dados = serde_json::to_string_pretty(&r["dados"]).unwrap_or_default();
                    let texto = if dados == "{}" || dados == "null" {
                        mensagem
                    } else {
                        format!("{mensagem}\n{dados}")
                    };
                    resposta(
                        id,
                        json!({ "content": [{ "type": "text", "text": texto }], "isError": false }),
                    )
                }
                Err(e) => resposta(
                    id,
                    json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
                ),
            }
        }
        outro => erro(id, -32601, &format!("método não suportado: {outro}")),
    })
}

/// Lê mensagens do stdin e responde no stdout até o cliente fechar. Logs só no stderr.
pub async fn rodar(executor: Executor) -> std::io::Result<()> {
    let mut linhas = BufReader::new(tokio::io::stdin()).lines();
    let mut saida = tokio::io::stdout();
    while let Some(linha) = linhas.next_line().await? {
        if linha.trim().is_empty() {
            continue;
        }
        let resposta = match serde_json::from_str::<Value>(&linha) {
            Ok(msg) => tratar(&executor, msg).await,
            Err(e) => Some(erro(Value::Null, -32700, &format!("JSON inválido: {e}"))),
        };
        if let Some(r) = resposta {
            saida.write_all(format!("{r}\n").as_bytes()).await?;
            saida.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[tokio::test]
    async fn fluxo_mcp_basico() {
        let app = App::novo(laboratorio::Laboratorio::novo("t"), None, 4810);
        let ex = Executor::Local(app.clone());
        let init = tratar(&ex, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).await.unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert!(tratar(
            &ex,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .await
        .is_none());
        let lista = tratar(&ex, json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
            .await
            .unwrap();
        assert!(lista["result"]["tools"].as_array().unwrap().len() >= 20);
        let r = tratar(&ex, json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"dispositivo_adicionar","arguments":{"tipo":"esp32-devkit-v1"}}})).await.unwrap();
        assert_eq!(r["result"]["isError"], false);
        assert!(r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("esp32-1"));
        let r = tratar(&ex, json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"peca_adicionar","arguments":{"dispositivo":"esp32-1","tipo":"nada"}}})).await.unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    /// EMU-SA-02: o MCP Remoto lê a chave do arquivo do usuário e passa; sem arquivo, erro
    /// claro; chave velha, recusada pela prova do servidor sem enviar a chave.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn remoto_le_a_chave_do_arquivo() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let porta = listener.local_addr().unwrap().port();
        let app = App::novo(laboratorio::Laboratorio::novo("remoto"), None, porta);
        let chave = app.chave().to_string();
        let pasta =
            std::env::temp_dir().join(format!("emu-mcp-remoto-{}-{porta}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let ex = Executor::Remoto {
            porta,
            pasta: Some(pasta.clone()),
        };
        // Mesmo roteamento do app, sem gravar a chave na pasta real do usuário.
        tokio::spawn(servidor::servir_sem_arquivo(app, listener));
        let chamar = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"laboratorio_estado","arguments":{}}});

        // Sem o arquivo: erro que diz o que fazer.
        let r = tratar(&ex, chamar.clone()).await.unwrap();
        assert_eq!(r["result"]["isError"], true, "{r}");
        let texto = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(texto.contains("chave da sessão"), "{texto}");

        // Chave de outra sessão: o app não prova conhecê-la e a chave nem é enviada (EMU-SA-12).
        servidor::sessao::gravar_chave(&pasta, porta, &servidor::sessao::gerar().unwrap()).unwrap();
        let r = tratar(&ex, chamar.clone()).await.unwrap();
        assert_eq!(r["result"]["isError"], true, "{r}");
        assert!(r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("não provou"));

        // Chave desta sessão no arquivo: funciona.
        servidor::sessao::gravar_chave(&pasta, porta, &chave).unwrap();
        let r = tratar(&ex, chamar).await.unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert!(r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("remoto"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[tokio::test]
    async fn ferramentas_de_rede_e_simulacao() {
        let app = App::novo(laboratorio::Laboratorio::novo("t"), None, 4817);
        let ex = Executor::Local(app.clone());
        let lista = tratar(&ex, json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .await
            .unwrap();
        let nomes: Vec<String> = lista["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_string())
            .collect();
        for n in [
            "eventos",
            "simulacao",
            "rede_estado",
            "rede_wifi",
            "rede_publicar",
            "aula_abrir",
            "codigo_definir",
            "aula_corrigir",
            "aula_fechar",
            "sessao_gravar",
            "sessao_parar",
            "sessao_reproduzir",
        ] {
            assert!(nomes.iter().any(|x| x == n), "falta {n}");
        }
        let chamar = |nome: &str, args: Value| json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":nome,"arguments":args}});
        let r = tratar(&ex, chamar("eventos", json!({"protocolos":["mqtt"]})))
            .await
            .unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        let r = tratar(&ex, chamar("simulacao", json!({"ligar":true})))
            .await
            .unwrap();
        assert!(r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Simulação ligado"));
        let r = tratar(&ex, chamar("eventos", json!({"protocolos":["xyz"]})))
            .await
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        // Sem roteador, rede_wifi explica o que falta.
        let r = tratar(&ex, chamar("rede_wifi", json!({"ssid":"casa"})))
            .await
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
    }
}
