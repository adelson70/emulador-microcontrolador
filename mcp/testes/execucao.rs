//! Ponta a ponta pelo MCP: monta a bancada, grava o firmware, executa e confere o resultado
//! pelas mesmas ferramentas que o agente usa.

use mcp::Executor;
use serde_json::{json, Value};
use servidor::App;
use std::path::Path;

async fn chamar(ex: &Executor, acao: &str, args: Value) -> Result<Value, String> {
    let mut c = args;
    c["acao"] = json!(acao);
    ex.executar(c).await.map(|r| r["dados"].clone())
}

async fn ok(ex: &Executor, acao: &str, args: Value) -> Value {
    chamar(ex, acao, args)
        .await
        .unwrap_or_else(|e| panic!("{acao} falhou: {e}"))
}

/// Bancada com LED + resistor entre `pino` e o GND. Devolve (dispositivo, led).
async fn montar(ex: &Executor, tipo: &str, pino: &str) -> (String, String) {
    let d = ok(ex, "dispositivo_adicionar", json!({"tipo": tipo})).await;
    let disp = d["id"].as_str().expect("id do dispositivo").to_string();
    let r = ok(
        ex,
        "peca_adicionar",
        json!({"dispositivo": disp, "tipo": "resistor"}),
    )
    .await;
    let l = ok(
        ex,
        "peca_adicionar",
        json!({"dispositivo": disp, "tipo": "led"}),
    )
    .await;
    let (r, l) = (
        r["id"].as_str().unwrap().to_string(),
        l["id"].as_str().unwrap().to_string(),
    );
    for (de, para) in [
        (format!("placa:{pino}"), format!("{r}:1")),
        (format!("{r}:2"), format!("{l}:A")),
        (format!("{l}:K"), "placa:GND".to_string()),
    ] {
        ok(
            ex,
            "fio_ligar",
            json!({"dispositivo": disp, "de": de, "para": para}),
        )
        .await;
    }
    (disp, l)
}

fn hex(palavras: &[u16]) -> String {
    let bytes: Vec<u8> = palavras.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mut s = String::new();
    for (i, bloco) in bytes.chunks(16).enumerate() {
        let end = (i * 16) as u16;
        let mut reg = vec![bloco.len() as u8, (end >> 8) as u8, end as u8, 0];
        reg.extend_from_slice(bloco);
        let soma = reg.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        reg.push(0u8.wrapping_sub(soma));
        s.push(':');
        for b in reg {
            s.push_str(&format!("{b:02X}"));
        }
        s.push('\n');
    }
    s.push_str(":00000001FF\n");
    s
}

#[tokio::test]
async fn avr_pisca_pb5_e_o_led_da_bancada_muda_pelo_mcp() {
    let app = App::novo(laboratorio::Laboratorio::novo("t"), None, 4811);
    let ex = Executor::Local(app);
    let (disp, led) = montar(&ex, "arduino-uno", "D13").await;
    let prog: [u16; 16] = [
        0xE008, 0xBF0E, 0xEF0F, 0xBF0D, 0x9A25, 0x9A2D, 0xD003, 0x982D, 0xD001, 0xCFFB, 0xE080,
        0xE194, 0x5081, 0x4090, 0xF7E9, 0x9508,
    ];
    let b64 = execucao::base64::codificar(hex(&prog).as_bytes());
    let r = ok(
        &ex,
        "firmware_carregar",
        json!({"dispositivo": disp, "base64": b64, "nome": "pisca.hex"}),
    )
    .await;
    assert_eq!(r["estado"], "pausado");
    let (mut acesos, mut apagados) = (0, 0);
    for _ in 0..40 {
        ok(
            &ex,
            "executar",
            json!({"dispositivo": disp, "velocidade": 0, "por_segundos": 0.0003, "esperar": true}),
        )
        .await;
        let e = ok(&ex, "execucao_estado", json!({"dispositivo": disp})).await;
        if e["pecas"][&led]["aceso"] == json!(true) {
            acesos += 1;
        } else {
            apagados += 1;
        }
    }
    assert!(
        acesos >= 5 && apagados >= 5,
        "acesos={acesos} apagados={apagados}"
    );
    let p = ok(&ex, "pino_ler", json!({"dispositivo": disp, "pino": "D13"})).await;
    assert_eq!(p["modo"], "saida");
    let erro = chamar(&ex, "pausar", json!({"dispositivo": "nao-existe"})).await;
    assert!(erro.is_err());

    // mexer no circuito com o firmware carregado refaz a netlist: sem o fio do GND o LED apaga
    let estado = ok(&ex, "laboratorio_estado", json!({})).await;
    let fio_gnd = estado["fios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["para"] == "placa:GND" || f["de"] == "placa:GND")
        .expect("fio do GND")["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(&ex, "fio_remover", json!({"id": fio_gnd})).await;
    for _ in 0..20 {
        ok(
            &ex,
            "executar",
            json!({"dispositivo": disp, "velocidade": 0, "por_segundos": 0.0003, "esperar": true}),
        )
        .await;
        let e = ok(&ex, "execucao_estado", json!({"dispositivo": disp})).await;
        assert_eq!(
            e["pecas"][&led]["aceso"],
            json!(false),
            "sem GND o LED não acende"
        );
    }
    // remover o dispositivo encerra a execução dele
    ok(&ex, "dispositivo_remover", json!({"id": disp})).await;
    assert!(chamar(&ex, "executar", json!({"dispositivo": disp}))
        .await
        .is_err());
}

#[tokio::test]
async fn peca_ajustar_sem_firmware_edita_a_propriedade_no_laboratorio() {
    let app = App::novo(laboratorio::Laboratorio::novo("t"), None, 4813);
    let ex = Executor::Local(app);
    let (disp, _led) = montar(&ex, "arduino-uno", "D13").await;
    let r = ok(
        &ex,
        "peca_adicionar",
        json!({"dispositivo": disp, "tipo": "dht22"}),
    )
    .await;
    let dht = r["id"].as_str().unwrap().to_string();
    ok(
        &ex,
        "peca_ajustar",
        json!({"peca": dht, "propriedade": "temperatura", "valor": 31.5}),
    )
    .await;
    let estado = ok(&ex, "laboratorio_estado", json!({})).await;
    let p = estado["pecas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == json!(dht))
        .unwrap();
    assert_eq!(p["propriedades"]["temperatura"], json!(31.5));
    // sem firmware, as ferramentas de execução explicam o que falta
    let e = chamar(&ex, "executar", json!({})).await.unwrap_err();
    assert!(e.contains("firmware_carregar"), "{e}");
}

#[tokio::test]
async fn esp32_hello_world_chega_na_serial_pelo_mcp() {
    if mcu_esp32::rom::localizar(mcu_esp32::Chip::Esp32).is_none() {
        assert!(
            std::env::var_os("EMULADOR_EXIGIR_ROM").is_none(),
            "EMULADOR_EXIGIR_ROM está ligado e a ROM do ESP32 não foi achada"
        );
        eprintln!("PULADO: ROM do ESP32 não encontrada (defina EMULADOR_ROM_DIR)");
        return;
    }
    let app = App::novo(laboratorio::Laboratorio::novo("t"), None, 4812);
    let ex = Executor::Local(app);
    let (disp, led) = montar(&ex, "esp32-devkit-v1", "GPIO2").await;
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcus/esp32/testes/hello-classico");
    ok(
        &ex,
        "firmware_carregar",
        json!({"dispositivo": disp, "caminho": pasta}),
    )
    .await;
    ok(&ex, "executar", json!({"dispositivo": disp})).await;
    let r = ok(
        &ex,
        "serial_esperar",
        json!({"dispositivo": disp, "texto": "Hello world!", "timeout": 300}),
    )
    .await;
    assert_eq!(r["encontrado"], true);
    // o firmware não mexe no GPIO2: o LED fica apagado, mas está na bancada
    let e = ok(&ex, "execucao_estado", json!({"dispositivo": disp})).await;
    assert_eq!(e["pecas"][&led]["aceso"], json!(false));
    ok(&ex, "pausar", json!({"dispositivo": disp})).await;
    // `serial_ler` devolve o que veio desde a última leitura
    let t = ok(
        &ex,
        "serial_ler",
        json!({"dispositivo": disp, "tudo": true}),
    )
    .await;
    assert!(t["texto"].as_str().unwrap().contains("Hello world!"));
}
