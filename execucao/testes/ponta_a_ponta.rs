//! Firmware de verdade rodando na bancada: o LED muda de estado pelo pino do chip.

#[path = "../../mcus/rp2040/testes/montador.rs"]
mod montador;

use execucao::firmware::{ler_firmware, FirmwareLido};
use execucao::{EstadoSessao, Sessao};
use laboratorio::catalogo::placa_de;
use laboratorio::{aplicar, Comando, Laboratorio};
use serde_json::{json, Value};
use std::time::Duration;

fn cmd(v: Value) -> Comando {
    serde_json::from_value(v).expect("comando válido")
}

fn rodar(lab: &mut Laboratorio, v: Value) {
    aplicar(lab, cmd(v)).expect("comando aceito");
}

/// Bancada com `placa`, um resistor de 220 Ω e um LED entre `pino` e o GND.
fn lab_com_led(tipo: &str, pino: &str) -> (Laboratorio, String) {
    let mut lab = Laboratorio::novo("teste");
    rodar(
        &mut lab,
        json!({"acao":"dispositivo_adicionar","tipo":tipo}),
    );
    let disp = lab.dispositivos[0].id.clone();
    for tipo in ["resistor", "led"] {
        rodar(
            &mut lab,
            json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":tipo}),
        );
    }
    let (r, l) = (lab.pecas[0].id.clone(), lab.pecas[1].id.clone());
    for (de, para) in [
        (format!("placa:{pino}"), format!("{r}:1")),
        (format!("{r}:2"), format!("{l}:A")),
        (format!("{l}:K"), "placa:GND".to_string()),
    ] {
        rodar(
            &mut lab,
            json!({"acao":"fio_ligar","dispositivo":disp,"de":de,"para":para}),
        );
    }
    (lab, disp)
}

/// Intel HEX de um programa em palavras de 16 bits (little endian).
fn hex(palavras: &[u16]) -> String {
    let bytes: Vec<u8> = palavras.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mut s = String::new();
    for (i, bloco) in bytes.chunks(16).enumerate() {
        let mut reg = vec![bloco.len() as u8, 0, 0, 0];
        let end = (i * 16) as u16;
        reg[1] = (end >> 8) as u8;
        reg[2] = end as u8;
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
fn pisca_pb5() -> Vec<u16> {
    vec![
        0xE008, // ldi r16,0x08
        0xBF0E, // out SPH,r16
        0xEF0F, // ldi r16,0xFF
        0xBF0D, // out SPL,r16
        0x9A25, // sbi DDRB,5
        0x9A2D, // loop: sbi PORTB,5
        0xD003, // rcall espera
        0x982D, // cbi PORTB,5
        0xD001, // rcall espera
        0xCFFB, // rjmp loop
        0xE080, // espera: ldi r24,0
        0xE194, // ldi r25,20
        0x5081, // subi r24,1
        0x4090, // sbci r25,0
        0xF7E9, // brne -3
        0x9508, // ret
    ]
}

fn firmware_hex(palavras: &[u16]) -> FirmwareLido {
    ler_firmware(
        "avr",
        None,
        Some(&execucao::base64::codificar(hex(palavras).as_bytes())),
        None,
        None,
        Some("pisca.hex"),
    )
    .expect("firmware lido")
}

fn aceso(s: &Sessao, led: &str) -> bool {
    s.estado_json()["pecas"][led]["aceso"]
        .as_bool()
        .expect("o LED publica 'aceso'")
}

#[test]
fn avr_pisca_pb5_e_o_led_da_bancada_muda() {
    let (lab, disp) = lab_com_led("arduino-uno", "D13");
    let led = lab.pecas[1].id.clone();
    let placa = placa_de("arduino-uno").unwrap();
    let s = Sessao::criar(placa, firmware_hex(&pisca_pb5()), &lab, &disp).unwrap();
    assert_eq!(s.estado(), EstadoSessao::Pausado);
    let (mut acesos, mut apagados) = (0, 0);
    for _ in 0..40 {
        s.executar(Some(0.0), Some(0.0003)).unwrap();
        s.esperar_fim(Duration::from_secs(10)).unwrap();
        if aceso(&s, &led) {
            acesos += 1;
        } else {
            apagados += 1;
        }
    }
    assert!(
        acesos >= 5 && apagados >= 5,
        "acesos={acesos} apagados={apagados}"
    );
    let pino = s.pino_ler("D13").unwrap();
    assert_eq!(pino["modo"], "saida");
}

/// No Mega o LED da placa (D13) é o PB7 e a RAM termina em 0x21FF.
fn pisca_pb7_mega() -> Vec<u16> {
    let mut p = pisca_pb5();
    p[0] = 0xE201; // ldi r16,0x21 (SPH)
    p[4] = 0x9A27; // sbi DDRB,7
    p[5] = 0x9A2F; // sbi PORTB,7
    p[7] = 0x982F; // cbi PORTB,7
    p
}

#[test]
fn mega_pisca_d13_e_o_led_da_bancada_muda() {
    let (lab, disp) = lab_com_led("arduino-mega", "D13");
    let led = lab.pecas[1].id.clone();
    let placa = placa_de("arduino-mega").unwrap();
    let s = Sessao::criar(placa, firmware_hex(&pisca_pb7_mega()), &lab, &disp).unwrap();
    let (mut acesos, mut apagados) = (0, 0);
    for _ in 0..40 {
        s.executar(Some(0.0), Some(0.0003)).unwrap();
        s.esperar_fim(Duration::from_secs(10)).unwrap();
        if aceso(&s, &led) {
            acesos += 1;
        } else {
            apagados += 1;
        }
    }
    assert!(
        acesos >= 5 && apagados >= 5,
        "acesos={acesos} apagados={apagados}"
    );
    assert_eq!(s.pino_ler("D13").unwrap()["modo"], "saida");
    assert_eq!(s.pino_ler("A15").unwrap()["modo"], "entrada");
}

#[test]
fn avr_botao_e_lido_pelo_firmware() {
    // lê PD2 (com pull-up) e copia para PB5: LED acende quando o botão fecha
    let (mut lab, disp) = lab_com_led("arduino-uno", "D13");
    rodar(
        &mut lab,
        json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":"botao"}),
    );
    let b = lab.pecas[2].id.clone();
    for (de, para) in [
        ("placa:D2".to_string(), format!("{b}:1")),
        (format!("{b}:2"), "placa:GND".to_string()),
    ] {
        rodar(
            &mut lab,
            json!({"acao":"fio_ligar","dispositivo":disp,"de":de,"para":para}),
        );
    }
    let led = lab.pecas[1].id.clone();
    let prog = vec![
        0xE008, 0xBF0E, 0xEF0F, 0xBF0D, // pilha
        0x9A25, // sbi DDRB,5
        0x9A5A, // sbi PORTD,2 (pull-up)
        0x9B4A, // loop: sbis PIND,2   (pula se PD2=1)
        0xC002, // rjmp acende   (botão apertado: PD2=0)
        0x982D, // cbi PORTB,5
        0xCFFC, // rjmp loop
        0x9A2D, // acende: sbi PORTB,5
        0xCFFA, // rjmp loop
    ];
    let placa = placa_de("arduino-uno").unwrap();
    let s = Sessao::criar(placa, firmware_hex(&prog), &lab, &disp).unwrap();
    s.executar(Some(0.0), Some(0.01)).unwrap();
    s.esperar_fim(Duration::from_secs(10)).unwrap();
    assert!(!aceso(&s, &led), "solto: LED apagado");
    s.peca_ajustar(&b, "pressionado", json!(true)).unwrap();
    s.executar(Some(0.0), Some(0.05)).unwrap();
    s.esperar_fim(Duration::from_secs(10)).unwrap();
    assert!(aceso(&s, &led), "apertado: LED aceso");
    s.peca_ajustar(&b, "pressionado", json!(false)).unwrap();
    s.executar(Some(0.0), Some(0.05)).unwrap();
    s.esperar_fim(Duration::from_secs(10)).unwrap();
    assert!(!aceso(&s, &led), "solto de novo: LED apagado");
}

/// Pasta do hello_world do ESP-IDF que fica no repositório do chip.
fn hello_classico() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcus/esp32/testes/hello-classico")
}

/// A ROM do ESP32 não vem no repositório (D10): sem ela o teste avisa e passa, a não ser que
/// `EMULADOR_EXIGIR_ROM` esteja definido.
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

#[test]
fn esp32_hello_world_chega_na_serial_com_led_no_gpio2() {
    if !rom_disponivel() {
        return;
    }
    let (lab, disp) = lab_com_led("esp32-devkit-v1", "GPIO2");
    let fw = ler_firmware("esp32", hello_classico().to_str(), None, None, None, None)
        .expect("firmware do hello");
    let placa = placa_de("esp32-devkit-v1").unwrap();
    let s = Sessao::criar(placa, fw, &lab, &disp).unwrap();
    s.executar(Some(0.0), None).unwrap();
    let lido = s
        .serial_esperar("Hello world!", Duration::from_secs(300))
        .expect("o firmware imprime 'Hello world!'");
    assert!(lido.contains("Hello world!"));
    s.pausar().unwrap();
    assert!(s.estado_json()["tempo_s"].as_f64().unwrap() > 0.0);
}

/// Imagem do Pico que pisca o GPIO25 (mesmo programa do teste de ouro do RP2040): boot2 vazio,
/// vetores em 0x100 e código em 0x200.
fn pisca_gpio25_pico() -> Vec<u8> {
    let mut m = montador::Montador::novo();
    m.rotulo("inicio")
        .ldr_lit(0, 0x4000_c000) // RESETS
        .movs(1, 0)
        .str_i(1, 0, 0)
        .ldr_lit(0, 0x4001_40cc) // IO_BANK0 GPIO25_CTRL
        .movs(1, 5)
        .str_i(1, 0, 0) // FUNCSEL = SIO
        .ldr_lit(0, 0xd000_0000) // SIO
        .ldr_lit(1, 1 << 25)
        .str_i(1, 0, 9) // GPIO_OE_SET
        .rotulo("laco")
        .str_i(1, 0, 7) // GPIO_OUT_XOR
        .ldr_lit(2, 1000)
        .rotulo("atraso")
        .subs_i(2, 1)
        .bcc(1, "atraso")
        .b("laco");
    let montado = m.montar(0x1000_0200);
    let mut img = vec![0u8; 0x200];
    img[0x100..0x104].copy_from_slice(&(0x2004_2000u32).to_le_bytes());
    img[0x104..0x108].copy_from_slice(&(montado.endereco("inicio") | 1).to_le_bytes());
    img.extend_from_slice(&montado.bytes);
    img
}

#[test]
fn pico_pisca_gp25_e_o_led_da_bancada_muda() {
    let (lab, disp) = lab_com_led("raspberry-pi-pico", "GP25");
    let led = lab.pecas[1].id.clone();
    let fw = ler_firmware(
        "rp2040",
        None,
        Some(&execucao::base64::codificar(&pisca_gpio25_pico())),
        None,
        None,
        Some("pisca.bin"),
    )
    .unwrap();
    let placa = placa_de("raspberry-pi-pico").unwrap();
    let s = Sessao::criar(placa, fw, &lab, &disp).unwrap();
    let (mut acesos, mut apagados) = (0, 0);
    for _ in 0..40 {
        s.executar(Some(0.0), Some(0.000_31)).unwrap();
        s.esperar_fim(Duration::from_secs(10)).unwrap();
        if aceso(&s, &led) {
            acesos += 1;
        } else {
            apagados += 1;
        }
    }
    assert!(
        acesos >= 5 && apagados >= 5,
        "acesos={acesos} apagados={apagados}"
    );
    assert_eq!(s.pino_ler("GP25").unwrap()["modo"], "saida");
}

/// ROM de um chip RISC-V (C3/C6): sem ela o teste avisa e passa, a não ser com
/// `EMULADOR_EXIGIR_ROM`.
fn rom_do_chip(chip: mcu_esp32::Chip) -> bool {
    let achada = mcu_esp32::rom::localizar(chip).is_some();
    if !achada {
        assert!(
            std::env::var_os("EMULADOR_EXIGIR_ROM").is_none(),
            "EMULADOR_EXIGIR_ROM está ligado e a ROM {} não foi achada",
            chip.arquivo_rom()
        );
        eprintln!("PULADO: ROM {} não encontrada", chip.arquivo_rom());
    }
    achada
}

/// O hello_world do ESP-IDF roda no laboratório, na DevKit do chip, e chega na serial.
fn hello_riscv_no_laboratorio(chip: mcu_esp32::Chip, tipo: &str, pasta: &str) {
    if !rom_do_chip(chip) {
        return;
    }
    let (lab, disp) = lab_com_led(tipo, "GPIO4");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../mcus/esp32/testes")
        .join(pasta);
    let fw = ler_firmware("esp32", dir.to_str(), None, None, None, None).expect("firmware");
    let placa = placa_de(tipo).unwrap();
    let s = Sessao::criar(placa, fw, &lab, &disp).unwrap();
    s.executar(Some(0.0), None).unwrap();
    let lido = s
        .serial_esperar("Hello world!", Duration::from_secs(300))
        .expect("o firmware imprime 'Hello world!'");
    assert!(lido.contains("Hello world!"));
    s.pausar().unwrap();
}

#[test]
fn esp32c3_hello_world_roda_no_laboratorio() {
    hello_riscv_no_laboratorio(mcu_esp32::Chip::Esp32C3, "esp32-c3-devkitm-1", "hello-c3");
}

#[test]
fn esp32c6_hello_world_roda_no_laboratorio() {
    hello_riscv_no_laboratorio(mcu_esp32::Chip::Esp32C6, "esp32-c6-devkitc-1", "hello-c6");
}
