//! Testes de ponta a ponta dos importadores e exportadores, com arquivos escritos para o
//! projeto em `testes/` (nenhum projeto de terceiros).

use importar::{exportar, importar, ler};
use laboratorio::Laboratorio;
use std::path::{Path, PathBuf};

fn teste(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testes")
        .join(rel)
}

fn importar_arquivo(
    formato: &str,
    rel: &str,
    lab: &mut Laboratorio,
) -> Result<importar::Relatorio, String> {
    let fonte = ler(formato, Some(&teste(rel)), None)?;
    importar(lab, fonte)
}

#[test]
fn fritzing_fzz_de_verdade_traz_pecas_encaixes_e_fios() {
    let mut lab = Laboratorio::novo("t");
    let r = importar_arquivo("auto", "fritzing/led-resistor-esp32.fzz", &mut lab).unwrap();
    assert_eq!(r.formato, "Fritzing");
    assert_eq!(r.dispositivo, "esp32-1");
    assert_eq!(r.pecas.len(), 2, "{r:?}");
    assert_eq!(r.encaixes, 4);
    assert_eq!(r.fios, 3);
    // O .fzp de dentro do .fzz dá o nome dos pinos do ESP32 (connector7 = IO2).
    assert!(
        lab.fios.iter().any(|f| f.de == "placa:GPIO2"),
        "{:?}",
        lab.fios
    );
    assert_eq!(
        lab.dispositivo("esp32-1").unwrap().nome,
        "led-resistor-esp32"
    );
}

#[test]
fn fritzing_fz_solto_sem_fzp_avisa_pino_sem_nome() {
    let mut lab = Laboratorio::novo("t");
    let r = importar_arquivo("fritzing", "fritzing/led-resistor-esp32.fz", &mut lab).unwrap();
    assert!(
        r.avisos.iter().any(|a| a.contains("connector7")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn simulide_sim1() {
    let mut lab = Laboratorio::novo("t");
    let r = importar_arquivo("auto", "simulide/led-resistor.sim1", &mut lab).unwrap();
    assert_eq!(r.formato, "SimulIDE");
    assert_eq!(r.pecas.len(), 2);
    // LED → resistor, LED → GND e o D13 do Arduino (agora um arduino-uno) → resistor
    assert_eq!(r.fios, 3);
    assert_eq!(lab.dispositivo(&r.dispositivo).unwrap().tipo, "arduino-uno");
}

#[test]
fn arduino_pasta_do_sketch_com_aba_e_sketch_yaml() {
    let mut lab = Laboratorio::novo("t");
    let r = importar_arquivo("auto", "arduino/pisca", &mut lab).unwrap();
    assert_eq!(r.formato, "Arduino IDE");
    let arquivos: Vec<_> = r.codigo.iter().map(|c| c.arquivo.as_str()).collect();
    assert_eq!(arquivos, ["apoio.h", "pisca.ino"]);
    assert!(
        r.placa.as_deref().unwrap().contains("esp32doit-devkit-v1"),
        "{:?}",
        r.placa
    );
    assert!(
        r.bibliotecas.iter().any(|b| b.contains("DHT.h")),
        "{:?}",
        r.bibliotecas
    );
    // Sketch não descreve circuito: ESP32 vazio.
    assert!(lab.pecas.is_empty() && lab.fios.is_empty());
    assert_eq!(lab.dispositivos.len(), 1);
    // Pelo caminho do .ino também.
    let mut lab2 = Laboratorio::novo("t");
    let r2 = importar_arquivo("arduino", "arduino/pisca/pisca.ino", &mut lab2).unwrap();
    assert_eq!(r2.codigo.len(), 2);
}

#[test]
fn platformio_pasta_e_platformio_ini() {
    for rel in ["platformio/medidor", "platformio/medidor/platformio.ini"] {
        let mut lab = Laboratorio::novo("t");
        let r = importar_arquivo("auto", rel, &mut lab).unwrap();
        assert_eq!(r.formato, "PlatformIO", "{rel}");
        assert_eq!(r.framework.as_deref(), Some("arduino"));
        assert_eq!(r.placa.as_deref(), Some("esp32dev (ESP32)"));
        assert_eq!(
            r.bibliotecas,
            vec!["knolleary/PubSubClient@^2.8", "adafruit/Adafruit SSD1306"]
        );
        let arquivos: Vec<_> = r.codigo.iter().map(|c| c.arquivo.as_str()).collect();
        assert_eq!(arquivos, ["src/main.cpp", "include/config.h"], "{rel}");
    }
}

#[test]
fn velxio_e_formato_desconhecido_dao_erro_claro() {
    let e = ler("velxio", Some(&teste("wokwi/led-d2")), None).unwrap_err();
    assert!(e.contains("Velxio"), "{e}");
    assert!(ler("xyz", None, Some("{}")).is_err());
    assert!(ler("auto", Some(&teste("fritzing")), None).is_err());
    // Arquivo estranho
    assert!(ler("auto", Some(&teste("arduino/pisca/apoio.h")), None).is_err());
}

#[test]
fn ida_e_volta_do_wokwi_a_partir_da_pasta_de_teste() {
    let mut a = Laboratorio::novo("t");
    importar_arquivo("wokwi", "wokwi/led-d2", &mut a).unwrap();
    let ex = exportar::exportar(&a, "wokwi", None).unwrap();
    assert_eq!(ex.extensao, "json");

    let mut b = Laboratorio::novo("t");
    let fonte = ler("wokwi", None, Some(&ex.conteudo)).unwrap();
    importar(&mut b, fonte).unwrap();

    let resumo = |l: &Laboratorio| {
        let mut p: Vec<_> = l
            .pecas
            .iter()
            .map(|p| {
                (
                    p.tipo.clone(),
                    format!("{:?}", p.encaixe),
                    format!("{:?}", p.propriedades),
                )
            })
            .collect();
        p.sort();
        let mut f: Vec<_> = l
            .fios
            .iter()
            .map(|f| (f.de.clone(), f.para.clone(), f.cor.clone()))
            .collect();
        f.sort();
        (p, f)
    };
    assert_eq!(resumo(&a), resumo(&b));
}

#[test]
fn kicad_netlist_de_um_projeto_importado() {
    let mut lab = Laboratorio::novo("t");
    importar_arquivo("auto", "fritzing/led-resistor-esp32.fzz", &mut lab).unwrap();
    let ex = exportar::exportar(&lab, "kicad", Some("esp32-1")).unwrap();
    assert_eq!(ex.extensao, "net");
    assert!(ex.conteudo.starts_with("(export (version \"E\")"));
    assert!(ex.conteudo.contains("(nets"));
    // Parênteses balanceados.
    let abre = ex.conteudo.matches('(').count();
    let fecha = ex.conteudo.matches(')').count();
    assert_eq!(abre, fecha);
}
