//! Testes de integração da rede virtual: tudo pelo switch, com pilhas TCP/IP de verdade.

use rede::dns::{self, TIPO_A};
use rede::http::ServidorHttp;
use rede::mqtt::{cliente, Broker};
use rede::ponte::PortaExterna;
use rede::quadro::{mac_texto, quadro_udp, Eth, BROADCAST};
use rede::{
    Alcance, ConfigRede, Destino80211, ErroRede, Modo, Protocolo, Rede, TipoPorta,
    MAX_REMETENTES_UDP,
};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PASSO_US: u64 = 5_000;

/// Anda a simulação de 5 em 5 ms (com 1 ms de tempo real, para as threads do PC) até a condição.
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

fn mac(n: u8) -> [u8; 6] {
    [0x24, 0x0a, 0xc4, 0, 0, n]
}

fn rede(modo: Modo) -> Rede {
    Rede::nova(ConfigRede::padrao(modo))
}

#[test]
fn dhcp_entrega_ip_de_verdade() {
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("pc-a", mac(1), TipoPorta::Cabo);
    let b = r.adicionar_estacao("pc-b", mac(2), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()
        && r.estacao(b).ip().is_some()));
    let (ia, ib) = (r.estacao(a).ip().unwrap(), r.estacao(b).ip().unwrap());
    // Do .15 em diante, como o laboratório/rede.rs, e cada um com o seu.
    assert_eq!(ia, Ipv4Addr::new(10, 0, 2, 15));
    assert_ne!(ia, ib);
    assert_eq!(r.estacao(a).roteador(), Some(Ipv4Addr::new(10, 0, 2, 2)));
    assert_eq!(r.estacao(a).dns(), Some(Ipv4Addr::new(10, 0, 2, 2)));
    assert_eq!(r.ip_de(&mac(1)), Some(ia));
    // O registro mostra a conversa DHCP inteira.
    let resumos: Vec<String> = r
        .eventos()
        .filter(|e| e.protocolo == Protocolo::Dhcp)
        .map(|e| e.resumo.clone())
        .collect();
    for esperado in ["DHCP Discover", "DHCP Offer", "DHCP Request", "DHCP Ack"] {
        assert!(
            resumos.iter().any(|x| x == esperado),
            "faltou {esperado}: {resumos:?}"
        );
    }
}

#[test]
fn reserva_de_ip_do_mapa_vale_no_dhcp() {
    let mut r = rede(Modo::Isolada);
    r.reservar_ip(mac(7), Ipv4Addr::new(10, 0, 2, 44));
    let a = r.adicionar_estacao("esp", mac(7), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    assert_eq!(r.estacao(a).ip(), Some(Ipv4Addr::new(10, 0, 2, 44)));
}

#[test]
fn dois_dispositivos_trocam_udp_pelo_switch() {
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("a", mac(1), TipoPorta::Cabo);
    let b = r.adicionar_estacao("b", mac(2), TipoPorta::Cabo);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()
        && r.estacao(b).ip().is_some()));
    let (ia, ib) = (r.estacao(a).ip().unwrap(), r.estacao(b).ip().unwrap());
    let sa = r.estacao(a).udp_abrir(5000);
    let sb = r.estacao(b).udp_abrir(7000);
    assert!(r.estacao(a).udp_enviar(sa, ib, 7000, b"ola do A"));
    let mut recebido = None;
    ate(&mut r, 1000, |r| {
        recebido = r.estacao(b).udp_receber(sb);
        recebido.is_some()
    });
    assert_eq!(recebido, Some((ia, 5000, b"ola do A".to_vec())));
    // E volta.
    assert!(r.estacao(b).udp_enviar(sb, ia, 5000, b"oi A"));
    let mut volta = None;
    ate(&mut r, 1000, |r| {
        volta = r.estacao(a).udp_receber(sa);
        volta.is_some()
    });
    assert_eq!(volta, Some((ib, 7000, b"oi A".to_vec())));
    // O registro tem o ARP e o UDP, com origem, destino e instante.
    let udp = r
        .eventos()
        .find(|e| e.protocolo == Protocolo::Udp && e.destino == format!("{ib}:7000"))
        .expect("evento UDP A->B");
    assert_eq!(udp.origem, format!("{ia}:5000"));
    assert_eq!(udp.mac_origem, mac_texto(&mac(1)));
    assert!(udp.instante_us > 0);
    assert!(r.eventos().any(|e| e.protocolo == Protocolo::Arp));
    // Instantes nunca andam para trás.
    let t: Vec<u64> = r.eventos().map(|e| e.instante_us).collect();
    assert!(t.windows(2).all(|w| w[0] <= w[1]));
}

/// Servidor HTTP do PC (de teste), numa thread: responde uma vez e fecha.
fn servidor_pc(corpo: &'static str) -> (u16, std::thread::JoinHandle<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = l.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut req = Vec::new();
        let mut b = [0u8; 512];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut b).unwrap();
            if n == 0 {
                break;
            }
            req.extend_from_slice(&b[..n]);
        }
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
            corpo.len()
        );
        s.write_all(resp.as_bytes()).unwrap();
        String::from_utf8_lossy(&req).into_owned()
    });
    (porta, h)
}

#[test]
fn nat_faz_http_get_de_verdade_para_servidor_local() {
    let (porta, servidor) = servidor_pc("resposta do PC de verdade");
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    // 10.0.2.2 é o PC (como no QEMU): o NAT liga ao 127.0.0.1 do PC.
    let gw = r.ip_roteador();
    let h = r.estacao(a).tcp_conectar(gw, porta).unwrap();
    assert!(ate(&mut r, 3000, |r| r.estacao(a).tcp_aberta(h)));
    r.estacao(a)
        .tcp_enviar(h, b"GET /sensor HTTP/1.1\r\nHost: pc\r\n\r\n");
    let mut resposta = Vec::new();
    ate(&mut r, 5000, |r| {
        resposta.extend(r.estacao(a).tcp_ler(h));
        resposta.ends_with(b"de verdade")
    });
    let texto = String::from_utf8_lossy(&resposta).into_owned();
    assert!(texto.starts_with("HTTP/1.1 200 OK"), "{texto}");
    assert!(texto.ends_with("resposta do PC de verdade"), "{texto}");
    // O servidor do PC viu a requisição que o dispositivo mandou.
    let req = servidor.join().unwrap();
    assert!(req.starts_with("GET /sensor HTTP/1.1"), "{req}");
    // E o modo Simulação enxerga o HTTP.
    assert!(r
        .eventos()
        .any(|e| e.protocolo == Protocolo::Http && e.resumo.starts_with("GET /sensor")));
    assert_eq!(r.estatisticas().tcp_fluxos, 1);
}

#[test]
fn isolada_nao_deixa_sair_nada() {
    let (porta, _servidor) = servidor_pc("nao devia chegar");
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let gw = r.ip_roteador();
    let h = r.estacao(a).tcp_conectar(gw, porta).unwrap();
    // O roteador responde RST: a conexão acaba sem nunca abrir.
    assert!(ate(&mut r, 3000, |r| r.estacao(a).tcp_encerrada(h)));
    assert_eq!(r.estatisticas().tcp_fluxos, 0);
    // Tira o servidor da espera para a thread de teste acabar.
    let _ = TcpStream::connect(("127.0.0.1", porta));
}

fn consulta_dns(r: &mut Rede, a: rede::IdEstacao, nome: &str) -> Vec<u8> {
    static PORTA: AtomicU16 = AtomicU16::new(5353);
    let s = r.estacao(a).udp_abrir(PORTA.fetch_add(1, Ordering::SeqCst));
    let dns_ip = r.ip_roteador();
    assert!(r
        .estacao(a)
        .udp_enviar(s, dns_ip, 53, &dns::montar_consulta(0x4242, nome, TIPO_A)));
    let mut resp = None;
    ate(r, 5000, |r| {
        resp = r.estacao(a).udp_receber(s);
        resp.is_some()
    });
    resp.expect("resposta DNS").2
}

#[test]
fn dns_resolve_nomes_locais_e_encaminha_o_resto_ao_pc() {
    let mut r = rede(Modo::Nat);
    r.registrar_nome("sensor.lab", Ipv4Addr::new(10, 0, 2, 77));
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let local = consulta_dns(&mut r, a, "sensor.lab");
    assert_eq!(
        dns::ips_da_resposta(&local),
        vec![Ipv4Addr::new(10, 0, 2, 77)]
    );
    // "localhost" vai ao resolvedor do PC e volta como 127.0.0.1.
    let fora = consulta_dns(&mut r, a, "localhost");
    assert!(dns::ips_da_resposta(&fora).contains(&Ipv4Addr::LOCALHOST));
    assert!(r
        .eventos()
        .any(|e| e.protocolo == Protocolo::Dns && e.resumo.contains("consulta localhost")));
}

#[test]
fn dns_isolado_nao_consulta_o_pc() {
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let resp = consulta_dns(&mut r, a, "localhost");
    assert_eq!(resp[3] & 0x0f, dns::RCODE_NXDOMAIN);
}

#[test]
fn publicada_leva_porta_do_pc_ao_dispositivo() {
    let mut r = rede(Modo::Nat);
    let servidor_mac = mac(50);
    r.adicionar_servidor_http(
        "painel",
        servidor_mac,
        Ipv4Addr::new(10, 0, 2, 50),
        ServidorHttp::novo().rota("/", "text/plain", b"pagina do dispositivo"),
    );
    // Porta 0: o sistema escolhe uma livre. Só no 127.0.0.1 (modo NAT).
    let (id, porta_pc) = r
        .publicar_tcp(servidor_mac, 80, 0, Alcance::Local)
        .expect("publica no loopback");
    assert_ne!(porta_pc, 0);
    assert_eq!(r.ip_de(&servidor_mac), Some(Ipv4Addr::new(10, 0, 2, 50)));

    let cliente = std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", porta_pc)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        resp
    });
    let mut feito = false;
    ate(&mut r, 8000, |_| {
        feito = cliente.is_finished();
        feito
    });
    assert!(feito, "o cliente do PC não terminou");
    let resp = cliente.join().unwrap();
    assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
    assert!(resp.ends_with("pagina do dispositivo"), "{resp}");
    assert!(r.estatisticas().publicadas_aceitas >= 1);
    assert!(r.despublicar(id));
}

#[test]
fn publicar_para_a_lan_exige_modo_publicada() {
    let mut r = rede(Modo::Nat);
    let erro = r.publicar_tcp(mac(1), 80, 0, Alcance::Lan).unwrap_err();
    assert!(matches!(erro, ErroRede::ModoNaoPermite(_)));
    r.definir_modo(Modo::Isolada);
    assert!(r.publicar_tcp(mac(1), 80, 0, Alcance::Local).is_err());
    assert!(r.publicar_udp(mac(1), 80, 0, Alcance::Local).is_err());
}

#[test]
fn sair_de_publicada_fecha_as_portas_da_lan() {
    let mut r = rede(Modo::Publicada);
    // Só confere a regra de modo e o fechamento; não abre 0.0.0.0 aqui (alerta do firewall).
    r.definir_modo(Modo::Nat);
    assert!(r.publicar_tcp(mac(1), 80, 0, Alcance::Lan).is_err());
    let (_, p) = r.publicar_tcp(mac(1), 80, 0, Alcance::Local).unwrap();
    assert_ne!(p, 0);
    r.definir_modo(Modo::Isolada);
    // Isolada fecha tudo: a porta volta a ficar livre para outro.
    assert!(TcpListener::bind(("127.0.0.1", p)).is_ok());
}

#[test]
#[ignore = "abre 0.0.0.0 (todas as interfaces): o Windows mostra o alerta do firewall"]
fn publicada_aceita_a_lan_pelo_ip_do_pc() {
    let mut r = rede(Modo::Publicada);
    r.adicionar_servidor_http(
        "painel",
        mac(50),
        Ipv4Addr::new(10, 0, 2, 50),
        ServidorHttp::novo().rota("/", "text/plain", b"lan"),
    );
    let (_, porta) = r.publicar_tcp(mac(50), 80, 0, Alcance::Lan).unwrap();
    let ip = Rede::ip_da_lan().expect("PC com IP na LAN");
    let c = std::thread::spawn(move || {
        let mut s = TcpStream::connect((ip, porta)).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut o = String::new();
        let _ = s.read_to_string(&mut o);
        o
    });
    ate(&mut r, 8000, |_| c.is_finished());
    assert!(c.join().unwrap().ends_with("lan"));
}

#[test]
fn publica_udp_do_pc_para_o_dispositivo_e_volta() {
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let s = r.estacao(a).udp_abrir(9000);
    let (_, porta_pc) = r.publicar_udp(mac(1), 9000, 0, Alcance::Local).unwrap();
    let pc = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    pc.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    pc.send_to(b"do pc", ("127.0.0.1", porta_pc)).unwrap();
    let mut chegou = None;
    ate(&mut r, 3000, |r| {
        chegou = r.estacao(a).udp_receber(s);
        chegou.is_some()
    });
    let (de_ip, de_porta, dados) = chegou.expect("o dispositivo recebeu");
    assert_eq!(dados, b"do pc");
    assert_eq!(de_ip, r.ip_roteador());
    // O dispositivo responde ao remetente que viu; o PC recebe.
    assert!(r.estacao(a).udp_enviar(s, de_ip, de_porta, b"do esp"));
    let mut resposta = None;
    ate(&mut r, 3000, |r| {
        r.avancar(r.agora_us() + 1000);
        let mut b = [0u8; 64];
        if let Ok((n, _)) = pc.recv_from(&mut b) {
            resposta = Some(b[..n].to_vec());
        }
        resposta.is_some()
    });
    assert_eq!(resposta.as_deref(), Some(&b"do esp"[..]));
}

#[test]
fn espnow_entrega_quadro_entre_macs_e_registra() {
    let mut r = rede(Modo::Isolada);
    let (pa, pb) = (
        r.conectar(mac(1), TipoPorta::Wifi),
        r.conectar(mac(2), TipoPorta::Wifi),
    );
    let _ = (pa, pb);
    assert!(r.espnow_enviar(&mac(1), &mac(2), b"x", 10).is_err()); // sem peer
    r.espnow_adicionar_peer(&mac(1), mac(2)).unwrap();
    let e = r
        .espnow_enviar(&mac(1), &mac(2), b"liga o led", 1234)
        .unwrap();
    assert_eq!(e.entregue_a, vec![mac(2)]);
    let m = r.espnow_receber(&mac(2)).unwrap();
    assert_eq!(
        (m.origem, m.dados.as_slice(), m.instante_us),
        (mac(1), &b"liga o led"[..], 1234)
    );
    let ev = r
        .eventos()
        .find(|e| e.protocolo == Protocolo::EspNow)
        .unwrap();
    assert_eq!(ev.mac_origem, mac_texto(&mac(1)));
    assert_eq!(ev.mac_destino, mac_texto(&mac(2)));
    assert_eq!(ev.instante_us, 1234);
}

#[test]
fn espnow_pelo_quadro_80211_do_radio() {
    let mut r = rede(Modo::Isolada);
    let pa = r.conectar(mac(1), TipoPorta::Wifi);
    let _pb = r.conectar(mac(2), TipoPorta::Wifi);
    let q = rede::espnow::quadro_80211(&mac(1), &BROADCAST, b"ola todos", 1);
    assert_eq!(r.enviar_80211(pa, &q, 50), Destino80211::EspNow);
    assert_eq!(r.espnow_receber(&mac(2)).unwrap().dados, b"ola todos");
    // Gerência (beacon) é do AP do chip: aqui é ignorada.
    assert_eq!(r.enviar_80211(pa, &[0x80; 40], 60), Destino80211::Ignorado);
}

#[test]
fn quadros_80211_de_dados_viram_ethernet_e_voltam() {
    let mut r = rede(Modo::Isolada);
    let pw = r.conectar(mac(1), TipoPorta::Wifi);
    let b = r.adicionar_estacao("b", mac(2), TipoPorta::Cabo);
    assert!(ate(&mut r, 3000, |r| r.estacao(b).ip().is_some()));
    let ib = r.estacao(b).ip().unwrap();
    let sb = r.estacao(b).udp_abrir(7000);
    // O dispositivo Wi-Fi (sem pilha própria aqui) manda um UDP em 802.11 ToDS para B.
    let eth = quadro_udp(
        &mac(2),
        &mac(1),
        Ipv4Addr::new(10, 0, 2, 99),
        ib,
        1111,
        7000,
        b"via wifi",
    );
    let w = rede::wifi::eth_para_dados_to_ds(&eth, &r.mac_roteador(), 1).unwrap();
    assert_eq!(r.enviar_80211(pw, &w, r.agora_us()), Destino80211::Dados);
    let mut got = None;
    ate(&mut r, 1000, |r| {
        got = r.estacao(b).udp_receber(sb);
        got.is_some()
    });
    assert_eq!(got.unwrap().2, b"via wifi");
    // B responde por broadcast de UDP; o rádio recebe 802.11 FromDS.
    let porta_b = r.porta_da_estacao(b);
    let resp = quadro_udp(
        &BROADCAST,
        &mac(2),
        ib,
        Ipv4Addr::BROADCAST,
        7000,
        1111,
        b"oi",
    );
    r.enviar(porta_b, &resp, r.agora_us());
    let w = r.receber_80211(pw).expect("quadro 802.11 para o rádio");
    assert_eq!(w[0], 0x08);
    assert_eq!(w[1] & 3, 2); // FromDS
    let volta = rede::wifi::dados_from_ds_para_eth(&w).unwrap();
    assert_eq!(Eth::ler(&volta).unwrap().origem, mac(2));
    // Porta de cabo não fala 802.11.
    let pc = r.conectar(mac(9), TipoPorta::Cabo);
    assert_eq!(r.enviar_80211(pc, &w, 0), Destino80211::Ignorado);
}

#[test]
fn http_virtual_responde_a_um_pc_virtual() {
    let mut r = rede(Modo::Isolada);
    let id = r.adicionar_servidor_http(
        "api",
        mac(60),
        Ipv4Addr::new(10, 0, 2, 60),
        ServidorHttp::novo().rota("/hora", "text/plain", b"12:00"),
    );
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let h = r
        .estacao(a)
        .tcp_conectar(Ipv4Addr::new(10, 0, 2, 60), 80)
        .unwrap();
    assert!(ate(&mut r, 3000, |r| r.estacao(a).tcp_aberta(h)));
    r.estacao(a)
        .tcp_enviar(h, b"GET /hora HTTP/1.1\r\nHost: api\r\n\r\n");
    let mut resp = Vec::new();
    ate(&mut r, 3000, |r| {
        resp.extend(r.estacao(a).tcp_ler(h));
        resp.ends_with(b"12:00")
    });
    assert!(String::from_utf8_lossy(&resp).starts_with("HTTP/1.1 200 OK"));
    let reqs = r.app::<ServidorHttp>(id).unwrap().requisicoes.clone();
    assert_eq!(reqs[0].caminho, "/hora");
    // Nome registrado no DNS do roteador.
    let dns_resp = consulta_dns(&mut r, a, "api");
    assert_eq!(
        dns::ips_da_resposta(&dns_resp),
        vec![Ipv4Addr::new(10, 0, 2, 60)]
    );
}

#[test]
fn mqtt_virtual_leva_publicacao_de_um_dispositivo_a_outro() {
    let mut r = rede(Modo::Isolada);
    let broker = r.adicionar_broker_mqtt("mqtt", mac(61), Ipv4Addr::new(10, 0, 2, 61));
    let (a, b) = (
        r.adicionar_estacao("sensor", mac(1), TipoPorta::Wifi),
        r.adicionar_estacao("painel", mac(2), TipoPorta::Wifi),
    );
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()
        && r.estacao(b).ip().is_some()));
    let ip_broker = Ipv4Addr::new(10, 0, 2, 61);
    let (ha, hb) = (
        r.estacao(a).tcp_conectar(ip_broker, 1883).unwrap(),
        r.estacao(b).tcp_conectar(ip_broker, 1883).unwrap(),
    );
    assert!(ate(&mut r, 3000, |r| r.estacao(a).tcp_aberta(ha)
        && r.estacao(b).tcp_aberta(hb)));
    r.estacao(a)
        .tcp_enviar(ha, &cliente::connect("sensor", None));
    r.estacao(b)
        .tcp_enviar(hb, &cliente::connect("painel", None));
    let mut conack = (Vec::new(), Vec::new());
    assert!(ate(&mut r, 3000, |r| {
        conack.0.extend(r.estacao(a).tcp_ler(ha));
        conack.1.extend(r.estacao(b).tcp_ler(hb));
        !conack.0.is_empty() && !conack.1.is_empty()
    }));
    assert_eq!(conack.0, vec![0x20, 2, 0, 0]);
    r.estacao(b)
        .tcp_enviar(hb, &cliente::subscribe(1, "casa/+/temp"));
    let mut suback = Vec::new();
    assert!(ate(&mut r, 3000, |r| {
        suback.extend(r.estacao(b).tcp_ler(hb));
        !suback.is_empty()
    }));
    assert_eq!(cliente::ler_pacotes(&suback)[0].0, 9);
    r.estacao(a)
        .tcp_enviar(ha, &cliente::publish_qos0("casa/sala/temp", b"23.5", false));
    let mut recebido = Vec::new();
    assert!(ate(&mut r, 3000, |r| {
        recebido.extend(r.estacao(b).tcp_ler(hb));
        !recebido.is_empty()
    }));
    let (tipo, _, corpo) = &cliente::ler_pacotes(&recebido)[0];
    assert_eq!(*tipo, 3);
    assert!(corpo.ends_with(b"23.5"));
    assert!(String::from_utf8_lossy(corpo).contains("casa/sala/temp"));
    // O modo Simulação mostra o MQTT passo a passo.
    let mqtt: Vec<String> = r
        .eventos()
        .filter(|e| e.protocolo == Protocolo::Mqtt)
        .map(|e| e.resumo.clone())
        .collect();
    for esperado in [
        "CONNECT",
        "CONNACK",
        "SUBSCRIBE",
        "SUBACK",
        "PUBLISH casa/sala/temp",
    ] {
        assert!(
            mqtt.iter().any(|x| x == esperado),
            "faltou {esperado}: {mqtt:?}"
        );
    }
    assert_eq!(r.app::<Broker>(broker).unwrap().publicacoes.len(), 1);
    assert_eq!(
        r.app::<Broker>(broker).unwrap().clientes_conectados().len(),
        2
    );
}

#[derive(Clone, Default)]
struct PlacaFalsa {
    enviados: Arc<Mutex<Vec<Vec<u8>>>>,
    chegando: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl PortaExterna for PlacaFalsa {
    fn enviar(&mut self, q: &[u8]) -> std::io::Result<()> {
        self.enviados.lock().unwrap().push(q.to_vec());
        Ok(())
    }
    fn receber(&mut self) -> Option<Vec<u8>> {
        let mut c = self.chegando.lock().unwrap();
        (!c.is_empty()).then(|| c.remove(0))
    }
}

#[test]
fn ponte_leva_so_o_dispositivo_ligado_a_ela() {
    let mut r = rede(Modo::Nat);
    let placa = PlacaFalsa::default();
    let (pa, pb) = (
        r.conectar(mac(1), TipoPorta::Cabo),
        r.conectar(mac(2), TipoPorta::Cabo),
    );
    assert!(r.ligar_na_ponte(pa, true).is_err()); // sem placa anexada
    r.anexar_ponte(Box::new(placa.clone()));
    r.ligar_na_ponte(pa, true).unwrap();

    // O que o dispositivo da ponte manda vai para a "LAN" e não passa pelo switch virtual.
    let q = quadro_udp(
        &BROADCAST,
        &mac(1),
        Ipv4Addr::new(192, 168, 0, 57),
        Ipv4Addr::BROADCAST,
        1,
        2,
        b"lan",
    );
    r.enviar(pa, &q, 1);
    r.avancar(2);
    assert_eq!(placa.enviados.lock().unwrap().len(), 1);
    assert!(r.receber(pb).is_none());

    // Quadro da LAN para o MAC dele chega; para outro MAC não; eco do próprio MAC é ignorado.
    let da_lan = quadro_udp(
        &mac(1),
        &[0xaa; 6],
        Ipv4Addr::new(192, 168, 0, 1),
        Ipv4Addr::new(192, 168, 0, 57),
        9,
        9,
        b"oi",
    );
    let para_outro = quadro_udp(
        &mac(77),
        &[0xaa; 6],
        Ipv4Addr::new(192, 168, 0, 1),
        Ipv4Addr::new(192, 168, 0, 58),
        9,
        9,
        b"x",
    );
    let eco = quadro_udp(
        &mac(1),
        &mac(1),
        Ipv4Addr::new(192, 168, 0, 57),
        Ipv4Addr::new(192, 168, 0, 57),
        9,
        9,
        b"eco",
    );
    placa
        .chegando
        .lock()
        .unwrap()
        .extend([da_lan.clone(), para_outro, eco]);
    r.avancar(3);
    assert_eq!(r.receber(pa), Some(da_lan));
    assert!(r.receber(pa).is_none());

    // Voltando ao switch virtual, o tráfego dele volta a circular lá dentro.
    r.ligar_na_ponte(pa, false).unwrap();
    r.enviar(pa, &q, 4);
    assert!(r.receber(pb).is_some());
}

#[test]
fn derrubar_a_porta_corta_o_trafego() {
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("a", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let porta = r.porta_da_estacao(a);
    r.ligar_porta(porta, false);
    let s = r.estacao(a).udp_abrir(1000);
    let gw = r.ip_roteador();
    r.estacao(a).udp_enviar(s, gw, 9999, b"x");
    let antes = r.eventos().count();
    r.avancar(r.agora_us() + 10_000);
    assert_eq!(r.eventos().count(), antes);
}

#[test]
fn eventos_saem_em_json_para_o_modo_simulacao() {
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("a", mac(1), TipoPorta::Wifi);
    ate(&mut r, 3000, |r| r.estacao(a).ip().is_some());
    let eventos = r.retirar_eventos();
    assert!(!eventos.is_empty());
    assert_eq!(r.eventos().count(), 0);
    let json = serde_json::to_value(&eventos[0]).unwrap();
    for campo in ["instante_us", "protocolo", "origem", "destino", "resumo"] {
        assert!(json.get(campo).is_some(), "falta {campo}");
    }
    assert_eq!(json["protocolo"], "dhcp");
}

#[test]
fn nat_leva_volume_nos_dois_sentidos_com_conexoes_simultaneas() {
    // Servidor de eco do PC: atende duas conexões ao mesmo tempo.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = l.local_addr().unwrap().port();
    let eco = std::thread::spawn(move || {
        let mut hs = Vec::new();
        for _ in 0..2 {
            let (mut s, _) = l.accept().unwrap();
            hs.push(std::thread::spawn(move || {
                let mut b = [0u8; 4096];
                loop {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if s.write_all(&b[..n]).is_err() {
                                break;
                            }
                        }
                    }
                }
            }));
        }
        for h in hs {
            let _ = h.join();
        }
    });
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let gw = r.ip_roteador();
    let hs = [
        r.estacao(a).tcp_conectar(gw, porta).unwrap(),
        r.estacao(a).tcp_conectar(gw, porta).unwrap(),
    ];
    assert!(ate(&mut r, 3000, |r| hs
        .iter()
        .all(|h| r.estacao(a).tcp_aberta(*h))));
    const TOTAL: usize = 150_000;
    let dados: Vec<u8> = (0..TOTAL).map(|i| (i % 251) as u8).collect();
    let mut enviado = [0usize; 2];
    let mut recebido: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    let ok = ate(&mut r, 30_000, |r| {
        for i in 0..2 {
            if enviado[i] < TOTAL {
                enviado[i] += r.estacao(a).tcp_enviar(hs[i], &dados[enviado[i]..]);
            }
            recebido[i].extend(r.estacao(a).tcp_ler(hs[i]));
        }
        recebido.iter().all(|v| v.len() >= TOTAL)
    });
    assert!(
        ok,
        "enviado {enviado:?}, recebido {} e {}",
        recebido[0].len(),
        recebido[1].len()
    );
    assert!(recebido.iter().all(|v| *v == dados));
    for h in hs {
        r.estacao(a).tcp_fechar(h);
    }
    ate(&mut r, 5000, |_| eco.is_finished());
    assert!(eco.is_finished());
    assert_eq!(r.estatisticas().tcp_fluxos, 2);
}

#[test]
fn simulacao_segura_o_pacote_do_filtro_ate_o_passo() {
    let mut r = rede(Modo::Isolada);
    let a = r.adicionar_estacao("a", mac(1), TipoPorta::Cabo);
    let b = r.adicionar_estacao("b", mac(2), TipoPorta::Cabo);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()
        && r.estacao(b).ip().is_some()));
    let ib = r.estacao(b).ip().unwrap();
    let sa = r.estacao(a).udp_abrir(5000);
    let sb = r.estacao(b).udp_abrir(7000);
    // ARP antes, fora da simulação, para o UDP sair na hora.
    assert!(r.estacao(a).udp_enviar(sa, ib, 7000, b"aquece"));
    assert!(ate(&mut r, 1000, |r| r
        .estacao(b)
        .udp_receber(sb)
        .is_some()));

    // Simulação só de UDP: o ARP passaria direto; o UDP fica retido.
    r.simulacao_ligar(Some(vec![Protocolo::Udp]));
    assert!(r.simulacao_ativa());
    assert!(r.estacao(a).udp_enviar(sa, ib, 7000, b"segura"));
    ate(&mut r, 200, |r| r.simulacao_retidos() > 0);
    assert_eq!(r.simulacao_retidos(), 1);
    let retido = &r.simulacao().retidos()[0];
    assert_eq!(retido.evento.protocolo, Protocolo::Udp);
    assert_eq!(retido.estado, rede::EstadoEvento::Retido);
    // Sem passo, nada chega, por mais que o tempo ande.
    assert!(!ate(&mut r, 300, |r| r
        .estacao(b)
        .udp_receber(sb)
        .is_some()));
    // Um passo entrega.
    let ev = r.simulacao_passo().expect("um pacote retido");
    assert_eq!(ev.estado, rede::EstadoEvento::Entregue);
    assert_eq!(ev.evento.destino, format!("{ib}:7000"));
    assert!(ate(&mut r, 100, |r| r.estacao(b).udp_receber(sb).is_some()));
    assert!(r.simulacao_passo().is_none());
    assert_eq!(r.simulacao().entregues().len(), 1);

    // Desligar entrega o que estava retido.
    assert!(r.estacao(a).udp_enviar(sa, ib, 7000, b"fim"));
    ate(&mut r, 200, |r| r.simulacao_retidos() > 0);
    assert_eq!(r.simulacao_desligar(), 1);
    assert!(!r.simulacao_ativa());
    assert!(ate(&mut r, 100, |r| r.estacao(b).udp_receber(sb).is_some()));
    assert_eq!(rede::protocolo_de_nome("ESP-NOW"), Some(Protocolo::EspNow));
    assert_eq!(rede::protocolo_de_nome("nada"), None);
}

#[test]
fn roteador_nao_responde_arp_pelo_ip_de_um_vizinho() {
    // A pilha do roteador aceita qualquer IP (NAT); sem o filtro ela respondia ARP pelo IP do
    // vizinho e roubava o tráfego entre dispositivos (achado ligando o ESP32 de verdade).
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("a", mac(1), TipoPorta::Wifi);
    let b = r.adicionar_estacao("b", mac(2), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()
        && r.estacao(b).ip().is_some()));
    let ib = r.estacao(b).ip().unwrap();
    let sa = r.estacao(a).udp_abrir(5000);
    let sb = r.estacao(b).udp_abrir(7000);
    assert!(r.estacao(a).udp_enviar(sa, ib, 7000, b"oi"));
    assert!(ate(&mut r, 1000, |r| r
        .estacao(b)
        .udp_receber(sb)
        .is_some()));
    let roteador = mac_texto(&r.mac_roteador());
    let respostas_do_roteador = r
        .eventos()
        .filter(|e| e.protocolo == Protocolo::Arp && e.mac_origem == roteador)
        .filter(|e| e.resumo.starts_with(&format!("{ib} ")))
        .count();
    assert_eq!(respostas_do_roteador, 0);
}

/// Manda um UDP cru do dispositivo (porta de cabo) para `destino:porta_pc` e diz se o socket do
/// PC em `127.0.0.1:porta_pc` recebeu.
fn udp_cru_chega_ao_pc(cfg: ConfigRede, destino: Option<Ipv4Addr>, bloquear: bool) -> bool {
    let pc = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    pc.set_nonblocking(true).unwrap();
    let porta_pc = pc.local_addr().unwrap().port();
    let mut cfg = cfg;
    if bloquear {
        cfg.portas_pc_bloqueadas.push(porta_pc);
    }
    let mut r = Rede::nova(cfg);
    let destino = destino.unwrap_or_else(|| r.ip_roteador());
    let porta = r.conectar(mac(5), TipoPorta::Cabo);
    let q = quadro_udp(
        &r.mac_roteador(),
        &mac(5),
        Ipv4Addr::new(10, 0, 2, 50),
        destino,
        4000,
        porta_pc,
        b"firmware",
    );
    let t = r.agora_us() + PASSO_US;
    r.enviar(porta, &q, t);
    let mut b = [0u8; 64];
    ate(&mut r, 300, |_| pc.recv_from(&mut b).is_ok())
}

/// Auditoria de segurança (EMU-SA-01): o loopback do PC só é alcançado pelo IP do roteador, com
/// `pc_acessivel`, e nunca nas portas bloqueadas (a API do emulador).
#[test]
fn loopback_do_pc_so_pelo_roteador_e_fora_das_portas_bloqueadas() {
    let nat = ConfigRede::padrao(Modo::Nat);
    // Controle: 10.0.2.2:porta chega ao 127.0.0.1:porta do PC.
    assert!(udp_cru_chega_ao_pc(nat.clone(), None, false));
    // A porta bloqueada não chega.
    assert!(!udp_cru_chega_ao_pc(nat.clone(), None, true));
    // 127.0.0.1 direto do dispositivo não é atalho para o loopback do PC.
    assert!(!udp_cru_chega_ao_pc(
        nat.clone(),
        Some(Ipv4Addr::LOCALHOST),
        false
    ));
    // Com o PC inacessível, nem pelo roteador nem pelo 127.0.0.1.
    let mut fechado = nat;
    fechado.pc_acessivel = false;
    assert!(!udp_cru_chega_ao_pc(fechado.clone(), None, false));
    assert!(!udp_cru_chega_ao_pc(
        fechado,
        Some(Ipv4Addr::LOCALHOST),
        false
    ));
}

/// Auditoria de segurança (EMU-SA-03): uma porta UDP publicada guarda no máximo
/// `MAX_REMETENTES_UDP` remetentes; um remetente novo além disso é ignorado (o mapa não cresce
/// sem fim com origens forjadas da LAN). Quem já está no mapa continua chegando.
#[test]
fn udp_publicado_limita_remetentes_distintos() {
    let mut r = rede(Modo::Nat);
    let a = r.adicionar_estacao("esp", mac(1), TipoPorta::Wifi);
    assert!(ate(&mut r, 3000, |r| r.estacao(a).ip().is_some()));
    let s = r.estacao(a).udp_abrir(9000);
    let (_, porta_pc) = r.publicar_udp(mac(1), 9000, 0, Alcance::Local).unwrap();
    let mut recebidos = 0usize;
    let contar = |r: &mut Rede| {
        let t = r.agora_us() + PASSO_US;
        r.avancar(t);
        let mut n = 0;
        while r.estacao(a).udp_receber(s).is_some() {
            n += 1;
        }
        n
    };
    // Todos os sockets ficam abertos até o fim: no Linux, um socket fechado libera a porta e o
    // próximo bind pode reusá-la, o que faria o 257º envio sair de um remetente já conhecido.
    let mut abertos = Vec::with_capacity(MAX_REMETENTES_UDP + 1);
    for _ in 0..MAX_REMETENTES_UDP + 1 {
        let pc = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        pc.send_to(b"x", ("127.0.0.1", porta_pc)).unwrap();
        recebidos += contar(&mut r);
        abertos.push(pc);
    }
    let primeiro = abertos.first();
    for _ in 0..40 {
        recebidos += contar(&mut r);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(recebidos, MAX_REMETENTES_UDP);
    // Um remetente que já estava no mapa segue funcionando.
    primeiro
        .unwrap()
        .send_to(b"y", ("127.0.0.1", porta_pc))
        .unwrap();
    for _ in 0..40 {
        recebidos += contar(&mut r);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(recebidos, MAX_REMETENTES_UDP + 1);
}

/// Auditoria run-2 (EMU-SA-09): a fila de quadros atrasados tem teto, e atraso/variação
/// absurdos (de um laboratório de arquivo) não estouram a conta nem prendem quadros para sempre.
#[test]
fn fila_de_atrasados_tem_teto() {
    let mut r = rede(Modo::Isolada);
    let p = r.conectar(mac(1), TipoPorta::Wifi);
    r.definir_falha(
        p,
        Some(rede::Falha {
            perda: 0.0,
            atraso_us: u64::MAX / 2,
            variacao_us: u64::MAX,
        }),
    );
    let mut q = vec![0xff; 6];
    q.extend_from_slice(&mac(1));
    q.extend_from_slice(&[0x08, 0x00]);
    q.extend_from_slice(&[0u8; 46]);
    for t in 0..10_000u64 {
        r.enviar(p, &q, t);
    }
    assert!(
        r.atrasados_pendentes() <= rede::ATRASADOS_MAX,
        "{} quadros retidos",
        r.atrasados_pendentes()
    );
    // com o teto de 10 s por parcela, tudo sai em até 20 s
    r.avancar(21_000_000);
    assert_eq!(r.atrasados_pendentes(), 0);
}
