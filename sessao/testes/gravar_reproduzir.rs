//! Gravar uma sessão (comandos do laboratório e da execução, entradas e eventos com instante
//! emulado) e reproduzir com o mesmo estado final.

mod comum;

use comum::fabrica_pisca;
use laboratorio::Laboratorio;
use nucleo::Instante;
use serde_json::{json, Value};
use sessao::gravacao::valores_iguais;
use sessao::{reproduzir, Ensaio, Evento, FabricaArquivos, Gravacao};

fn ok<F: sessao::Fabrica>(e: &mut Ensaio<F>, v: Value) -> Value {
    e.comando(v.clone())
        .unwrap_or_else(|err| panic!("{v}: {err}"))
        .dados
}

/// Monta, por comandos, um LED com resistor no GPIO2 e um botão no GPIO4; grava o firmware,
/// mexe na serial e no botão em instantes diferentes.
fn sessao_de_exemplo() -> Gravacao {
    let mut e = Ensaio::novo(
        Laboratorio::novo("sessão de teste"),
        fabrica_pisca(2, 1.0, "Olá!"),
    );
    ok(
        &mut e,
        json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"}),
    );
    for t in ["resistor", "led"] {
        ok(
            &mut e,
            json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":t}),
        );
    }
    for (de, para) in [
        ("placa:GPIO2", "resistor-1:1"),
        ("resistor-1:2", "led-1:A"),
        ("led-1:K", "placa:GND"),
    ] {
        ok(
            &mut e,
            json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":de,"para":para}),
        );
    }
    ok(
        &mut e,
        json!({"acao":"firmware_carregar","dispositivo":"esp32-1","nome":"pisca"}),
    );
    e.avancar(0.7);
    ok(
        &mut e,
        json!({"acao":"serial_escrever","dispositivo":"esp32-1","texto":"oi"}),
    );
    // comando recusado também fica gravado (e tem de ser recusado igual na reprodução)
    assert!(e
        .comando(
            json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GPIO99","para":"led-1:A"})
        )
        .is_err());
    // peça nova com o firmware rodando: a bancada refaz a netlist
    e.avancar_ate(Instante::de_ms(1_250));
    ok(
        &mut e,
        json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"botao"}),
    );
    ok(
        &mut e,
        json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GPIO4","para":"botao-1:1"}),
    );
    ok(
        &mut e,
        json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"botao-1:2","para":"placa:GND"}),
    );
    ok(
        &mut e,
        json!({"acao":"peca_ajustar","peca":"botao-1","propriedade":"pressionado","valor":true}),
    );
    ok(
        &mut e,
        json!({"acao":"executar","dispositivo":"esp32-1","por_segundos":0.3}),
    );
    ok(
        &mut e,
        json!({"acao":"pino_definir","dispositivo":"esp32-1","pino":"GPIO4","nivel":"solto"}),
    );
    ok(
        &mut e,
        json!({"acao":"serial_esperar","dispositivo":"esp32-1","texto":"ECO:OI","timeout":1}),
    );
    e.avancar_ate(Instante::de_ms(2_600));
    e.terminar()
}

#[test]
fn gravar_e_reproduzir_da_o_mesmo_estado_final() {
    let g = sessao_de_exemplo();

    // a gravação tem o que aconteceu, datado no relógio emulado
    assert_eq!(g.fim_ns, 2_600_000_000);
    assert!(g.entradas.len() >= 14, "{} entradas", g.entradas.len());
    assert_eq!(g.serial("esp32-1"), "Olá!\nECO:OI\n");
    let acende: Vec<u64> = g
        .eventos
        .iter()
        .filter_map(|e| match e {
            Evento::Peca {
                t_ns, peca, estado, ..
            } if peca == "led-1" && estado["aceso"] == json!(true) => Some(*t_ns),
            _ => None,
        })
        .collect();
    assert_eq!(
        acende,
        vec![500_000_000, 1_500_000_000, 2_500_000_000],
        "o LED acende a cada 1 s emulado"
    );
    assert!(g
        .eventos
        .iter()
        .any(|e| matches!(e, Evento::Resposta { ok: false, acao, .. } if acao == "fio_ligar")));
    assert!(g.eventos.iter().any(|e| matches!(
        e,
        Evento::Pino { pino, nivel: Some(0), .. } if pino == "GPIO4"
    )));
    assert_eq!(
        g.estado_final["bancadas"]["esp32-1"]["pecas"]["led-1"]["aceso"],
        json!(true)
    );

    // vai para arquivo e volta
    let caminho = std::env::temp_dir().join(format!(
        "emulador-sessao-teste-{}.sessao.json",
        std::process::id()
    ));
    g.salvar(&caminho).unwrap();
    let lida = Gravacao::abrir(&caminho).unwrap();
    let _ = std::fs::remove_file(&caminho);
    assert_eq!(lida.entradas, g.entradas);

    // reproduz: mesmos eventos, mesmo estado final
    let r = reproduzir(&lida, fabrica_pisca(2, 1.0, "Olá!"));
    assert!(r.igual(), "{:?}", r.divergencia);
    assert!(valores_iguais(&r.gravacao.estado_final, &g.estado_final));
    assert_eq!(r.gravacao.laboratorio_final, g.laboratorio_final);
    assert_eq!(r.gravacao.eventos.len(), g.eventos.len());
}

#[test]
fn reproducao_diferente_e_apontada() {
    let g = sessao_de_exemplo();

    // entrada trocada: a serial muda
    let mut trocada = g.clone();
    for en in &mut trocada.entradas {
        if en.comando["acao"] == "serial_escrever" {
            en.comando["texto"] = json!("tchau");
        }
    }
    let r = reproduzir(&trocada, fabrica_pisca(2, 1.0, "Olá!"));
    assert!(!r.igual());
    assert!(!r.estado_final_igual);
    let d = r.divergencia.unwrap();
    assert!(d.contains("evento #"), "{d}");

    // firmware diferente na reprodução: o LED pisca em outro ritmo
    let r = reproduzir(&g, fabrica_pisca(2, 2.0, "Olá!"));
    assert!(!r.eventos_iguais);
}

#[test]
fn comando_invalido_e_comandos_de_arquivo_ficam_como_resposta_recusada() {
    let mut e = Ensaio::novo(Laboratorio::novo("t"), fabrica_pisca(2, 1.0, "x"));
    assert!(e.comando(json!({"acao":"nao_existe"})).is_err());
    assert!(e
        .comando(json!({"acao":"laboratorio_salvar","caminho":"x.json"}))
        .is_err());
    assert!(e.comando(json!({"acao":"compilar","pasta":"x"})).is_err());
    assert!(e.comando(json!({"acao":"serial_ler"})).is_err());
    // desfazer volta o laboratório
    ok(
        &mut e,
        json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
    );
    ok(&mut e, json!({"acao":"desfazer"}));
    assert!(e.laboratorio().dispositivos.is_empty());
    let g = e.terminar();
    let recusas = g
        .eventos
        .iter()
        .filter(|e| matches!(e, Evento::Resposta { ok: false, .. }))
        .count();
    assert_eq!(recusas, 4);
    assert!(reproduzir(&g, fabrica_pisca(2, 1.0, "x")).igual());
}

// ---------------------------------------------------------------------- firmware de verdade

/// Intel HEX de um programa AVR em palavras de 16 bits.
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

/// Pisca PB5 (D13 do Uno) com meio período de ~1,3 ms.
const PISCA_PB5: [u16; 16] = [
    0xE008, 0xBF0E, 0xEF0F, 0xBF0D, // pilha
    0x9A25, // sbi DDRB,5
    0x9A2D, // loop: sbi PORTB,5
    0xD003, // rcall espera
    0x982D, // cbi PORTB,5
    0xD001, // rcall espera
    0xCFFB, // rjmp loop
    0xE080, 0xE194, 0x5081, 0x4090, 0xF7E9, 0x9508, // espera
];

#[test]
fn firmware_avr_de_verdade_grava_e_reproduz_igual() {
    let mut e = Ensaio::com_passo(Laboratorio::novo("uno"), FabricaArquivos, 100_000);
    ok(
        &mut e,
        json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"}),
    );
    let disp = e.laboratorio().dispositivos[0].id.clone();
    for t in ["resistor", "led"] {
        ok(
            &mut e,
            json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":t}),
        );
    }
    for (de, para) in [
        ("placa:D13", "resistor-1:1"),
        ("resistor-1:2", "led-1:A"),
        ("led-1:K", "placa:GND"),
    ] {
        ok(
            &mut e,
            json!({"acao":"fio_ligar","dispositivo":disp,"de":de,"para":para}),
        );
    }
    let b64 = execucao::base64::codificar(hex(&PISCA_PB5).as_bytes());
    ok(
        &mut e,
        json!({"acao":"firmware_carregar","base64":b64,"nome":"pisca.hex"}),
    );
    e.avancar(0.02);
    let g = e.terminar();
    let mudancas = g
        .eventos
        .iter()
        .filter(|e| matches!(e, Evento::Peca { peca, .. } if peca == "led-1"))
        .count();
    assert!(mudancas >= 10, "o LED mudou {mudancas} vez(es)");

    let r = reproduzir(&Gravacao::de_json(&g.para_json()).unwrap(), FabricaArquivos);
    assert!(r.igual(), "{:?}", r.divergencia);
}
