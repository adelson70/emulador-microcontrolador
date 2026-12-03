//! As peças com protocolo (DHT22, SSD1306) respondendo a um chip de mentira que segue um roteiro
//! de pinos com tempo exato. Testa a bancada sem depender de firmware.

use execucao::{Bancada, EventoModo, McuLigado, ModoMcu};
use laboratorio::{aplicar, Comando, Laboratorio};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, PlacaInfo,
};
use serde_json::{json, Value};

/// Chip que só emite os eventos do roteiro e anota os níveis que a bancada lhe entrega.
struct Falso {
    t: Instante,
    roteiro: Vec<EventoModo>,
    pendentes: Vec<EventoModo>,
    modos: std::collections::HashMap<u16, ModoMcu>,
    /// (instante, pino, nível) a cada entrega da bancada; `None` = solto.
    entregas: Entregas,
    /// Quadros WS2812 "do RMT" entregues na primeira chamada.
    ws2812: Vec<(PinoId, Vec<[u8; 3]>)>,
    /// O que a UART1 "escreve" a cada leitura depois da primeira (que só liga).
    uart1: Vec<Vec<u8>>,
    uart1_ligada: bool,
}

type Entregas = std::rc::Rc<std::cell::RefCell<Vec<(u64, u16, Option<bool>)>>>;

impl Falso {
    fn novo(mut roteiro: Vec<EventoModo>) -> (Self, Entregas) {
        roteiro.sort_by_key(|e| e.t);
        roteiro.reverse();
        let entregas = Entregas::default();
        let f = Falso {
            t: Instante::ZERO,
            roteiro,
            pendentes: vec![],
            modos: Default::default(),
            entregas: entregas.clone(),
            ws2812: vec![],
            uart1: vec![],
            uart1_ligada: false,
        };
        (f, entregas)
    }
}

impl Microcontrolador for Falso {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "esp32",
            chip: "falso",
            placa: PlacaInfo {
                id: "falso",
                nome: "falso",
                flash_bytes: 0,
                psram_bytes: 0,
            },
            frequencia_hz: 1_000_000,
            nucleos: 1,
            uarts: 1,
        }
    }
    fn carregar(&mut self, _: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        Ok(FormatoFirmware::App)
    }
    fn reset(&mut self) {}
    fn agora(&self) -> Instante {
        self.t
    }
    fn executar_ate(&mut self, ate: Instante) -> Estado {
        while self.roteiro.last().is_some_and(|e| e.t <= ate) {
            let e = self.roteiro.pop().unwrap();
            self.modos.insert(e.pino.0, e.modo);
            self.pendentes.push(e);
        }
        self.t = self.t.max(ate);
        Estado::Rodando
    }
    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        match porta {
            1 if !self.uart1_ligada => {
                self.uart1_ligada = true;
                Ok(vec![])
            }
            1 => Ok(if self.uart1.is_empty() {
                vec![]
            } else {
                self.uart1.remove(0)
            }),
            0 => Ok(vec![]),
            n => Err(Erro::PortaInexistente(n)),
        }
    }
    fn uart_escrever(&mut self, _: u8, _: &[u8]) -> Result<(), Erro> {
        Ok(())
    }
    fn pino_ler(&self, _: PinoId) -> Option<Nivel> {
        None
    }
    fn pino_definir(&mut self, p: PinoId, n: Nivel) -> Result<(), Erro> {
        self.entregas
            .borrow_mut()
            .push((self.t.ns(), p.0, Some(n == Nivel::Alto)));
        Ok(())
    }
    fn pino_soltar(&mut self, p: PinoId) -> Result<(), Erro> {
        self.entregas.borrow_mut().push((self.t.ns(), p.0, None));
        Ok(())
    }
    fn observar_pinos(&mut self, _: bool) {}
    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        vec![]
    }
    fn analogico_definir(&mut self, _: PinoId, _: u32) -> Result<(), Erro> {
        Ok(())
    }
    fn analogico_ler(&self, _: PinoId) -> Option<u16> {
        None
    }
}

impl McuLigado for Falso {
    fn eventos_modo(&mut self) -> Vec<EventoModo> {
        std::mem::take(&mut self.pendentes)
    }
    fn modo_atual(&self, p: PinoId) -> ModoMcu {
        self.modos.get(&p.0).copied().unwrap_or(ModoMcu::Entrada)
    }
    fn vdd(&self) -> f64 {
        3.3
    }
    fn quadros_ws2812(&mut self) -> Vec<(PinoId, Vec<[u8; 3]>)> {
        std::mem::take(&mut self.ws2812)
    }
}

fn cmd(v: Value) -> Comando {
    serde_json::from_value(v).unwrap()
}

fn rodar(lab: &mut Laboratorio, v: Value) -> Value {
    aplicar(lab, cmd(v)).expect("comando aceito").dados
}

fn ev(t_us: u64, pino: u16, modo: ModoMcu) -> EventoModo {
    EventoModo {
        t: Instante(t_us * 1000),
        pino: PinoId(pino),
        modo,
    }
}

fn lab_com(peca: &str, ligacoes: &[(&str, &str)]) -> (Laboratorio, String, String) {
    let mut lab = Laboratorio::novo("t");
    rodar(
        &mut lab,
        json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"}),
    );
    let disp = lab.dispositivos[0].id.clone();
    rodar(
        &mut lab,
        json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":peca}),
    );
    let id = lab.pecas[0].id.clone();
    for (de, para) in ligacoes {
        let (de, para) = (de.replace("@", &id), para.replace("@", &id));
        rodar(
            &mut lab,
            json!({"acao":"fio_ligar","dispositivo":disp,"de":de,"para":para}),
        );
    }
    (lab, disp, id)
}

fn bancada(falso: Falso, lab: &Laboratorio, disp: &str) -> Bancada {
    Bancada::nova(Box::new(falso), lab, disp).expect("bancada")
}

/// Larguras (µs) dos pulsos altos entregues no pino, depois de `desde_us`.
fn pulsos_altos(entregas: &[(u64, u16, Option<bool>)], pino: u16, desde_us: u64) -> Vec<u64> {
    let mut v = vec![];
    let mut subiu: Option<u64> = None;
    for (t, p, n) in entregas {
        if *p != pino || *t < desde_us * 1000 {
            continue;
        }
        match (n, subiu) {
            (Some(true), None) => subiu = Some(*t),
            (Some(false), Some(s)) => {
                v.push((*t - s) / 1000);
                subiu = None;
            }
            _ => {}
        }
    }
    v
}

fn decodificar(pulsos: &[u64]) -> [u8; 5] {
    // antes da resposta há o pulso do pull-up (~30 µs); a resposta tem ~80 µs; depois vêm 40 bits
    let resposta = pulsos
        .iter()
        .position(|w| *w >= 76)
        .unwrap_or_else(|| panic!("sem pulso de resposta: {pulsos:?}"));
    let bits = &pulsos[resposta + 1..];
    assert!(bits.len() >= 40, "pulsos: {pulsos:?}");
    let mut q = [0u8; 5];
    for (i, w) in bits[..40].iter().enumerate() {
        q[i / 8] = (q[i / 8] << 1) | u8::from(*w > 48);
    }
    q
}

#[test]
fn dht22_responde_ao_chip_pelo_fio_de_dados() {
    let (lab, disp, id) = lab_com(
        "dht22",
        &[
            ("@:VCC", "placa:3V3"),
            ("@:GND", "placa:GND"),
            ("@:SDA", "placa:GPIO4"),
        ],
    );
    // o mestre puxa o fio por 2 ms e solta
    let roteiro = vec![
        ev(0, 4, ModoMcu::Entrada),
        ev(2_000, 4, ModoMcu::Saida(false)),
        ev(4_000, 4, ModoMcu::Entrada),
    ];
    let (falso, entregas) = Falso::novo(roteiro);
    let mut b = bancada(falso, &lab, &disp);
    b.peca_ajustar(&id, "temperatura", &json!(25.5)).unwrap();
    b.peca_ajustar(&id, "umidade", &json!(60.0)).unwrap();
    b.avancar_ate(Instante::de_ms(10));
    let estado = b.estado();
    assert_eq!(estado["pecas"][&id]["energizada"], json!(true));
    let q = decodificar(&pulsos_altos(&entregas.borrow(), 4, 4_000));
    assert_eq!(
        q[4],
        q[0].wrapping_add(q[1])
            .wrapping_add(q[2])
            .wrapping_add(q[3]),
        "soma {q:?}"
    );
    let umid = f64::from(u16::from_be_bytes([q[0], q[1]])) / 10.0;
    let temp = f64::from(u16::from_be_bytes([q[2], q[3]])) / 10.0;
    assert_eq!((umid, temp), (60.0, 25.5), "quadro {q:?}");
}

#[test]
fn dht22_sem_energia_nao_responde() {
    let (lab, disp, id) = lab_com("dht22", &[("@:GND", "placa:GND"), ("@:SDA", "placa:GPIO4")]);
    let roteiro = vec![
        ev(0, 4, ModoMcu::Entrada),
        ev(2_000, 4, ModoMcu::Saida(false)),
        ev(4_000, 4, ModoMcu::Entrada),
    ];
    let (falso, entregas) = Falso::novo(roteiro);
    let mut b = bancada(falso, &lab, &disp);
    b.avancar_ate(Instante::de_ms(10));
    assert_eq!(b.estado()["pecas"][&id]["energizada"], json!(false));
    assert!(pulsos_altos(&entregas.borrow(), 4, 4_000).len() < 2);
}

/// Bits de um byte de I2C (MSB primeiro) como eventos de SDA/SCL, com 10 µs por bit.
fn i2c_byte(t: &mut u64, byte: u8, saida: &mut Vec<EventoModo>) {
    const SDA: u16 = 21;
    const SCL: u16 = 22;
    let solto = |b: bool| {
        if b {
            ModoMcu::Entrada
        } else {
            ModoMcu::Saida(false)
        }
    };
    for i in (0..8).rev() {
        saida.push(ev(*t, SDA, solto(byte >> i & 1 == 1)));
        saida.push(ev(*t + 3, SCL, ModoMcu::Entrada));
        saida.push(ev(*t + 8, SCL, ModoMcu::Saida(false)));
        *t += 10;
    }
    // nono pulso: o escravo responde ACK
    saida.push(ev(*t, SDA, ModoMcu::Entrada));
    saida.push(ev(*t + 3, SCL, ModoMcu::Entrada));
    saida.push(ev(*t + 8, SCL, ModoMcu::Saida(false)));
    *t += 10;
}

fn i2c_transacao(t: &mut u64, bytes: &[u8], saida: &mut Vec<EventoModo>) {
    const SDA: u16 = 21;
    const SCL: u16 = 22;
    // START: SDA cai com SCL alto
    saida.push(ev(*t, SDA, ModoMcu::Saida(false)));
    saida.push(ev(*t + 4, SCL, ModoMcu::Saida(false)));
    *t += 10;
    for b in bytes {
        i2c_byte(t, *b, saida);
    }
    // STOP: SDA sobe com SCL alto
    saida.push(ev(*t, SDA, ModoMcu::Saida(false)));
    saida.push(ev(*t + 3, SCL, ModoMcu::Entrada));
    saida.push(ev(*t + 8, SDA, ModoMcu::Entrada));
    *t += 20;
}

#[test]
fn ssd1306_recebe_pixels_pelo_i2c_da_bancada() {
    let (lab, disp, id) = lab_com(
        "ssd1306",
        &[
            ("@:VCC", "placa:3V3"),
            ("@:GND", "placa:GND"),
            ("@:SDA", "placa:GPIO21"),
            ("@:SCL", "placa:GPIO22"),
        ],
    );
    let mut roteiro = vec![ev(0, 21, ModoMcu::Entrada), ev(0, 22, ModoMcu::Entrada)];
    let mut t = 1_000u64;
    // endereço 0x3C (escrita = 0x78); controle 0x00 = comandos; 0xAF liga a tela
    i2c_transacao(&mut t, &[0x78, 0x00, 0xAF], &mut roteiro);
    // controle 0x40 = dados: 0xFF na coluna 0 da página 0, 0x01 na coluna 1
    i2c_transacao(&mut t, &[0x78, 0x40, 0xFF, 0x01], &mut roteiro);
    let mut b = bancada(Falso::novo(roteiro).0, &lab, &disp);
    b.avancar_ate(Instante::de_ms(10));
    let tela = b.tela(Some(&id), "texto").expect("tela");
    let linhas: Vec<&str> = tela["texto"].as_str().unwrap().lines().collect();
    assert_eq!(linhas.len(), 64);
    // coluna 0: bits 0..7 acesos (linhas 0 a 7); coluna 1: só a linha 0
    for l in linhas.iter().take(8) {
        assert!(l.starts_with('#'), "coluna 0 acesa: {l}");
    }
    assert!(linhas[0].starts_with("##"));
    assert!(linhas[1].starts_with("#.") && !linhas[1].starts_with("##"));
    let png = b.tela(Some(&id), "png").unwrap();
    assert!(png["png_base64"].as_str().unwrap().starts_with("iVBOR"));
}

/// Toda peça do catálogo do laboratório que tem comportamento no crate `pecas` tem os mesmos
/// pinos nos dois lugares (senão o fio do laboratório não acha o pino da peça).
#[test]
fn catalogo_do_laboratorio_bate_com_o_crate_pecas() {
    for t in laboratorio::catalogo::PECAS {
        if let Some(info) = pecas::info(t.id) {
            assert_eq!(t.pinos, info.pinos, "pinos de {}", t.id);
        }
    }
    // As peças da fase 4 trazem todas as propriedades ajustáveis no catálogo (as antigas têm
    // algumas só de execução, como `pressionado` do botão).
    for t in laboratorio::catalogo::PECAS.iter().skip(18) {
        if let Some(info) = pecas::info(t.id) {
            let padrao = t.propriedades_padrao();
            for p in info.propriedades {
                assert!(
                    padrao.get(p.nome).is_some(),
                    "{}: propriedade {} sem valor padrão no catálogo",
                    t.id,
                    p.nome
                );
            }
        }
    }
    for id in [
        "l298n",
        "motor-dc",
        "motor-passo-28byj48",
        "a4988",
        "touch-esp32",
        "encoder-ky040",
        "teclado-4x4",
        "display-7seg",
        "display-7seg-4",
        "bme280",
        "ds18b20",
        "gps-neo6m",
        "uart",
    ] {
        assert!(
            laboratorio::catalogo::tipo_peca(id).is_some(),
            "{id} no catálogo"
        );
        assert!(pecas::info(id).is_some(), "{id} no crate pecas");
    }
}

/// O display de 7 segmentos (cátodo comum) mostra o "1" quando o chip liga B e C.
#[test]
fn display_7seg_acende_os_segmentos_pela_bancada() {
    let (lab, disp, id) = lab_com(
        "display-7seg",
        &[
            ("@:A", "placa:GPIO13"),
            ("@:B", "placa:GPIO12"),
            ("@:C", "placa:GPIO14"),
            ("@:COM", "placa:GND"),
        ],
    );
    let roteiro = vec![
        ev(0, 13, ModoMcu::Saida(false)),
        ev(0, 12, ModoMcu::Saida(true)),
        ev(0, 14, ModoMcu::Saida(true)),
    ];
    let mut b = bancada(Falso::novo(roteiro).0, &lab, &disp);
    // o display mostra a média de uma janela de 20 ms (persistência da visão)
    b.avancar_ate(Instante::de_ms(30));
    let e = b.estado();
    let v = &e["pecas"][id.as_str()];
    let bits =
        execucao::base64::decodificar(v["bits_base64"].as_str().expect("bits do display")).unwrap();
    // uma linha por dígito: a b c d e f g dp, MSB primeiro
    assert_eq!(bits, vec![0b0110_0000], "estado: {v}");
}

/// Quadros do RMT (sem forma de onda no pino) acendem o LED RGB da DevKit e a NeoPixel ligada
/// ao pino de saída.
#[test]
fn quadro_ws2812_acende_o_led_da_placa_e_a_neopixel() {
    let mut lab = Laboratorio::novo("t");
    rodar(
        &mut lab,
        json!({"acao":"dispositivo_adicionar","tipo":"esp32-s3-devkitc-1"}),
    );
    let disp = lab.dispositivos[0].id.clone();
    rodar(
        &mut lab,
        json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":"neopixel"}),
    );
    let id = lab.pecas[0].id.clone();
    for (de, para) in [("DIN", "GPIO4"), ("VDD", "3V3"), ("VSS", "GND")] {
        rodar(
            &mut lab,
            json!({"acao":"fio_ligar","dispositivo":disp,"de":format!("{id}:{de}"),"para":format!("placa:{para}")}),
        );
    }
    let (mut falso, _) = Falso::novo(vec![]);
    falso.ws2812 = vec![
        (PinoId(38), vec![[0x20, 0, 0x10]]),
        (PinoId(4), vec![[1, 2, 3], [4, 5, 6]]),
    ];
    let mut b = bancada(falso, &lab, &disp);
    b.avancar_ate(Instante::de_ms(2));
    let e = b.estado();
    assert_eq!(e["led_rgb_placa"], "#200010", "{e}");
    assert_eq!(e["pecas"][id.as_str()]["cores"][0], json!([1, 2, 3]), "{e}");
}

/// UART1 (Serial1): registrada a partir da primeira leitura; cursor próprio e `desde` sem mexer
/// nele; porta que o chip não tem dá erro.
#[test]
fn uart1_registrada_sob_demanda() {
    let (lab, disp, _) = lab_com("led", &[]);
    let (mut falso, _) = Falso::novo(vec![]);
    falso.uart1 = vec![b"ola ".to_vec(), b"mundo".to_vec()];
    let mut b = bancada(falso, &lab, &disp);
    // a primeira leitura liga o registro e já traz o que estiver pronto
    assert_eq!(b.uart_extra(1, false, None).unwrap().0, "ola ");
    b.avancar_ate(Instante::de_ms(1));
    let (t, fim) = b.uart_extra(1, false, None).unwrap();
    assert_eq!(t, "mundo");
    assert_eq!(fim, 9);
    assert_eq!(b.uart_extra(1, false, None).unwrap().0, "");
    assert_eq!(b.uart_extra(1, false, Some(4)).unwrap().0, "mundo");
    assert_eq!(b.uart_extra(1, true, None).unwrap().0, "ola mundo");
    assert!(b.uart_extra(5, false, None).is_err());
    assert!(b.uart_extra(0, false, None).is_err());
}
