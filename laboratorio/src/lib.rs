//! Modelo do laboratório do emulador-microcontrolador: dispositivos (Mapa), peças e fios
//! (Bancada), rede virtual e verificação elétrica. Sem E/S: quem guarda arquivo, histórico e
//! interface é o crate `servidor`.

pub mod catalogo;
pub mod circuito;
pub mod comandos;
pub mod modelo;
pub mod rede;

pub use comandos::{aplicar, estado_publico, Alvo, Comando, Foco, Resposta};
pub use modelo::*;

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cmd(v: serde_json::Value) -> Comando {
        serde_json::from_value(v).expect("comando válido")
    }

    fn lab_com_esp32() -> Laboratorio {
        let mut lab = Laboratorio::novo("teste");
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"})),
        )
        .unwrap();
        lab
    }

    #[test]
    fn dhcp_da_ip_ao_ligar_no_roteador() {
        let mut lab = lab_com_esp32();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":"esp32-1","b":"roteador-1"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":"esp32-2","b":"roteador-1"})),
        )
        .unwrap();
        assert_eq!(
            lab.dispositivo("roteador-1").unwrap().rede.ip.as_deref(),
            Some("10.0.2.2")
        );
        assert_eq!(
            lab.dispositivo("esp32-1").unwrap().rede.ip.as_deref(),
            Some("10.0.2.15")
        );
        assert_eq!(
            lab.dispositivo("esp32-2").unwrap().rede.ip.as_deref(),
            Some("10.0.2.16")
        );
        assert_eq!(lab.links[0].meio, Meio::Wifi);
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_desconectar","id":"link-1"})),
        )
        .unwrap();
        assert_eq!(lab.dispositivo("esp32-1").unwrap().rede.ip, None);
        assert_eq!(
            lab.dispositivo("esp32-2").unwrap().rede.ip.as_deref(),
            Some("10.0.2.16")
        );
    }

    #[test]
    fn segundo_roteador_tem_outra_sub_rede_e_switch_e_transparente() {
        let mut lab = lab_com_esp32();
        for t in ["roteador-wifi", "roteador-wifi", "switch"] {
            aplicar(
                &mut lab,
                cmd(json!({"acao":"dispositivo_adicionar","tipo":t})),
            )
            .unwrap();
        }
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":"switch-1","b":"roteador-2"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":"esp32-1","b":"switch-1"})),
        )
        .unwrap();
        assert_eq!(
            lab.dispositivo("esp32-1").unwrap().rede.ip.as_deref(),
            Some("10.0.3.15")
        );
    }

    #[test]
    fn led_sem_resistor_e_led_com_resistor() {
        let mut lab = lab_com_esp32();
        aplicar(&mut lab, cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"led","encaixe":{"A":"e10","K":"e11"}}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:D2","para":"protoboard:a10"}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GND","para":"protoboard:a11"}))).unwrap();
        let avisos = circuito::verificar(&lab, Some("esp32-1"));
        assert!(
            avisos.iter().any(|a| a.mensagem.contains("sem resistor")),
            "{avisos:?}"
        );
        assert_eq!(lab.fios[0].de, "placa:GPIO2");
        assert_eq!(lab.fios[1].cor, "preto");

        // corrige: cátodo vai para o resistor, resistor para o GND
        aplicar(&mut lab, cmd(json!({"acao":"fio_remover","id":"fio-2"}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"resistor","encaixe":{"1":"c11","2":"c15"}}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GND","para":"protoboard:a15"}))).unwrap();
        let avisos = circuito::verificar(&lab, Some("esp32-1"));
        assert!(
            !avisos.iter().any(|a| a.mensagem.contains("sem resistor")),
            "{avisos:?}"
        );
        assert!(
            !avisos.iter().any(|a| a.mensagem.contains("solto")),
            "{avisos:?}"
        );
    }

    #[test]
    fn avisos_de_curto_so_entrada_e_mesma_coluna() {
        let mut lab = lab_com_esp32();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:3V3","para":"placa:GND2"}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"led","encaixe":{"A":"a5","K":"b5"}}))).unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:D34","para":"led-1:A"}))).unwrap();
        let m: Vec<_> = circuito::verificar(&lab, Some("esp32-1"))
            .into_iter()
            .map(|a| a.mensagem)
            .collect();
        assert!(m.iter().any(|x| x.contains("Curto-circuito")), "{m:?}");
        assert!(m.iter().any(|x| x.contains("só de entrada")), "{m:?}");
        assert!(m.iter().any(|x| x.contains("em curto")), "{m:?}");
    }

    #[test]
    fn validacao_de_pontos() {
        let mut lab = lab_com_esp32();
        let e = aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:GPIO99","para":"protoboard:a1"}))).unwrap_err();
        assert!(e.contains("não tem o pino"));
        let e = aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:D2","para":"protoboard:k1"}))).unwrap_err();
        assert!(e.contains("não existe"));
        let e = aplicar(&mut lab, cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"led","encaixe":{"X":"a1"}}))).unwrap_err();
        assert!(e.contains("não tem o pino"));
    }

    #[test]
    fn furos_e_trilhas_da_protoboard() {
        use catalogo::Furo;
        assert_eq!(
            Furo::ler("b-23"),
            Some(Furo::Trilha {
                lado: 'b',
                sinal: '-',
                coluna: 23
            })
        );
        assert_eq!(
            Furo::ler("b23"),
            Some(Furo::Terminal {
                linha: 'b',
                coluna: 23
            })
        );
        assert_eq!(
            Furo::ler("T+1"),
            Some(Furo::Trilha {
                lado: 't',
                sinal: '+',
                coluna: 1
            })
        );
        assert_eq!(Furo::ler("a-1"), None);
        assert_eq!(Furo::ler("j31"), None);
        assert_eq!(Furo::ler("e5").unwrap().no(), Furo::ler("a5").unwrap().no());
        assert_ne!(Furo::ler("e5").unwrap().no(), Furo::ler("f5").unwrap().no());
        assert_eq!(
            Furo::ler("t-1").unwrap().no(),
            Furo::ler("t-30").unwrap().no()
        );
    }

    #[test]
    fn clonar_copia_pecas_fios_e_links() {
        let mut lab = lab_com_esp32();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":"esp32-1","b":"roteador-1"})),
        )
        .unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"led"})),
        )
        .unwrap();
        aplicar(&mut lab, cmd(json!({"acao":"fio_ligar","dispositivo":"esp32-1","de":"placa:D2","para":"led-1:A"}))).unwrap();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_clonar","id":"esp32-1","quantidade":3})),
        )
        .unwrap();
        assert_eq!(lab.dispositivos.len(), 5);
        assert_eq!(lab.pecas.len(), 4);
        let f = lab
            .fios
            .iter()
            .find(|f| f.dispositivo == "esp32-2")
            .unwrap();
        assert_eq!(f.para, "led-2:A");
        let ips: Vec<_> = lab
            .dispositivos
            .iter()
            .filter_map(|d| d.rede.ip.clone())
            .collect();
        assert_eq!(ips.len(), 5); // roteador + 4 ESP32
        let mut unicos = ips.clone();
        unicos.sort();
        unicos.dedup();
        assert_eq!(unicos.len(), ips.len(), "IPs repetidos: {ips:?}");
    }

    #[test]
    fn json_do_laboratorio_ida_e_volta() {
        let mut lab = lab_com_esp32();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"peca_adicionar","dispositivo":"esp32-1","tipo":"dht22"})),
        )
        .unwrap();
        let txt = serde_json::to_string_pretty(&lab).unwrap();
        let volta: Laboratorio = serde_json::from_str(&txt).unwrap();
        assert_eq!(volta, lab);
    }

    #[test]
    fn uno_e_pico_tem_bancada_com_os_proprios_pinos() {
        let mut lab = Laboratorio::novo("t");
        for t in ["arduino-uno", "raspberry-pi-pico"] {
            aplicar(
                &mut lab,
                cmd(json!({"acao":"dispositivo_adicionar","tipo":t})),
            )
            .unwrap();
        }
        let (uno, pico) = (
            lab.dispositivos[0].id.clone(),
            lab.dispositivos[1].id.clone(),
        );
        for (d, de, esperado) in [
            (&uno, "placa:13", "placa:D13"),
            (&uno, "placa:PB5", "placa:D13"),
            (&uno, "placa:A0", "placa:A0"),
            (&uno, "placa:GND", "placa:GND"),
            (&pico, "placa:LED", "placa:GP25"),
            (&pico, "placa:GPIO5", "placa:GP5"),
            (&pico, "placa:3V3", "placa:3V3"),
        ] {
            let r = aplicar(
                &mut lab,
                cmd(json!({"acao":"fio_ligar","dispositivo":d,"de":de,"para":"protoboard:a1"})),
            )
            .unwrap_or_else(|e| panic!("{d} {de}: {e}"));
            assert_eq!(r.dados["de"], esperado);
        }
        // pino que a placa não tem
        for (d, p) in [
            (&uno, "placa:D40"),
            (&uno, "placa:GPIO20"),
            (&pico, "placa:D13x"),
        ] {
            let e = aplicar(
                &mut lab,
                cmd(json!({"acao":"fio_ligar","dispositivo":d,"de":p,"para":"protoboard:b2"})),
            )
            .unwrap_err();
            assert!(e.contains("não tem o pino"), "{e}");
        }
        let cat = aplicar(&mut lab, cmd(json!({"acao":"catalogo"})))
            .unwrap()
            .dados;
        let placas = cat["placas"].as_array().expect("catálogo lista as placas");
        assert_eq!(placas.len(), catalogo::PLACAS.len());
        for d in ["esp32-devkit-v1", "arduino-uno", "raspberry-pi-pico"] {
            assert!(placas.iter().any(|p| p["dispositivo"] == d), "{d}");
        }
    }

    #[test]
    fn pecas_novas_tem_pinos_e_padroes() {
        let mut lab = Laboratorio::novo("t");
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"arduino-uno"})),
        )
        .unwrap();
        let d = lab.dispositivos[0].id.clone();
        for t in [
            "ntc",
            "lcd1602-i2c",
            "lcd2004-i2c",
            "neopixel",
            "mpu6050",
            "sdcard",
            "rele",
        ] {
            aplicar(
                &mut lab,
                cmd(json!({"acao":"peca_adicionar","dispositivo":d,"tipo":t})),
            )
            .unwrap_or_else(|e| panic!("{t}: {e}"));
        }
        let lcd = lab.pecas.iter().find(|p| p.tipo == "lcd1602-i2c").unwrap();
        assert_eq!(lcd.propriedades["endereco"], "0x27");
        let rele = catalogo::tipo_peca("rele").unwrap();
        assert_eq!(rele.pinos, &["VCC", "GND", "IN", "NC", "COM", "NO"]);
    }

    #[test]
    fn led_do_uno_sem_resistor_avisa_e_5v_no_pico_avisa() {
        let mut lab = Laboratorio::novo("t");
        for t in ["arduino-uno", "raspberry-pi-pico"] {
            aplicar(
                &mut lab,
                cmd(json!({"acao":"dispositivo_adicionar","tipo":t})),
            )
            .unwrap();
        }
        let (uno, pico) = (
            lab.dispositivos[0].id.clone(),
            lab.dispositivos[1].id.clone(),
        );
        aplicar(
            &mut lab,
            cmd(json!({"acao":"peca_adicionar","dispositivo":uno,"tipo":"led"})),
        )
        .unwrap();
        let led = lab.pecas[0].id.clone();
        for (de, para) in [
            ("placa:D13".to_string(), format!("{led}:A")),
            (format!("{led}:K"), "placa:GND".to_string()),
        ] {
            aplicar(
                &mut lab,
                cmd(json!({"acao":"fio_ligar","dispositivo":uno,"de":de,"para":para})),
            )
            .unwrap();
        }
        let avisos = circuito::verificar(&lab, Some(&uno));
        assert!(
            avisos.iter().any(|a| a.mensagem.contains("sem resistor")),
            "{avisos:?}"
        );
        // o Pico não tem os avisos do ESP32 (strapping, ADC2)
        aplicar(
            &mut lab,
            cmd(
                json!({"acao":"fio_ligar","dispositivo":pico,"de":"placa:GP12","para":"placa:GND"}),
            ),
        )
        .unwrap();
        let avisos = circuito::verificar(&lab, Some(&pico));
        assert!(
            !avisos
                .iter()
                .any(|a| a.mensagem.contains("strapping") || a.mensagem.contains("ADC2")),
            "{avisos:?}"
        );
    }

    #[test]
    fn rede_wifi_vai_para_o_roteador_e_valida() {
        let mut lab = Laboratorio::novo("t");
        let sem = aplicar(
            &mut lab,
            Comando::RedeWifi {
                roteador: None,
                ssid: Some("casa".into()),
                senha: None,
            },
        );
        assert!(sem.unwrap_err().contains("não há roteador"));
        let r = aplicar(
            &mut lab,
            Comando::DispositivoAdicionar {
                tipo: "roteador-wifi".into(),
                nome: None,
                x: None,
                y: None,
            },
        )
        .unwrap();
        let rid = r.dados["id"].as_str().unwrap().to_string();
        let wifi = |ssid: Option<&str>, senha: Option<&str>| Comando::RedeWifi {
            roteador: None,
            ssid: ssid.map(str::to_string),
            senha: senha.map(str::to_string),
        };
        let r = aplicar(&mut lab, wifi(Some("casa"), Some("senha-boa-123"))).unwrap();
        assert!(r.mudou);
        assert_eq!(r.dados["wpa2"], true);
        let w = lab.dispositivo(&rid).unwrap().rede.wifi.clone().unwrap();
        assert_eq!(
            (w.ssid.as_str(), w.senha.as_str()),
            ("casa", "senha-boa-123")
        );
        // só o SSID: a senha fica
        aplicar(&mut lab, wifi(Some("casa2"), None)).unwrap();
        assert_eq!(
            lab.dispositivo(&rid)
                .unwrap()
                .rede
                .wifi
                .as_ref()
                .unwrap()
                .senha,
            "senha-boa-123"
        );
        // senha curta e vírgula são recusadas sem mudar nada
        assert!(aplicar(&mut lab, wifi(None, Some("123"))).is_err());
        assert!(aplicar(&mut lab, wifi(Some("a,b"), None)).is_err());
        assert_eq!(
            lab.dispositivo(&rid)
                .unwrap()
                .rede
                .wifi
                .as_ref()
                .unwrap()
                .ssid,
            "casa2"
        );
        // de volta ao padrão: some do arquivo
        aplicar(&mut lab, wifi(Some("laboratorio"), Some(""))).unwrap();
        assert!(lab.dispositivo(&rid).unwrap().rede.wifi.is_none());
        let txt = serde_json::to_string(&lab).unwrap();
        assert!(!txt.contains("\"wifi\""));
    }

    #[test]
    fn codigo_do_editor_vai_no_arquivo_e_vazio_apaga() {
        let mut lab = lab_com_esp32();
        aplicar(
            &mut lab,
            cmd(json!({"acao":"codigo_definir","dispositivo":"esp32-1","codigo":"void setup(){}"})),
        )
        .unwrap();
        let txt = serde_json::to_string(&lab).unwrap();
        let de_volta: Laboratorio = serde_json::from_str(&txt).unwrap();
        assert_eq!(
            de_volta.dispositivo("esp32-1").unwrap().codigo.as_deref(),
            Some("void setup(){}")
        );
        aplicar(
            &mut lab,
            cmd(json!({"acao":"codigo_definir","dispositivo":"esp32-1","codigo":""})),
        )
        .unwrap();
        assert!(lab.dispositivo("esp32-1").unwrap().codigo.is_none());
        // sem código, o campo nem aparece no arquivo (laboratórios antigos continuam iguais)
        assert!(!serde_json::to_string(&lab).unwrap().contains("codigo"));
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"})),
        )
        .unwrap();
        let e = aplicar(
            &mut lab,
            cmd(json!({"acao":"codigo_definir","dispositivo":"roteador-1","codigo":"x"})),
        )
        .unwrap_err();
        assert!(e.contains("não é um microcontrolador"), "{e}");
    }
}
