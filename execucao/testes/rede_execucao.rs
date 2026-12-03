//! A rede do laboratório ligada à execução: dispositivos do Mapa trocando pacotes pela
//! `RedeLaboratorio`, com os eventos e o modo Simulação.
//!
//! O teste com firmware real usa o `wifi-apsta` do esp32sim (MIT; avisos em
//! `testes/wifi-apsta-classico/NOTICE.txt`): a estação dele entra em `esp32sim`/`esp32sim-pass`,
//! pega IP e pinga o gateway 5 vezes.

use execucao::firmware::ler_firmware;
use execucao::rede_lab::RedeLaboratorio;
use execucao::{EstadoSessao, Sessao};
use laboratorio::catalogo::placa_de;
use laboratorio::{aplicar, Comando, Laboratorio};
use rede::{IdEstacao, Protocolo};
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn rodar(lab: &mut Laboratorio, v: Value) -> Value {
    let c: Comando = serde_json::from_value(v).expect("comando válido");
    aplicar(lab, c).expect("comando aceito").dados
}

fn adicionar(lab: &mut Laboratorio, tipo: &str) -> String {
    let d = rodar(lab, json!({"acao":"dispositivo_adicionar","tipo":tipo}));
    d["id"].as_str().expect("id").to_string()
}

fn ligar(lab: &mut Laboratorio, a: &str, b: &str) {
    rodar(
        lab,
        json!({"acao":"rede_conectar","a":a,"b":b,"meio":"wifi"}),
    );
}

fn ip_de(lab: &Laboratorio, id: &str) -> Ipv4Addr {
    lab.dispositivo(id)
        .and_then(|d| d.rede.ip.as_deref())
        .and_then(|s| s.parse().ok())
        .expect("IP do Mapa")
}

/// Espera a condição, até `limite`.
fn esperar(limite: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let fim = Instant::now() + limite;
    while Instant::now() < fim {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn eventos(rl: &RedeLaboratorio) -> Vec<Value> {
    rl.eventos(0, 100_000, None, None)["eventos"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Sem firmware (não precisa da ROM): um PC virtual pede a página ao servidor HTTP virtual do
/// Mapa, e no modo Simulação o pedido e a resposta só andam com o passo.
#[test]
fn pc_virtual_e_servidor_http_do_mapa_trocam_pacotes_e_a_simulacao_segura() {
    let mut lab = Laboratorio::novo("rede");
    let roteador = adicionar(&mut lab, "roteador-wifi");
    let pc = adicionar(&mut lab, "pc-virtual");
    let srv = adicionar(&mut lab, "servidor-http");
    ligar(&mut lab, &pc, &roteador);
    ligar(&mut lab, &srv, &roteador);
    let rl = RedeLaboratorio::nova();
    rl.atualizar(&lab);
    assert_eq!(rl.roteadores(), vec![roteador.clone()]);
    let ip_srv = ip_de(&lab, &srv);

    // O PC pega o IP do Mapa pelo DHCP.
    let pc_id = IdEstacao(0);
    let mut ip_pc = None;
    for _ in 0..1000 {
        rl.avancar_todas(5_000);
        ip_pc = rl.com_rede(&roteador, |r| r.estacao(pc_id).ip()).flatten();
        if ip_pc.is_some() {
            break;
        }
    }
    assert_eq!(ip_pc, Some(ip_de(&lab, &pc)));

    // Simulação só de HTTP: o TCP do handshake passa direto; o GET fica retido.
    rl.simulacao_ligar(Some(vec![Protocolo::Http]));
    let h = rl
        .com_rede(&roteador, |r| r.estacao(pc_id).tcp_conectar(ip_srv, 80))
        .unwrap()
        .unwrap();
    let mut enviado = false;
    for _ in 0..400 {
        rl.avancar_todas(1_000);
        if !enviado {
            enviado = rl
                .com_rede(&roteador, |r| {
                    let e = r.estacao(pc_id);
                    e.tcp_aberta(h) && e.tcp_enviar(h, b"GET / HTTP/1.0\r\nHost: x\r\n\r\n") > 0
                })
                .unwrap();
        }
        if rl.simulacao_retidos() > 0 {
            break;
        }
    }
    let sim = rl.simulacao_json(10);
    let retido = &sim["retidos"][0];
    assert_eq!(retido["protocolo"], "http", "{sim}");
    assert_eq!(retido["de"], pc.as_str());
    assert_eq!(retido["para"], srv.as_str());
    assert!(retido["resumo"].as_str().unwrap().starts_with("GET / "));
    // Sem passo, o tempo anda e a resposta não vem.
    rl.avancar_todas(200_000);
    assert_eq!(rl.simulacao_retidos(), 1);

    // Passo 1: o GET chega ao servidor; a resposta dele fica retida.
    let p1 = rl.simulacao_passo().expect("GET retido");
    assert_eq!(p1["estado"], "entregue");
    let mut resposta = String::new();
    for _ in 0..200 {
        rl.avancar_todas(1_000);
        if rl.simulacao_retidos() > 0 {
            break;
        }
    }
    let sim = rl.simulacao_json(10);
    assert_eq!(sim["retidos"][0]["de"], srv.as_str(), "{sim}");
    assert!(
        sim["retidos"][0]["resumo"]
            .as_str()
            .unwrap()
            .starts_with("HTTP/1.1 200"),
        "{sim}"
    );
    // Passos até esvaziar; o PC lê a página.
    for _ in 0..400 {
        while rl.simulacao_passo().is_some() {}
        rl.avancar_todas(1_000);
        let lido = rl
            .com_rede(&roteador, |r| r.estacao(pc_id).tcp_ler(h))
            .unwrap();
        resposta.push_str(&String::from_utf8_lossy(&lido));
        if resposta.contains("</p>") {
            break;
        }
    }
    assert!(
        resposta.contains("Servidor HTTP virtual"),
        "resposta: {resposta}"
    );

    // O registro do laboratório tem a conversa com os nomes do Mapa.
    let todos = eventos(&rl);
    assert!(todos
        .iter()
        .any(|e| e["protocolo"] == "dhcp" && e["de"] == pc.as_str()));
    assert!(todos
        .iter()
        .any(|e| e["protocolo"] == "http" && e["de"] == srv.as_str() && e["para"] == pc.as_str()));
    let ids: Vec<u64> = todos.iter().map(|e| e["id"].as_u64().unwrap()).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
    // Filtro e cursor.
    let so_http = rl.eventos(0, 100, Some(&[Protocolo::Http]), None);
    assert!(so_http["eventos"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["protocolo"] == "http"));
    let fim = rl.ultimo_evento();
    assert_eq!(rl.eventos(fim, 100, None, None)["eventos"], json!([]));
    assert_eq!(rl.simulacao_desligar(), 0);
}

fn rom_disponivel() -> bool {
    let achada = mcu_esp32::rom::localizar(mcu_esp32::Chip::Esp32).is_some();
    if !achada {
        assert!(
            std::env::var_os("EMULADOR_EXIGIR_ROM").is_none(),
            "EMULADOR_EXIGIR_ROM está ligado e a ROM do ESP32 não foi achada"
        );
        eprintln!("PULADO: ROM do ESP32 não encontrada (defina EMULADOR_ROM_DIR)");
    }
    achada
}

fn apsta() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testes/wifi-apsta-classico")
        .to_string_lossy()
        .into_owned()
}

/// Roda a sessão (no máximo da velocidade) até `cond`, e pausa.
fn rodar_ate(s: &Sessao, limite: Duration, cond: impl FnMut() -> bool) -> bool {
    s.executar(Some(0.0), None).unwrap();
    let ok = esperar(limite, cond);
    s.pausar().unwrap();
    ok
}

/// O critério da fase: firmware real do ESP32 pega IP do roteador do Mapa (DHCP passo a passo no
/// modo Simulação), pinga o gateway, e um PC virtual do Mapa troca pacotes com ele.
#[test]
fn esp32_com_firmware_real_e_pc_virtual_trocam_pacotes_e_a_simulacao_mostra() {
    if !rom_disponivel() {
        return;
    }
    let mut lab = Laboratorio::novo("rede");
    let roteador = adicionar(&mut lab, "roteador-wifi");
    let esp = adicionar(&mut lab, "esp32-devkit-v1");
    let pc = adicionar(&mut lab, "pc-virtual");
    ligar(&mut lab, &esp, &roteador);
    ligar(&mut lab, &pc, &roteador);
    let ip_esp = ip_de(&lab, &esp);
    // SSID/senha do sketch, pelo comando do laboratório (o mesmo da interface e do MCP).
    aplicar(
        &mut lab,
        Comando::RedeWifi {
            roteador: Some(roteador.clone()),
            ssid: Some("esp32sim".into()),
            senha: Some("esp32sim-pass".into()),
        },
    )
    .unwrap();
    let rl = Arc::new(RedeLaboratorio::nova());
    rl.atualizar(&lab);
    assert_eq!(
        rl.config_wifi(&esp).as_deref(),
        Some("ssid=esp32sim,psk=esp32sim-pass")
    );

    let fw = ler_firmware("esp32", Some(&apsta()), None, None, None, None).unwrap();
    let placa = placa_de("esp32-devkit-v1").unwrap();
    let s = Sessao::criar_com_rede(placa, fw, &lab, &esp, Some(rl.clone())).unwrap();

    // Modo Simulação só de DHCP: cada mensagem para no switch até o passo. O PC virtual também
    // pede IP, então a conversa dele se mistura à do ESP32.
    rl.simulacao_ligar(Some(vec![Protocolo::Dhcp]));
    let mut conversa: Vec<(String, String)> = Vec::new();
    let completa = |c: &[(String, String)]| {
        let pos = |r: &str, de: &str| c.iter().position(|(x, d)| x == r && d == de);
        match (pos("DHCP Request", &esp), c.len()) {
            (Some(i), n) => c[i + 1..n]
                .iter()
                .any(|(x, d)| x == "DHCP Ack" && *d == roteador),
            _ => false,
        }
    };
    for _ in 0..40 {
        if completa(&conversa) {
            break;
        }
        if rl.simulacao_retidos() == 0 {
            assert!(
                rodar_ate(&s, Duration::from_secs(300), || rl.simulacao_retidos() > 0),
                "nenhum pacote DHCP retido. Conversa: {conversa:?}. Serial: {}",
                s.serial_ler(true)
            );
        }
        let sim = rl.simulacao_json(10);
        assert_eq!(sim["retidos"][0]["estado"], "retido", "{sim}");
        assert_eq!(sim["retidos"][0]["protocolo"], "dhcp", "{sim}");
        let passo = rl.simulacao_passo().expect("passo");
        assert_eq!(passo["estado"], "entregue");
        conversa.push((
            passo["resumo"].as_str().unwrap().to_string(),
            passo["de"].as_str().unwrap_or("?").to_string(),
        ));
    }
    assert!(
        completa(&conversa),
        "conversa DHCP incompleta: {conversa:?}"
    );
    // Discover → Offer → Request → Ack, nessa ordem (com as do PC no meio).
    let mut i = 0;
    for (r, de) in [
        ("DHCP Discover", &esp),
        ("DHCP Offer", &roteador),
        ("DHCP Request", &esp),
        ("DHCP Ack", &roteador),
    ] {
        i += conversa[i..]
            .iter()
            .position(|(x, d)| x == r && d == de)
            .unwrap_or_else(|| panic!("faltou {r} de {de} na ordem: {conversa:?}"))
            + 1;
    }
    // Volta ao Tempo real: o firmware termina o DHCP e pinga o gateway.
    rl.simulacao_desligar();
    s.executar(Some(0.0), None).unwrap();
    let lido = s
        .serial_esperar("PING done sent=5 received=5", Duration::from_secs(600))
        .expect("o firmware pinga o gateway");
    assert!(lido.contains(&format!("GOT_IP ip={ip_esp}")), "{lido}");

    // O PC virtual (rodando junto) pega IP e abre TCP com o ESP32: a pilha do firmware responde
    // (RST, porta 80 fechada).
    let pc_id = IdEstacao(0);
    assert!(
        esperar(Duration::from_secs(300), || rl
            .com_rede(&roteador, |r| r.estacao(pc_id).ip())
            .flatten()
            .is_some()),
        "o PC virtual não pegou IP"
    );
    let h = rl
        .com_rede(&roteador, |r| r.estacao(pc_id).tcp_conectar(ip_esp, 80))
        .unwrap()
        .unwrap();
    assert!(
        esperar(Duration::from_secs(300), || rl
            .com_rede(&roteador, |r| r.estacao(pc_id).tcp_encerrada(h))
            .unwrap()),
        "o ESP32 não respondeu ao PC"
    );
    s.pausar().unwrap();
    assert_eq!(s.estado(), EstadoSessao::Pausado);

    let todos = eventos(&rl);
    // TCP na porta 80 aparece como HTTP no registro.
    let par = |de: &str, para: &str, p: &str| {
        todos.iter().any(|e| {
            e["de"] == de
                && e["para"] == para
                && (e["protocolo"] == p || (p == "tcp" && e["protocolo"] == "http"))
        })
    };
    assert!(par(&esp, &roteador, "icmp"), "ping do ESP32 ao roteador");
    assert!(par(&roteador, &esp, "icmp"), "resposta do ping");
    let do_pc: Vec<String> = todos
        .iter()
        .filter(|e| e["de"] == pc.as_str() || e["para"] == pc.as_str())
        .map(|e| {
            format!(
                "{} {} {}->{} {}",
                e["id"], e["protocolo"], e["de"], e["para"], e["resumo"]
            )
        })
        .collect();
    assert!(par(&pc, &esp, "tcp"), "SYN do PC ao ESP32: {do_pc:#?}");
    assert!(par(&esp, &pc, "tcp"), "RST do ESP32 ao PC");
    assert!(rl.estado_json()["redes"][0]["membros"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["dispositivo"] == esp.as_str() && m["ip_concedido"] == ip_esp.to_string()));
}

/// Os laboratórios de exemplo da rede abrem com os IPs e MACs que o Mapa daria, e cada
/// dispositivo de rede entra na rede do roteador.
#[test]
fn exemplos_de_rede_montam_a_rede_do_laboratorio() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../exemplos");
    for (pasta, membros) in [("rede-wifi-apsta", 3), ("webserver", 1), ("mqtt", 3)] {
        let txt = std::fs::read_to_string(raiz.join(pasta).join("laboratorio.json")).unwrap();
        let lab: Laboratorio = serde_json::from_str(&txt).unwrap();
        let mut refeito = lab.clone();
        laboratorio::rede::atualizar(&mut refeito);
        assert_eq!(refeito, lab, "{pasta}: IPs/MACs diferentes dos do Mapa");
        let rl = RedeLaboratorio::nova();
        rl.atualizar(&lab);
        let est = rl.estado_json();
        assert_eq!(
            est["redes"][0]["membros"].as_array().unwrap().len(),
            membros,
            "{pasta}: {est}"
        );
        assert!(rl.config_wifi("esp32-1").is_some(), "{pasta}");
    }
}

/// `rede_captura`: com a captura ligada, o DHCP do PC virtual vai para o `.pcap` (Ethernet, em
/// ordem de tempo); desligada, nada novo entra, mas o que já foi capturado fica.
#[test]
fn captura_da_rede_vira_pcap() {
    let mut lab = Laboratorio::novo("rede");
    let roteador = adicionar(&mut lab, "roteador-wifi");
    let pc = adicionar(&mut lab, "pc-virtual");
    ligar(&mut lab, &pc, &roteador);
    let rl = RedeLaboratorio::nova();
    rl.atualizar(&lab);
    assert_eq!(rl.captura_json()["ligada"], false);
    rl.captura_ligar(true);
    for _ in 0..1000 {
        rl.avancar_todas(5_000);
        if rl
            .com_rede(&roteador, |r| r.estacao(IdEstacao(0)).ip())
            .flatten()
            .is_some()
        {
            break;
        }
    }
    let info = rl.captura_json();
    let n = info["quadros"].as_u64().unwrap();
    assert!(n >= 4, "DHCP tem ao menos 4 quadros: {info}");
    let p = rl.captura_pcap();
    assert_eq!(&p[..4], &[0xd4, 0xc3, 0xb2, 0xa1]);
    assert_eq!(u32::from_le_bytes(p[20..24].try_into().unwrap()), 1);
    // primeiro quadro: DHCP Discover em broadcast
    let tam = u32::from_le_bytes(p[32..36].try_into().unwrap()) as usize;
    let quadro = &p[40..40 + tam];
    assert_eq!(&quadro[..6], &[0xff; 6]);
    // instantes em ordem
    let mut pos = 24;
    let mut antes = 0u64;
    while pos < p.len() {
        let s = u32::from_le_bytes(p[pos..pos + 4].try_into().unwrap()) as u64;
        let us = u32::from_le_bytes(p[pos + 4..pos + 8].try_into().unwrap()) as u64;
        let t = s * 1_000_000 + us;
        assert!(t >= antes);
        antes = t;
        pos += 16 + u32::from_le_bytes(p[pos + 8..pos + 12].try_into().unwrap()) as usize;
    }
    rl.captura_ligar(false);
    rl.avancar_todas(2_000_000);
    assert_eq!(rl.captura_json()["quadros"].as_u64().unwrap(), n);
}

/// `rede_falha`: com 100% de perda no PC virtual, o DHCP dele não sai (os quadros aparecem como
/// "perdido"); tirando a falha, ele pega IP. Com latência, o IP chega, mas só depois do atraso.
#[test]
fn falha_de_rede_perde_e_atrasa_o_que_o_dispositivo_manda() {
    let mut lab = Laboratorio::novo("rede");
    let roteador = adicionar(&mut lab, "roteador-wifi");
    let pc = adicionar(&mut lab, "pc-virtual");
    ligar(&mut lab, &pc, &roteador);
    let falha = |lab: &mut Laboratorio, perda: f64, lat: f64| {
        aplicar(
            lab,
            Comando::RedeFalha {
                dispositivo: pc.clone(),
                perda_pct: Some(perda),
                latencia_ms: Some(lat),
                variacao_ms: Some(0.0),
                desligada: None,
            },
        )
        .unwrap();
    };
    falha(&mut lab, 100.0, 0.0);
    let rl = RedeLaboratorio::nova();
    rl.atualizar(&lab);
    let ip = |rl: &RedeLaboratorio| {
        rl.com_rede(&roteador, |r| r.estacao(IdEstacao(0)).ip())
            .flatten()
    };
    for _ in 0..400 {
        rl.avancar_todas(5_000);
    }
    assert_eq!(ip(&rl), None, "100% de perda: sem DHCP");
    assert!(eventos(&rl)
        .iter()
        .any(|e| e["resumo"].as_str().unwrap_or("").starts_with("(perdido)")));

    // Sem perda e com 300 ms de latência: o IP vem, mas não antes de 300 ms.
    falha(&mut lab, 0.0, 300.0);
    rl.atualizar(&lab);
    let mut ms = 0;
    while ip(&rl).is_none() && ms < 20_000 {
        rl.avancar_todas(5_000);
        ms += 5;
    }
    assert!(ip(&rl).is_some(), "com só latência o DHCP fecha");
    assert!(ms >= 300, "veio em {ms} ms, antes do atraso");

    // Ligação caída: nada passa; voltando, o tráfego segue.
    let caida = |lab: &mut Laboratorio, sim: bool| {
        aplicar(
            lab,
            Comando::RedeFalha {
                dispositivo: pc.clone(),
                perda_pct: None,
                latencia_ms: None,
                variacao_ms: None,
                desligada: Some(sim),
            },
        )
        .unwrap();
    };
    falha(&mut lab, 0.0, 0.0);
    caida(&mut lab, true);
    rl.atualizar(&lab);
    let antes = eventos(&rl).len();
    rl.com_rede(&roteador, |r| {
        let o = r.estacao(IdEstacao(0)).ip().unwrap().octets();
        let _ = r
            .estacao(IdEstacao(0))
            .tcp_conectar(Ipv4Addr::new(o[0], o[1], o[2], 1), 80);
    });
    for _ in 0..100 {
        rl.avancar_todas(5_000);
    }
    assert_eq!(eventos(&rl).len(), antes, "ligação caída: nada passou");
    caida(&mut lab, false);
    rl.atualizar(&lab);
    assert!(lab.dispositivo(&pc).unwrap().rede.falha.is_none());
    for _ in 0..1000 {
        rl.avancar_todas(5_000);
    }
    assert!(
        eventos(&rl).len() > antes,
        "religada, a retransmissão do TCP passa"
    );

    // Falha zerada some do arquivo.
    falha(&mut lab, 0.0, 0.0);
    assert!(lab.dispositivo(&pc).unwrap().rede.falha.is_none());
    // Validação: fora da faixa e dispositivo que não é de rede.
    assert!(aplicar(
        &mut lab,
        Comando::RedeFalha {
            dispositivo: pc.clone(),
            perda_pct: Some(150.0),
            latencia_ms: None,
            variacao_ms: None,
            desligada: None,
        }
    )
    .is_err());
    assert!(aplicar(
        &mut lab,
        Comando::RedeFalha {
            dispositivo: roteador.clone(),
            perda_pct: Some(10.0),
            latencia_ms: None,
            variacao_ms: None,
            desligada: None,
        }
    )
    .is_err());
}
