//! Testes do importador do Wokwi com diagramas escritos para o projeto (sem projetos de
//! terceiros).

use laboratorio::circuito::verificar;
use laboratorio::{aplicar, Comando, Laboratorio};
use serde_json::json;
use std::path::Path;

fn pasta_exemplo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/wokwi/led-d2")
}

fn importar_texto(lab: &mut Laboratorio, txt: &str) -> Result<importar::Relatorio, String> {
    let fonte = importar::ler("wokwi", None, Some(txt))?;
    importar::importar(lab, fonte)
}

#[test]
fn led_e_resistor_soltos_no_d2_com_gnd1_e_cores() {
    let diagrama = json!({
        "version": 1, "author": "teste", "editor": "wokwi",
        "parts": [
            { "type": "wokwi-esp32-devkit-v1", "id": "esp", "top": 0, "left": 0, "attrs": {} },
            { "type": "wokwi-led", "id": "led1", "top": 0, "left": 100, "attrs": { "color": "green" } },
            { "type": "wokwi-resistor", "id": "r1", "top": 0, "left": 150, "attrs": { "value": "1k" } }
        ],
        "connections": [
            [ "esp:D2", "r1:1", "blue", [ "h10" ] ],
            [ "r1:2", "led1:A", "", [] ],
            [ "led1:C", "esp:GND.1", "black", [ "v20", "*", "h5" ] ]
        ]
    })
    .to_string();
    let mut lab = Laboratorio::novo("t");
    let r = importar_texto(&mut lab, &diagrama).unwrap();
    assert_eq!(r.dispositivo, "esp32-1");
    assert_eq!(r.fios, 3);
    assert!(r.nao_importadas.is_empty(), "{r:?}");

    let led = lab.pecas.iter().find(|p| p.tipo == "led").unwrap();
    assert_eq!(led.propriedades["cor"], "verde");
    let res = lab.pecas.iter().find(|p| p.tipo == "resistor").unwrap();
    assert_eq!(res.propriedades["ohms"], 1000);

    let f = &lab.fios;
    assert_eq!(f[0].de, "placa:GPIO2");
    assert_eq!(f[0].para, "resistor-1:1");
    assert_eq!(f[0].cor, "azul");
    assert_eq!(f[1].para, "led-1:A");
    // GND.1 do Wokwi = GND da nossa placa; C (cátodo) = K.
    assert_eq!(f[2].de, "led-1:K");
    assert_eq!(f[2].para, "placa:GND");
    assert_eq!(f[2].cor, "preto");

    let avisos = verificar(&lab, Some("esp32-1"));
    assert!(
        !avisos.iter().any(|a| a.mensagem.contains("sem resistor")),
        "{avisos:?}"
    );
}

#[test]
fn pasta_do_projeto_com_protoboard_encaixe_e_peca_desconhecida() {
    let mut lab = Laboratorio::novo("t");
    // Já existe um ESP32: a importação adiciona outro, não substitui.
    aplicar(
        &mut lab,
        serde_json::from_value::<Comando>(
            json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"}),
        )
        .unwrap(),
    )
    .unwrap();

    let fonte = importar::ler("auto", Some(&pasta_exemplo()), None).unwrap();
    let r = importar::importar(&mut lab, fonte).unwrap();
    assert_eq!(r.dispositivo, "esp32-2");
    assert_eq!(lab.dispositivos.len(), 2);
    assert_eq!(lab.dispositivo("esp32-2").unwrap().nome, "led-d2");

    // Peça sem equivalente: listada, não descartada em silêncio.
    assert_eq!(r.nao_importadas, vec!["pir1 (wokwi-pir-motion-sensor)"]);
    assert!(r.mensagem().contains("pir1"), "{}", r.mensagem());
    assert!(
        r.avisos.iter().any(|a| a.contains("ligações de pir1")),
        "{:?}",
        r.avisos
    );
    assert!(
        r.avisos.iter().any(|a| a.contains("$serialMonitor")),
        "{:?}",
        r.avisos
    );

    // $bb → encaixe nos furos.
    assert_eq!(r.encaixes, 4);
    let led = lab.pecas.iter().find(|p| p.tipo == "led").unwrap();
    assert_eq!(led.encaixe["A"], "c12");
    assert_eq!(led.encaixe["K"], "c13");
    let res = lab.pecas.iter().find(|p| p.tipo == "resistor").unwrap();
    assert_eq!(res.encaixe["2"], "d17");
    assert_eq!(res.rotacao, 90);
    assert_eq!(res.propriedades["ohms"], 330);

    let fios: Vec<_> = lab
        .fios
        .iter()
        .filter(|f| f.dispositivo == "esp32-2")
        .map(|f| (f.de.as_str(), f.para.as_str(), f.cor.as_str()))
        .collect();
    assert!(
        fios.contains(&("placa:GPIO2", "protoboard:a12", "verde")),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("placa:GND", "protoboard:t-1", "preto")),
        "{fios:?}"
    );
    // Marrom do Wokwi = cor automática (trilha negativa → preto).
    assert!(
        fios.contains(&("protoboard:t-17", "protoboard:a17", "preto")),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("botao-1:1", "placa:GPIO4", "amarelo")),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("botao-1:2", "placa:GND2", "preto")),
        "{fios:?}"
    );
    assert_eq!(r.fios, 5);

    // Código e bibliotecas da pasta: lidos e informados.
    assert_eq!(r.codigo.len(), 1);
    assert_eq!(r.codigo[0].arquivo, "sketch.ino");
    assert_eq!(
        r.bibliotecas,
        vec!["Adafruit SSD1306", "DHT sensor library"]
    );

    let avisos = verificar(&lab, Some("esp32-2"));
    assert!(
        !avisos.iter().any(|a| a.mensagem.contains("sem resistor")),
        "{avisos:?}"
    );
}

#[test]
fn diagram_json_direto_tambem_le_a_pasta() {
    let fonte = importar::ler("wokwi", Some(&pasta_exemplo().join("diagram.json")), None).unwrap();
    match fonte {
        importar::Fonte::Wokwi { codigo, .. } => assert_eq!(codigo.len(), 1),
        _ => panic!("esperava Wokwi"),
    }
}

#[test]
fn protoboard_grande_e_deslocada_e_modulo_ldr_vira_ldr_mais_resistor() {
    let diagrama = json!({
        "version": 1,
        "parts": [
            { "type": "board-esp32-devkit-c-v4", "id": "esp", "attrs": {} },
            { "type": "wokwi-breadboard", "id": "bb1", "attrs": {} },
            { "type": "wokwi-led", "id": "led1", "attrs": { "color": "purple" } },
            { "type": "wokwi-photoresistor-sensor", "id": "ldr1", "attrs": { "lux": "120" } },
            { "type": "wokwi-relay-module", "id": "rel1", "attrs": {} }
        ],
        "connections": [
            [ "led1:A", "bb1:40t.e", "", [ "$bb" ] ],
            [ "led1:C", "bb1:41t.e", "", [ "$bb" ] ],
            [ "esp:5V", "bb1:tp.50", "red", [] ],
            [ "esp:2", "bb1:40t.a", "#00ff00", [] ],
            [ "esp:CLK", "bb1:45t.a", "white", [] ],
            [ "ldr1:VCC", "esp:3V3", "red", [] ],
            [ "ldr1:AO", "esp:34", "green", [] ],
            [ "ldr1:GND", "esp:GND.3", "black", [] ],
            [ "ldr1:DO", "esp:D13", "gray", [] ],
            [ "rel1:IN", "esp:D26", "orange", [] ],
            [ "rel1:COM", "esp:VIN", "red", [] ]
        ]
    })
    .to_string();
    let mut lab = Laboratorio::novo("t");
    let r = importar_texto(&mut lab, &diagrama).unwrap();
    let led = lab.pecas.iter().find(|p| p.tipo == "led").unwrap();
    // Colunas 40–45 viram 1–6.
    assert_eq!(led.encaixe["A"], "e1");
    assert_eq!(led.encaixe["K"], "e2");
    assert_eq!(led.propriedades["cor"], "vermelho");
    let tem = |trecho: &str| r.avisos.iter().any(|a| a.contains(trecho));
    assert!(tem("colunas 40–45 viraram 1–6"), "{:?}", r.avisos);
    assert!(tem("board-esp32-devkit-c-v4"), "{:?}", r.avisos);
    assert!(tem("não tem o pino 'CLK'"), "{:?}", r.avisos);
    assert!(tem("saída digital"), "{:?}", r.avisos);
    assert!(tem("contatos do relé"), "{:?}", r.avisos);
    assert!(tem("cor 'purple'"), "{:?}", r.avisos);

    // Módulo LDR = LDR + resistor 10 kΩ com AO no meio.
    let ldr = lab.pecas.iter().find(|p| p.tipo == "ldr").unwrap();
    assert_eq!(ldr.propriedades["lux"], 120);
    let ids = &r
        .pecas
        .iter()
        .find(|p| p.origem.starts_with("ldr1"))
        .unwrap()
        .ids;
    assert_eq!(ids.len(), 2);
    let fios: Vec<_> = lab
        .fios
        .iter()
        .map(|f| (f.de.as_str(), f.para.as_str(), f.cor.as_str()))
        .collect();
    assert!(
        fios.iter()
            .any(|(a, b, _)| *a == "ldr-1:2" && *b == "resistor-1:1"),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("ldr-1:2", "placa:GPIO34", "verde")),
        "{fios:?}"
    );
    assert!(
        fios.iter()
            .any(|(a, b, _)| *a == "resistor-1:2" && *b == "placa:GND"),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("placa:VIN", "protoboard:t+30", "vermelho")),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("placa:GPIO2", "protoboard:a1", "verde")),
        "{fios:?}"
    );
    assert!(
        fios.contains(&("rele-1:IN", "placa:GPIO26", "laranja")),
        "{fios:?}"
    );
}

#[test]
fn erro_nao_muda_o_laboratorio() {
    let mut lab = Laboratorio::novo("t");
    let antes = lab.clone();
    assert!(importar_texto(&mut lab, "{ isto não é json").is_err());
    assert!(importar_texto(&mut lab, r#"{"version":1}"#)
        .unwrap_err()
        .contains("parts"));
    assert_eq!(lab, antes);
    assert!(importar::ler("auto", None, Some("texto qualquer")).is_err());
    assert!(importar::ler("kicad", None, Some("{}")).is_err());
    assert!(importar::ler("auto", None, None).is_err());
}
