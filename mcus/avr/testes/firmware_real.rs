//! Testes com HEX de verdade, compilados pelo `arduino-cli` (avr-gcc 7.3, núcleo arduino:avr)
//! a partir dos esboços de `testes/esbocos/`. Ver `testes/arduino/mod.rs` para onde o
//! arduino-cli é procurado; sem ele os testes são pulados.

mod arduino;

use mcu_avr::{EscravoI2c, EventoGpio, McuAvr, Porta, TipoEventoI2c, ATMEGA2560, ATMEGA328P};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn carregar(nome: &str, fqbn: &str, props: &[&str], mut m: McuAvr) -> Option<McuAvr> {
    let hex = arduino::compilar(nome, fqbn, props)?;
    m.carregar_hex(&hex).expect("HEX inválido");
    Some(m)
}

fn uno(nome: &str) -> Option<McuAvr> {
    carregar(nome, "arduino:avr:uno", &[], McuAvr::novo())
}

fn mega(nome: &str) -> Option<McuAvr> {
    carregar(
        nome,
        "arduino:avr:mega",
        &[],
        McuAvr::com_modelo(&ATMEGA2560, 16_000_000),
    )
}

fn texto(m: &mut McuAvr, usart: usize) -> String {
    String::from_utf8_lossy(&m.serial_texto_de(usart)).into_owned()
}

/// Ciclos em que o bit `bit` da porta mudou (só enquanto saída).
fn bordas(eventos: &[EventoGpio], porta: Porta, bit: u8) -> Vec<(u64, bool)> {
    eventos
        .iter()
        .filter(|e| e.porta == porta && e.mudou(bit) && e.saida(bit))
        .map(|e| (e.ciclo, e.nivel(bit)))
        .collect()
}

/// Confere que o LED alterna a cada 500 ms (folga de 0,05 ms) na frequência do chip.
fn conferir_pisca(m: &mut McuAvr, porta: Porta, bit: u8) {
    conferir_pisca_ns(m, porta, bit, 500_000_000);
}

/// Confere o meio período do LED contra `esperado_ns` (folga de 0,05 ms).
fn conferir_pisca_ns(m: &mut McuAvr, porta: Porta, bit: u8, esperado_ns: i64) {
    m.executar_por(Duration::from_millis(3600));
    let ev = m.eventos_gpio();
    let b = bordas(&ev, porta, bit);
    assert!(b.len() >= 7, "poucas bordas no LED: {b:?}");
    for w in b.windows(2) {
        assert_ne!(w[0].1, w[1].1, "o LED alterna");
        let dt = m.ciclo_para_ns(w[1].0 - w[0].0) as i64;
        assert!(
            (dt - esperado_ns).abs() < 50_000,
            "meio período de {dt} ns (esperado {esperado_ns} ns) a {} Hz",
            m.frequencia()
        );
    }
}

#[test]
fn pisca_no_uno_alterna_a_cada_500_ms() {
    let Some(mut m) = uno("pisca") else { return };
    conferir_pisca(&mut m, Porta::B, 5);
    assert_eq!(m.instrucoes_desconhecidas(), 0);
}

#[test]
fn pisca_a_8_e_a_20_mhz() {
    // Pro Mini 8 MHz (placa do núcleo) e um Uno com F_CPU = 20 MHz.
    if let Some(mut m) = carregar(
        "pisca",
        "arduino:avr:pro:cpu=8MHzatmega328",
        &[],
        McuAvr::com_frequencia(8_000_000),
    ) {
        conferir_pisca(&mut m, Porta::B, 5);
    }
    if let Some(mut m) = carregar(
        "pisca",
        "arduino:avr:uno",
        &["build.f_cpu=20000000L"],
        McuAvr::com_frequencia(20_000_000),
    ) {
        // Igual à placa real: no núcleo arduino:avr 1.8.8, `micros()` multiplica por
        // `64 / clockCyclesPerMicrosecond()` em divisão inteira (64 / 20 = 3, não 3,2). O
        // `delay(500)` conta micros 6,7% devagar e dura 500 · 3,2 / 3 = 533,33 ms.
        conferir_pisca_ns(&mut m, Porta::B, 5, 533_333_333);
    }
}

#[test]
fn pisca_no_mega_alterna_d13_que_e_pb7() {
    let Some(mut m) = mega("pisca") else { return };
    assert_eq!(mcu_avr::pino_arduino_mega(13), Some((Porta::B, 7)));
    conferir_pisca(&mut m, Porta::B, 7);
    assert_eq!(m.instrucoes_desconhecidas(), 0);
}

#[test]
fn serial_imprime_e_ecoa_a_9600() {
    let Some(mut m) = uno("serial") else { return };
    m.executar_por(Duration::from_millis(30));
    assert!(
        (9500..9700).contains(&m.baud_serial()),
        "{}",
        m.baud_serial()
    );
    let saida = m.serial_saida();
    let s: String = saida.iter().map(|b| b.byte as char).collect();
    assert_eq!(s, "Ola, AVR\r\n");
    // Um caractere a cada 10 bits de (UBRR + 1) * 8 ciclos: 16 640 ciclos (1,04 ms).
    for w in saida.windows(2) {
        assert_eq!(w[1].ciclo - w[0].ciclo, 16_640);
    }
    m.serial_receber(b"abc");
    m.executar_por(Duration::from_millis(20));
    assert_eq!(texto(&mut m, 0), "bcd");
}

#[test]
fn serial_a_20_mhz_mantem_o_baud() {
    let Some(mut m) = carregar(
        "serial",
        "arduino:avr:uno",
        &["build.f_cpu=20000000L"],
        McuAvr::com_frequencia(20_000_000),
    ) else {
        return;
    };
    m.executar_por(Duration::from_millis(30));
    let b = m.baud_serial();
    assert!((9500..9700).contains(&b), "{b}");
    assert_eq!(texto(&mut m, 0), "Ola, AVR\r\n");
}

#[test]
fn serial_nas_quatro_usarts_do_mega() {
    let Some(mut m) = mega("serial_mega") else {
        return;
    };
    m.executar_por(Duration::from_millis(30));
    for (u, baud) in [(0, 115_200i64), (1, 9_600), (2, 19_200), (3, 57_600)] {
        let b = m.baud_serial_de(u) as i64;
        assert!((b - baud).abs() * 100 < baud * 3, "USART{u}: {b} baud");
        assert_eq!(texto(&mut m, u), format!("U{u}\r\n"));
    }
    m.serial_receber_em(1, b"xy");
    m.executar_por(Duration::from_millis(10));
    assert_eq!(texto(&mut m, 1), "yz");
}

// ------------------------------------------------------------------ I2C

/// Escravo I2C de teste que só enxerga os pinos (como as peças do laboratório): decodifica as
/// bordas de SCL/SDA e puxa SDA para dar ACK quando o endereço bate.
struct EscravoPinos {
    endereco: u8,
    scl: bool,
    sda_mestre: bool,
    puxando: bool,
    bits: u8,
    atual: u8,
    primeiro: bool,
    comigo: bool,
    ack_pendente: bool,
    no_ack: bool,
    recebidos: Vec<u8>,
    starts: usize,
    stops: usize,
    /// Ciclos das subidas de SCL.
    subidas: Vec<u64>,
}

impl EscravoPinos {
    fn novo(endereco: u8) -> Self {
        EscravoPinos {
            endereco,
            scl: true,
            sda_mestre: true,
            puxando: false,
            bits: 0,
            atual: 0,
            primeiro: true,
            comigo: false,
            ack_pendente: false,
            no_ack: false,
            recebidos: vec![],
            starts: 0,
            stops: 0,
            subidas: vec![],
        }
    }

    fn evento(&mut self, m: &mut McuAvr, e: &EventoGpio, scl_bit: u8, sda_bit: u8) {
        // Linha solta (entrada) = alta pelo pull-up; saída = nível baixo do dreno aberto.
        let linha = |bit: u8| !e.saida(bit) || e.nivel(bit);
        let (scl, sda) = (linha(scl_bit), linha(sda_bit));
        if sda != self.sda_mestre {
            self.sda_mestre = sda;
            // START/STOP: SDA muda com SCL alto (só o mestre mexe em SDA nessa hora).
            if self.scl && !self.puxando {
                if !sda {
                    self.starts += 1;
                    self.bits = 0;
                    self.atual = 0;
                    self.primeiro = true;
                    self.comigo = false;
                } else {
                    self.stops += 1;
                    self.comigo = false;
                }
            }
        }
        if scl != self.scl {
            self.scl = scl;
            if scl {
                self.subidas.push(e.ciclo);
                if !self.no_ack {
                    let sda = self.sda_mestre && !self.puxando;
                    self.atual = (self.atual << 1) | sda as u8;
                    self.bits += 1;
                    if self.bits == 8 {
                        if self.primeiro {
                            self.comigo = self.atual >> 1 == self.endereco;
                            self.primeiro = false;
                        } else if self.comigo {
                            self.recebidos.push(self.atual);
                        }
                        self.ack_pendente = self.comigo;
                    }
                }
            } else if self.no_ack {
                // Fim do 9º pulso: solta SDA.
                self.no_ack = false;
                self.puxando = false;
                self.bits = 0;
                self.atual = 0;
                m.definir_pino(Porta::C, sda_bit, None);
            } else if self.bits == 8 {
                self.no_ack = true;
                if self.ack_pendente {
                    self.puxando = true;
                    m.definir_pino(Porta::C, sda_bit, Some(false));
                }
            }
        }
    }
}

/// Roda o esboço `wire` em passos de 1 µs com o escravo de pinos no endereço `endereco`.
fn rodar_wire_com_escravo_de_pinos(endereco: u8) -> Option<(McuAvr, EscravoPinos, String)> {
    let mut m = uno("wire")?;
    let mut esc = EscravoPinos::novo(endereco);
    // PC5 = SCL, PC4 = SDA no ATmega328P.
    assert_eq!(m.pinos_i2c(), [(Porta::C, 5), (Porta::C, 4)]);
    for _ in 0..20_000 {
        m.executar_ciclos(16);
        for e in m.eventos_gpio() {
            if e.porta == Porta::C {
                esc.evento(&mut m, &e, 5, 4);
            }
        }
    }
    let t = texto(&mut m, 0);
    Some((m, esc, t))
}

#[test]
fn wire_gera_start_endereco_e_ack_nos_pinos() {
    let Some((mut m, esc, t)) = rodar_wire_com_escravo_de_pinos(0x3C) else {
        return;
    };
    assert_eq!(t, "r=0\r\n", "endTransmission com ACK");
    assert_eq!((esc.starts, esc.stops), (1, 1));
    assert_eq!(esc.recebidos, vec![0x00, 0xAF]);
    // 3 bytes de 9 pulsos e mais a subida de SCL do STOP (SCL sobe, depois SDA), como no
    // barramento real; SCL a 100 kHz: 160 ciclos entre subidas dentro de cada byte.
    assert_eq!(esc.subidas.len(), 28, "subidas: {:?}", esc.subidas);
    for byte in esc.subidas[..27].chunks(9) {
        for w in byte.windows(2) {
            assert_eq!(w[1] - w[0], 160);
        }
    }
    use TipoEventoI2c::*;
    let ev: Vec<_> = m.eventos_i2c().into_iter().map(|e| e.tipo).collect();
    assert_eq!(
        ev,
        vec![
            Inicio,
            Endereco {
                endereco: 0x3C,
                leitura: false,
                ack: true
            },
            Escrita {
                byte: 0x00,
                ack: true
            },
            Escrita {
                byte: 0xAF,
                ack: true
            },
            Parada,
        ]
    );
}

#[test]
fn wire_sem_ninguem_no_endereco_recebe_nack() {
    let Some((mut m, esc, t)) = rodar_wire_com_escravo_de_pinos(0x27) else {
        return;
    };
    // endTransmission devolve 2: NACK no endereço.
    assert_eq!(t, "r=2\r\n");
    assert_eq!((esc.starts, esc.stops), (1, 1));
    let ev: Vec<_> = m.eventos_i2c().into_iter().map(|e| e.tipo).collect();
    assert_eq!(
        ev[1],
        TipoEventoI2c::Endereco {
            endereco: 0x3C,
            leitura: false,
            ack: false
        }
    );
}

/// Memória I2C simples: o primeiro byte escolhe o registrador; leituras seguem dali.
struct Memoria {
    reg: u8,
    primeiro: bool,
    escritos: Arc<Mutex<Vec<u8>>>,
}

impl EscravoI2c for Memoria {
    fn endereco(&self) -> u8 {
        0x50
    }
    fn iniciar(&mut self, leitura: bool) {
        self.primeiro = !leitura;
    }
    fn escrever(&mut self, byte: u8) -> bool {
        self.escritos.lock().unwrap().push(byte);
        if self.primeiro {
            self.reg = byte;
            self.primeiro = false;
        }
        true
    }
    fn ler(&mut self) -> u8 {
        let v = [0x12, 0x34, 0x56, 0x78][(self.reg.wrapping_sub(0x10)) as usize & 3];
        self.reg = self.reg.wrapping_add(1);
        v
    }
}

#[test]
fn wire_le_de_um_escravo_por_byte_com_start_repetido() {
    let Some(mut m) = uno("wire_leitura") else {
        return;
    };
    let escritos = Arc::new(Mutex::new(vec![]));
    m.i2c_conectar(Box::new(Memoria {
        reg: 0,
        primeiro: true,
        escritos: escritos.clone(),
    }));
    m.executar_por(Duration::from_millis(20));
    assert_eq!(texto(&mut m, 0), "n=3 12 34 56\r\n");
    assert_eq!(*escritos.lock().unwrap(), vec![0x10]);
    use TipoEventoI2c::*;
    let ev: Vec<_> = m.eventos_i2c().into_iter().map(|e| e.tipo).collect();
    assert_eq!(
        ev,
        vec![
            Inicio,
            Endereco {
                endereco: 0x50,
                leitura: false,
                ack: true
            },
            Escrita {
                byte: 0x10,
                ack: true
            },
            Reinicio,
            Endereco {
                endereco: 0x50,
                leitura: true,
                ack: true
            },
            Leitura {
                byte: 0x12,
                ack: true
            },
            Leitura {
                byte: 0x34,
                ack: true
            },
            Leitura {
                byte: 0x56,
                ack: false
            },
            Parada,
        ]
    );
}

// ------------------------------------------------------------------ SPI

#[test]
fn spi_troca_bytes_com_um_dispositivo_por_byte() {
    let Some(mut m) = uno("spi") else { return };
    m.spi_conectar(Some(Box::new(|v| !v)));
    m.executar_por(Duration::from_millis(20));
    assert_eq!(texto(&mut m, 0), "5A C3\r\n");
    let tr = m.spi_transferencias();
    assert_eq!(tr.len(), 2);
    assert_eq!((tr[0].enviado, tr[0].recebido), (0xA5, 0x5A));
    assert_eq!((tr[1].enviado, tr[1].recebido), (0x3C, 0xC3));
    // 1 MHz a 16 MHz: divisor 16, 8 bits = 128 ciclos.
    assert_eq!(tr[0].fim - tr[0].inicio, 128);
}

#[test]
fn spi_mosi_amostrado_nas_subidas_do_sck_refaz_os_bytes() {
    let Some(mut m) = uno("spi") else { return };
    // Sem dispositivo por byte, MISO vem do pino (PB4): preso em 1 => 0xFF.
    m.definir_pino(Porta::B, 4, Some(true));
    m.executar_por(Duration::from_millis(20));
    assert_eq!(texto(&mut m, 0), "FF FF\r\n");
    let ev = m.eventos_gpio();
    // CS = PB2 (D10), SCK = PB5, MOSI = PB3. Modo 0: amostra na subida do SCK.
    let (mut mosi, mut sck, mut cs_baixo) = (false, false, false);
    let mut bits = vec![];
    for e in ev.iter().filter(|e| e.porta == Porta::B) {
        if e.saida(2) {
            cs_baixo = !e.nivel(2);
        }
        if e.saida(3) {
            mosi = e.nivel(3);
        }
        let s = e.saida(5) && e.nivel(5);
        if s && !sck && cs_baixo {
            bits.push(mosi as u8);
        }
        sck = s;
    }
    assert_eq!(bits.len(), 16, "16 subidas de SCK com CS baixo");
    let bytes: Vec<u8> = bits
        .chunks(8)
        .map(|c| c.iter().fold(0, |a, b| (a << 1) | b))
        .collect();
    assert_eq!(bytes, vec![0xA5, 0x3C]);
}

// ------------------------------------------------------------------ watchdog e sono

#[test]
fn watchdog_reinicia_o_chip_e_marca_wdrf() {
    let Some(mut m) = uno("watchdog") else { return };
    m.executar_por(Duration::from_millis(100));
    let t = texto(&mut m, 0);
    let linhas: Vec<&str> = t.lines().collect();
    assert_eq!(linhas[0], "boot 1", "partida por energia (PORF): {t:?}");
    assert!(linhas.len() >= 4, "reiniciou várias vezes: {t:?}");
    for l in &linhas[1..] {
        assert_eq!(*l, "boot 8", "reset pelo watchdog (WDRF): {t:?}");
    }
    assert!(m.resets_watchdog() as usize >= linhas.len() - 1);
}

#[test]
fn watchdog_em_modo_interrupcao_conta_62_em_um_segundo() {
    let Some(mut m) = uno("watchdog_irq") else {
        return;
    };
    m.executar_por(Duration::from_millis(1100));
    // 2048 ciclos de 128 kHz = 16 ms; 1 s / 16 ms = 62,5.
    assert_eq!(texto(&mut m, 0), "n=62\r\n");
}

#[test]
fn power_down_para_o_timer0_e_acorda_pelo_watchdog() {
    let Some(mut m) = uno("sono") else { return };
    m.executar_por(Duration::from_millis(3500));
    let t = texto(&mut m, 0);
    let tempos: Vec<u64> = t
        .lines()
        .map(|l| l.trim_start_matches("t=").parse().unwrap())
        .collect();
    // Acorda a cada 1,024 s: 4 linhas em 3,5 s.
    assert_eq!(tempos.len(), 4, "{t:?}");
    // millis() quase não anda: o Timer0 para em power-down.
    assert!(*tempos.last().unwrap() < 20, "millis andou dormindo: {t:?}");
    let ev = m.eventos_gpio();
    assert_eq!(
        bordas(&ev, Porta::B, 5).len(),
        3,
        "LED alterna a cada acordada"
    );
    assert!(
        m.instrucoes() < 200_000,
        "dormiu de verdade: {}",
        m.instrucoes()
    );
}

// ------------------------------------------------------------------ captura, ADC e comparador

#[test]
fn captura_de_entrada_mede_o_periodo_em_d8() {
    let Some(mut m) = uno("captura") else { return };
    m.executar_por(Duration::from_millis(5));
    // Onda quadrada de 10 000 ciclos (1,6 kHz) em D8 = PB0 = ICP1.
    let mut nivel = false;
    for _ in 0..40 {
        m.executar_ciclos(5_000);
        nivel = !nivel;
        m.definir_pino(Porta::B, 0, Some(nivel));
    }
    m.executar_por(Duration::from_millis(5));
    let t = texto(&mut m, 0);
    let ultimo: i64 = t
        .lines()
        .last()
        .and_then(|l| l.strip_prefix("d="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("sem medida: {t:?}"));
    // Prescaler 8: 10 000 ciclos = 1250 ticks (± 1 pela folga de executar_ciclos).
    assert!((1249..=1251).contains(&ultimo), "{t:?}");
}

#[test]
fn analog_read_e_comparador_analogico() {
    let Some(mut m) = uno("analogico") else {
        return;
    };
    m.adc_definir_canal(0, 2.5);
    m.comparador_definir(0, 1.0);
    m.comparador_definir(1, 2.0);
    m.executar_por(Duration::from_millis(10));
    assert_eq!(texto(&mut m, 0), "a0=512\r\n");
    assert_eq!(m.pinos_comparador(), [(Porta::D, 6), (Porta::D, 7)]);
    m.comparador_definir(0, 3.0); // subida: conta
    m.executar_por(Duration::from_millis(5));
    m.comparador_definir(0, 1.5); // descida: não conta
    m.executar_por(Duration::from_millis(5));
    m.comparador_definir(0, 2.5); // subida
    m.executar_por(Duration::from_millis(5));
    assert_eq!(texto(&mut m, 0), "s=1 aco=1\r\ns=2 aco=1\r\n");
}

#[test]
fn modelos_tem_os_tamanhos_do_datasheet() {
    assert_eq!(ATMEGA328P.flash_bytes(), 32 * 1024);
    assert_eq!(ATMEGA328P.sram_bytes(), 2 * 1024);
    assert_eq!(ATMEGA328P.eeprom_bytes(), 1024);
    assert_eq!(ATMEGA2560.flash_bytes(), 256 * 1024);
    assert_eq!(ATMEGA2560.sram_bytes(), 8 * 1024);
    assert_eq!(ATMEGA2560.eeprom_bytes(), 4096);
    assert_eq!(ATMEGA2560.usarts(), 4);
    assert_eq!(ATMEGA2560.portas().count(), 11);
}
