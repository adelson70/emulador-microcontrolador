//! Testes de ouro do ESP8266: programas call0 montados à mão (mini-montador em `comum/`)
//! rodando no núcleo LX106 do esp32sim, com UART, GPIO, FRC1, CCOMPARE e ganchos da ROM.
//! Nenhum firmware nem ROM de terceiros: todo código de teste é nosso.

#[path = "comum/montador.rs"]
mod montador;
#[path = "comum/programas.rs"]
mod programas;

use emu_core::Core;
use mcu_esp8266::barramento::{DRAM_BASE, IRAM_BASE, ROM_BASE};
use mcu_esp8266::imagem::{Imagem, Segmento};
use mcu_esp8266::{ErroMcu, Esp8266, Estado, Parada, CICLOS_POR_SEGUNDO};
use montador::{Montador, Programa};
use std::time::Duration;

// Registradores especiais (números do LX106).
const SR_INTCLEAR: u32 = 227;
const SR_INTENABLE: u32 = 228;
const SR_PS: u32 = 230;
const SR_VECBASE: u32 = 231;
const SR_CCOUNT: u32 = 234;
const SR_CCOMPARE0: u32 = 240;

const UART0: u32 = 0x6000_0000;
const GPIO: u32 = 0x6000_0300;
const FRC1: u32 = 0x6000_0600;

fn carregar(p: &Programa) -> Esp8266 {
    let mut m = Esp8266::novo();
    m.carregar_programa(p.base, &p.bytes, p.rotulo("inicio"))
        .unwrap();
    m
}

/// Cabeça comum: `j inicio`, literais, vetor de usuário (`vecbase + 0x50`) saltando para `tratador`.
fn esqueleto(m: &mut Montador, literais: &[(&str, u32)], com_vetor: bool) {
    m.j("inicio").alinhar(4);
    for (nome, v) in literais {
        m.rotulo(nome).palavra(*v);
    }
    if com_vetor {
        m.ate(0x50).j("tratador");
    }
    m.alinhar(4).rotulo("inicio");
}

/// Liga o vetor em IRAM e o modo usuário com interrupções abertas (PS.UM=1, INTLEVEL=0).
fn abrir_interrupcoes(m: &mut Montador) {
    m.l32r(2, "vec")
        .wsr(SR_VECBASE, 2)
        .movi(2, 0x20)
        .wsr(SR_PS, 2);
}

// ---------------------------------------------------------------------------------------------
// Mini-montador: confere os bytes contra a tabela do esp32sim (GNU as 2.43.1, xtensa_esp8266).
// ---------------------------------------------------------------------------------------------

#[test]
fn montador_bate_com_a_tabela_do_esp32sim() {
    let mut m = Montador::novo(0x4010_0000);
    m.addi(2, 3, 5)
        .add(2, 3, 4)
        .sub(2, 3, 4)
        .and(2, 3, 4)
        .or(2, 3, 4)
        .xor(2, 3, 4)
        .movi(2, 100)
        .l8ui(2, 3, 1)
        .l32i(2, 3, 4)
        .s8i(2, 3, 1)
        .s32i(2, 3, 4)
        .slli(2, 3, 5)
        .srli(2, 3, 5)
        .ret()
        .callx0(3)
        .jx(3)
        .waiti(0)
        .rsil(2, 1)
        .rfe()
        .memw()
        .nop()
        .rsr(3, 2)
        .wsr(3, 2);
    let esperado: &[&[u8]] = &[
        &[0x22, 0xc3, 0x05],
        &[0x40, 0x23, 0x80],
        &[0x40, 0x23, 0xc0],
        &[0x40, 0x23, 0x10],
        &[0x40, 0x23, 0x20],
        &[0x40, 0x23, 0x30],
        &[0x22, 0xa0, 0x64],
        &[0x22, 0x03, 0x01],
        &[0x22, 0x23, 0x01],
        &[0x22, 0x43, 0x01],
        &[0x22, 0x63, 0x01],
        &[0xb0, 0x23, 0x11],
        &[0x30, 0x25, 0x41],
        &[0x80, 0x00, 0x00],
        &[0xc0, 0x03, 0x00],
        &[0xa0, 0x03, 0x00],
        &[0x00, 0x70, 0x00],
        &[0x20, 0x61, 0x00],
        &[0x00, 0x30, 0x00],
        &[0xc0, 0x20, 0x00],
        &[0xf0, 0x20, 0x00],
        &[0x20, 0x03, 0x03],
        &[0x20, 0x03, 0x13],
    ];
    let juntos: Vec<u8> = esperado.iter().flat_map(|b| b.iter().copied()).collect();
    assert_eq!(m.montar().bytes, juntos);
}

#[test]
fn montador_desvios_e_literais() {
    let base = 0x4010_0000;
    let mut m = Montador::novo(base);
    m.j("a").rotulo("a"); // j .+3
    m.alinhar(4).call0("b").ate(12).rotulo("b"); // call0 .+8 (a partir do call0)
    m.beqz(2, "c").rotulo("c"); // beqz a2, .+3
    m.bne(2, 3, "d").rotulo("d"); // bne a2, a3, .+3
    let p = m.montar();
    assert_eq!(&p.bytes[0..3], [0xc6, 0xff, 0xff]);
    assert_eq!(&p.bytes[4..7], [0x45, 0x00, 0x00]);
    let beqz = p.bytes.len() - 6;
    assert_eq!(&p.bytes[beqz..beqz + 3], [0x16, 0xf2, 0xff]);
    assert_eq!(&p.bytes[beqz + 3..], [0x37, 0x92, 0xff]);

    // l32r a2, .-4 (literal logo antes, alinhado): 21 ff ff
    let mut m = Montador::novo(base);
    m.rotulo("lit2").palavra(0x1234_5678).l32r(2, "lit2");
    let p = m.montar();
    assert_eq!(&p.bytes[4..7], [0x21, 0xff, 0xff]);
}

#[test]
fn montador_confere_com_o_desmontador_do_esp32sim() {
    let mut m = Montador::novo(IRAM_BASE);
    m.movi(2, -5)
        .addi(3, 3, -1)
        .slli(4, 4, 3)
        .rsr(SR_CCOUNT, 5)
        .wsr(SR_CCOMPARE0, 5);
    let p = m.montar();
    let mut nucleo = xtensa_lx7::Lx106::new();
    nucleo.set_pc(IRAM_BASE);
    let mut pc = 0usize;
    let mut texto = Vec::new();
    while pc < p.bytes.len() {
        let mut b = [0u8; 4];
        let n = (p.bytes.len() - pc).min(4);
        b[..n].copy_from_slice(&p.bytes[pc..pc + n]);
        texto.push(nucleo.disasm(IRAM_BASE + pc as u32, b));
        pc += 3;
    }
    assert!(
        texto[0].contains("movi") && texto[0].contains("-5"),
        "{texto:?}"
    );
    assert!(texto[1].contains("addi"), "{texto:?}");
    assert!(texto[2].contains("slli"), "{texto:?}");
    assert!(texto[3].contains("rsr"), "{texto:?}");
    assert!(texto[4].contains("wsr"), "{texto:?}");
}

// ---------------------------------------------------------------------------------------------
// UART0 (TX por polling)
// ---------------------------------------------------------------------------------------------

fn programa_ola() -> Programa {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("uart", UART0), ("msg", DRAM_BASE)], false);
    m.l32r(2, "uart").l32r(3, "msg");
    m.rotulo("laco")
        .l8ui(4, 3, 0)
        .beqz(4, "fim")
        .s32i(4, 2, 0)
        .addi(3, 3, 1)
        .j("laco");
    m.rotulo("fim").waiti(0).j("fim");
    m.montar()
}

const OLA: &[u8] = b"Ola, ESP8266!\n\0";

#[test]
fn hello_uart0() {
    let p = programa_ola();
    let mut mcu = carregar(&p);
    mcu.escrever_memoria(DRAM_BASE, OLA).unwrap();
    assert_eq!(mcu.rodar_por(Duration::from_millis(1)), Estado::Rodando);
    assert_eq!(
        String::from_utf8_lossy(&mcu.uart_saida()),
        "Ola, ESP8266!\n"
    );
    // ficou parado no waiti: o tempo passou e quase nenhuma instrução rodou
    assert_eq!(mcu.tempo_emulado(), Duration::from_millis(1));
    assert!(mcu.instrucoes() < 200, "{}", mcu.instrucoes());
}

#[test]
fn boot_por_imagem_e9() {
    let p = programa_ola();
    let img = Imagem {
        entrada: p.rotulo("inicio"),
        modo_flash: 0,
        tamanho_frequencia: 0x40,
        segmentos: vec![
            Segmento {
                endereco: IRAM_BASE,
                dados: p.bytes.clone(),
            },
            Segmento {
                endereco: DRAM_BASE,
                dados: OLA.to_vec(),
            },
        ],
    };
    let mut mcu = Esp8266::novo();
    let lida = mcu.carregar_imagem(&img.serializar()).unwrap();
    assert_eq!(lida.entrada, p.rotulo("inicio"));
    mcu.rodar_por(Duration::from_millis(1));
    assert_eq!(mcu.uart_saida(), b"Ola, ESP8266!\n");
    // imagem ruim é recusada com motivo
    assert!(matches!(
        mcu.carregar_imagem(&[0xea; 32]),
        Err(ErroMcu::Imagem(_))
    ));
}

#[test]
fn uart_eco_por_polling() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("uart", UART0)], false);
    m.l32r(2, "uart");
    m.rotulo("espera")
        .l32i(3, 2, 0x1c)
        .movi(4, 0xff)
        .and(3, 3, 4)
        .beqz(3, "espera");
    m.l32i(5, 2, 0).s32i(5, 2, 0).j("espera");
    let mut mcu = carregar(&m.montar());
    mcu.uart0_receber(b"abc");
    mcu.rodar_ciclos(2_000);
    assert_eq!(mcu.uart_saida(), b"abc");
    mcu.uart0_receber(b"!");
    mcu.rodar_ciclos(500);
    assert_eq!(mcu.uart_saida(), b"!");
}

#[test]
fn uart_eco_por_interrupcao() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("vec", IRAM_BASE), ("uart", UART0)], true);
    abrir_interrupcoes(&mut m);
    m.l32r(4, "uart");
    m.movi(2, 1).s32i(2, 4, 0x24); // CONF1: limiar de FIFO cheio = 1
    m.movi(2, 1).s32i(2, 4, 0x0c); // INT_ENA: RXFIFO_FULL
    m.movi(2, 1 << 5).wsr(SR_INTENABLE, 2); // interrupção 5 = UART
    m.rotulo("laco").waiti(0).j("laco");
    // tratador: esvazia o FIFO com eco e limpa a interrupção
    m.rotulo("tratador");
    m.rotulo("drena")
        .l32i(5, 4, 0x1c)
        .movi(6, 0xff)
        .and(5, 5, 6)
        .beqz(5, "fim_t");
    m.l32i(5, 4, 0).s32i(5, 4, 0).j("drena");
    m.rotulo("fim_t").movi(5, 0x1ff).s32i(5, 4, 0x10).rfe();
    let mut mcu = carregar(&m.montar());
    mcu.rodar_ciclos(1_000);
    assert!(mcu.uart_saida().is_empty());
    mcu.uart0_receber(b"hi");
    mcu.rodar_ciclos(1_000);
    assert_eq!(mcu.uart_saida(), b"hi");
    assert_eq!(mcu.parada(), None);
}

// ---------------------------------------------------------------------------------------------
// call0, aritmética e memória
// ---------------------------------------------------------------------------------------------

#[test]
fn call0_soma_de_1_a_10() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("dram", DRAM_BASE)], false);
    m.movi(2, 10).call0("soma").l32r(3, "dram").s32i(2, 3, 0);
    m.rotulo("fim").waiti(0).j("fim");
    m.alinhar(4).rotulo("soma");
    m.movi(3, 0);
    m.rotulo("laco")
        .add(3, 3, 2)
        .addi(2, 2, -1)
        .bnez(2, "laco")
        .mov(2, 3)
        .ret();
    let p = m.montar();
    let mut mcu = carregar(&p);
    mcu.rodar_ciclos(1_000);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(55));
    assert_eq!(mcu.registrador(2), 55);
    // a0 guarda o endereço depois do call0, convenção call0 (sem janelas)
    assert!(mcu.registrador(0) > IRAM_BASE && mcu.registrador(0) < p.rotulo("soma"));
    assert_eq!(mcu.parada(), None);
}

// ---------------------------------------------------------------------------------------------
// GPIO + ganchos da ROM (ets_delay_us)
// ---------------------------------------------------------------------------------------------

#[test]
fn pisca_gpio2_com_ets_delay_us() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("gpio", GPIO), ("atraso", 0x4000_2ecc)], false);
    m.l32r(4, "gpio").l32r(5, "atraso");
    m.movi(2, 4).s32i(2, 4, 0x10); // ENABLE_W1TS: GPIO2 saída
    m.rotulo("laco");
    m.movi(2, 4).s32i(2, 4, 0x04); // OUT_W1TS: acende
    m.movi(2, 500).callx0(5); // ets_delay_us(500)
    m.movi(2, 4).s32i(2, 4, 0x08); // OUT_W1TC: apaga
    m.movi(2, 500).callx0(5);
    m.j("laco");
    let mut mcu = carregar(&m.montar());
    mcu.gpio_observar(true);
    mcu.rodar_por(Duration::from_millis(10));
    assert_eq!(mcu.parada(), None);
    let ev = mcu.gpio_eventos();
    // 10 ms com meio período de 500 µs: ~20 mudanças
    assert!((19..=21).contains(&ev.len()), "{} eventos", ev.len());
    for par in ev.windows(2) {
        assert_eq!(par[0].pino, 2);
        assert_ne!(par[0].nivel, par[1].nivel);
        let dt = par[1].ciclo - par[0].ciclo;
        let meio = 500 * CICLOS_POR_SEGUNDO / 1_000_000;
        assert!((meio..meio + 40).contains(&dt), "intervalo {dt} ciclos");
    }
    assert!(ev[0].nivel);
}

#[test]
fn entrada_gpio_vista_pelo_firmware() {
    // lê GPIO_IN e copia o bit 0 para a DRAM
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("gpio", GPIO), ("dram", DRAM_BASE)], false);
    m.l32r(4, "gpio").l32r(5, "dram");
    m.rotulo("laco")
        .l32i(2, 4, 0x18)
        .movi(3, 1)
        .and(2, 2, 3)
        .s32i(2, 5, 0)
        .j("laco");
    let mut mcu = carregar(&m.montar());
    mcu.rodar_ciclos(100);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0));
    mcu.gpio_definir(0, true);
    mcu.rodar_ciclos(100);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(1));
    assert_eq!(mcu.gpio_ler(0), Some(true));
    mcu.gpio_soltar(0);
    mcu.rodar_ciclos(100);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0));
    assert_eq!(mcu.gpio_ler(16), Some(false));
    assert_eq!(mcu.gpio_ler(17), None);
}

#[test]
fn ganchos_memcpy_memset_e_uart_tx() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("dram", DRAM_BASE),
            ("memcpy", 0x4000_18b4),
            ("memset", 0x4000_18a4),
            ("putc", 0x4000_3b30),
            ("freq", 0x4000_2f0c),
        ],
        false,
    );
    m.l32r(6, "dram");
    // memset(dram + 16, 'z', 4)
    m.addi(2, 6, 16)
        .movi(3, i32::from(b'z'))
        .movi(4, 4)
        .l32r(5, "memset")
        .callx0(5);
    // memcpy(dram + 32, dram + 16, 4)
    m.addi(2, 6, 32)
        .addi(3, 6, 16)
        .movi(4, 4)
        .l32r(5, "memcpy")
        .callx0(5);
    // uart_tx_one_char('Q')
    m.movi(2, i32::from(b'Q')).l32r(5, "putc").callx0(5);
    // a7 = ets_get_cpu_frequency()
    m.l32r(5, "freq").callx0(5).mov(7, 2);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    mcu.rodar_ciclos(500);
    assert_eq!(mcu.parada(), None);
    assert_eq!(
        mcu.ler_palavra(DRAM_BASE + 16),
        Some(u32::from_le_bytes(*b"zzzz"))
    );
    assert_eq!(
        mcu.ler_palavra(DRAM_BASE + 32),
        Some(u32::from_le_bytes(*b"zzzz"))
    );
    assert_eq!(mcu.uart_saida(), b"Q");
    assert_eq!(mcu.registrador(7), 80);
}

#[test]
fn rom_sem_gancho_para_dizendo_o_endereco() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("rom", 0x4000_1234)], false);
    m.l32r(5, "rom").callx0(5).nop();
    let mut mcu = carregar(&m.montar());
    assert_eq!(
        mcu.rodar_ciclos(100),
        Estado::Parado(Parada::RomSemGancho {
            endereco: 0x4000_1234,
            nome: None,
        })
    );
    // continua parado
    assert!(matches!(mcu.rodar_ciclos(100), Estado::Parado(_)));
}

// ---------------------------------------------------------------------------------------------
// Interrupções e temporizadores
// ---------------------------------------------------------------------------------------------

#[test]
fn interrupcao_ccompare0_a_cada_1ms() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[("vec", IRAM_BASE), ("dram", DRAM_BASE), ("passo", 80_000)],
        true,
    );
    abrir_interrupcoes(&mut m);
    m.l32r(3, "dram").movi(2, 0).s32i(2, 3, 0);
    m.movi(2, 0x40).wsr(SR_INTENABLE, 2); // interrupção 6 = CCOMPARE0
    m.l32r(4, "passo")
        .rsr(SR_CCOUNT, 2)
        .add(2, 2, 4)
        .wsr(SR_CCOMPARE0, 2);
    m.rotulo("laco").waiti(0).j("laco");
    m.rotulo("tratador");
    m.l32i(5, 3, 0).addi(5, 5, 1).s32i(5, 3, 0);
    m.rsr(SR_CCOMPARE0, 6)
        .add(6, 6, 4)
        .wsr(SR_CCOMPARE0, 6)
        .rfe();
    let mut mcu = carregar(&m.montar());
    mcu.rodar_por(Duration::from_millis(10));
    assert_eq!(mcu.parada(), None);
    let n = mcu.ler_palavra(DRAM_BASE).unwrap();
    assert!((9..=10).contains(&n), "{n} interrupções em 10 ms");
    // o tempo ocioso é pulado: pouquíssimas instruções
    assert!(mcu.instrucoes() < 400, "{}", mcu.instrucoes());
}

#[test]
fn interrupcao_frc1_a_cada_100us() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("vec", IRAM_BASE),
            ("dram", DRAM_BASE),
            ("frc1", FRC1),
            ("carga", 8_000),
        ],
        true,
    );
    abrir_interrupcoes(&mut m);
    m.l32r(3, "dram").movi(2, 0).s32i(2, 3, 0);
    m.l32r(4, "frc1");
    m.movi(2, 0x200).wsr(SR_INTENABLE, 2); // interrupção 9 = FRC1
    m.l32r(2, "carga").s32i(2, 4, 0x00); // T1L
    m.movi(2, 0xc0).s32i(2, 4, 0x08); // T1C: liga + recarga automática
    m.rotulo("laco").waiti(0).j("laco");
    m.rotulo("tratador");
    m.movi(6, 1).s32i(6, 4, 0x0c); // T1I: limpa a causa no timer
    m.movi(6, 0x200).wsr(SR_INTCLEAR, 6); // interrupção por borda: o tratador limpa o INTERRUPT
    m.l32i(5, 3, 0).addi(5, 5, 1).s32i(5, 3, 0).rfe();
    let mut mcu = carregar(&m.montar());
    mcu.rodar_por(Duration::from_millis(10));
    assert_eq!(mcu.parada(), None);
    let n = mcu.ler_palavra(DRAM_BASE).unwrap();
    assert!((99..=100).contains(&n), "{n} interrupções em 10 ms");
    assert!(mcu.instrucoes() < 4_000, "{}", mcu.instrucoes());
}

// ---------------------------------------------------------------------------------------------
// Paradas e ROM do usuário
// ---------------------------------------------------------------------------------------------

#[test]
fn excecao_sem_tratador_para_com_a_causa() {
    // memória zerada: instrução ilegal (causa 0) logo na entrada
    let mut mcu = Esp8266::novo();
    mcu.carregar_programa(IRAM_BASE, &[0, 0, 0, 0], IRAM_BASE)
        .unwrap();
    match mcu.rodar_ciclos(10) {
        Estado::Parado(Parada::Excecao { causa, pc, .. }) => {
            assert_eq!((causa, pc), (0, IRAM_BASE));
        }
        outro => panic!("{outro:?}"),
    }
    assert_eq!(mcu.excecoes(), 1);
}

#[test]
fn escrita_na_flash_e_proibida() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("flash", 0x4020_0000)], false);
    m.l32r(2, "flash").s32i(2, 2, 0);
    let mut mcu = carregar(&m.montar());
    assert!(matches!(
        mcu.rodar_ciclos(50),
        Estado::Parado(Parada::Excecao {
            causa: 29,
            endereco_dado: 0x4020_0000,
            ..
        })
    ));
}

#[test]
fn flash_visivel_na_janela() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[("flash", 0x4020_0000), ("dram", DRAM_BASE)],
        false,
    );
    m.l32r(2, "flash")
        .l32i(3, 2, 4)
        .l32r(4, "dram")
        .s32i(3, 4, 0);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    mcu.carregar_flash(&[0, 0, 0, 0, 0x78, 0x56, 0x34, 0x12]);
    mcu.rodar_ciclos(100);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0x1234_5678));
}

#[test]
fn boot_pela_rom_do_usuario() {
    let mut mcu = Esp8266::novo();
    assert_eq!(mcu.iniciar_pela_rom(), Err(ErroMcu::SemRom));
    // ROM sintética nossa: o vetor de reset (0x80) escreve 'R' na UART0 e espera.
    let mut m = Montador::novo(ROM_BASE);
    m.j("reset")
        .alinhar(4)
        .rotulo("uart")
        .palavra(UART0)
        .ate(0x80)
        .rotulo("reset");
    m.l32r(2, "uart").movi(3, i32::from(b'R')).s32i(3, 2, 0);
    m.rotulo("fim").waiti(0).j("fim");
    let rom = m.montar();
    mcu.carregar_rom(&rom.bytes).unwrap();
    mcu.iniciar_pela_rom().unwrap();
    assert_eq!(mcu.pc(), 0x4000_0080);
    mcu.rodar_ciclos(200);
    assert_eq!(mcu.uart_saida(), b"R");
    assert_eq!(mcu.parada(), None);
    assert_eq!(
        mcu.carregar_rom(&vec![0; 0x2_0000]),
        Err(ErroMcu::RomGrande(0x2_0000))
    );
}

#[test]
fn registradores_nao_modelados_sao_listados() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("reg", 0x6000_0a00)], false);
    m.l32r(2, "reg").l32i(3, 2, 0);
    let mut mcu = carregar(&m.montar());
    mcu.rodar_ciclos(50);
    assert_eq!(mcu.registradores_desconhecidos(), vec![0x6000_0a00]);
}

// ---------------------------------------------------------------------------------------------
// Fase 6 (continuação): ROM mínima, flash SPI/XIP, ELF, imagem do Arduino e o trait comum
// ---------------------------------------------------------------------------------------------

use mcu_esp8266::barramento::FLASH_BASE;
use mcu_esp8266::elf::{Elf, SegmentoElf};
use nucleo::{
    Erro, Estado as EstadoNucleo, Firmware, FormatoFirmware, Instante, Microcontrolador, Nivel,
    PinoId,
};

const SPI0: u32 = 0x6000_0200;

/// Imprime o texto (terminado em zero) do endereço `msg` byte a byte na UART0 e para em `waiti`.
fn programa_imprime(msg: u32) -> Programa {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("uart", UART0), ("msg", msg)], false);
    m.l32r(2, "uart").l32r(3, "msg");
    m.rotulo("laco")
        .l8ui(4, 3, 0)
        .beqz(4, "fim")
        .s32i(4, 2, 0)
        .addi(3, 3, 1)
        .j("laco");
    m.rotulo("fim").waiti(0).j("fim");
    m.montar()
}

#[test]
fn exemplo_pisca_bin_bate_com_o_gerador() {
    let gerado = programas::pisca().serializar();
    assert_eq!(&gerado[..], include_bytes!("../exemplos/pisca.bin"));
}

#[test]
fn exemplo_pisca_sauda_e_pisca_o_led() {
    let mut mcu: Box<dyn Microcontrolador> = Box::new(Esp8266::novo());
    let formato = mcu
        .carregar(Firmware::Arquivo(include_bytes!("../exemplos/pisca.bin")))
        .unwrap();
    assert_eq!(formato, FormatoFirmware::App);
    mcu.observar_pinos(true);
    assert_eq!(
        mcu.executar_ate(Instante::de_ms(2600)),
        EstadoNucleo::Rodando
    );
    let saida = String::from_utf8(mcu.uart_ler(0).unwrap()).unwrap();
    assert_eq!(
        saida,
        "Ola do ESP8266 emulado!\npisca 0\npisca 1\npisca 2\n"
    );
    let ev: Vec<_> = mcu
        .eventos_pino()
        .into_iter()
        .filter(|e| e.pino == PinoId(2))
        .collect();
    // o pino já começa baixo (LED aceso): sobe em 0,5 s, desce em 1 s, sobe em 1,5 s...
    assert_eq!(ev.len(), 5, "{ev:?}");
    assert_eq!(ev[0].nivel, Nivel::Alto);
    assert_eq!(ev[1].nivel, Nivel::Baixo);
    assert!((499..=501).contains(&ev[0].t.desde_inicio().as_millis()));
    let dt = ev[2].t - ev[1].t;
    assert!(
        (499_000..=501_000).contains(&dt.as_micros()),
        "meio período {dt:?}"
    );
}

#[test]
fn ets_printf_formata_na_uart0() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("fmt", DRAM_BASE),
            ("txt", DRAM_BASE + 32),
            ("printf", programas::ETS_PRINTF),
        ],
        false,
    );
    m.l32r(2, "fmt")
        .movi(3, -7)
        .l32r(4, "txt")
        .movi(5, 0xab)
        .l32r(8, "printf")
        .callx0(8)
        .mov(7, 2);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    mcu.escrever_memoria(DRAM_BASE, b"n=%d %s %04x\n\0")
        .unwrap();
    mcu.escrever_memoria(DRAM_BASE + 32, b"ok\0").unwrap();
    mcu.rodar_ciclos(2_000);
    assert_eq!(mcu.parada(), None);
    assert_eq!(String::from_utf8_lossy(&mcu.uart_saida()), "n=-7 ok 00ab\n");
    assert_eq!(mcu.registrador(7), 13);
}

#[test]
fn spiread_spierase_e_spiwrite_pela_rom() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("dram", DRAM_BASE),
            ("ler", 0x4000_4b1c),
            ("escrever", 0x4000_4a4c),
            ("apagar", 0x4000_4a00),
            ("ende", 0x1000),
        ],
        false,
    );
    m.l32r(12, "dram");
    // SPIRead(0x1000, dram, 8)
    m.l32r(2, "ende")
        .mov(3, 12)
        .movi(4, 8)
        .l32r(8, "ler")
        .callx0(8)
        .mov(13, 2);
    // SPIEraseSector(1)
    m.movi(2, 1).l32r(8, "apagar").callx0(8);
    // SPIWrite(0x1000, dram + 16, 4)
    m.l32r(2, "ende")
        .addi(3, 12, 16)
        .movi(4, 4)
        .l32r(8, "escrever")
        .callx0(8);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    let mut flash = vec![0xffu8; 0x2000];
    flash[0x1000..0x1008].copy_from_slice(b"ESP8266!");
    flash[0x1ff0] = 0;
    mcu.carregar_flash(&flash);
    mcu.escrever_memoria(DRAM_BASE + 16, &[0x44, 0x33, 0x22, 0x11])
        .unwrap();
    mcu.rodar_ciclos(2_000);
    assert_eq!(mcu.parada(), None);
    assert_eq!(mcu.registrador(13), 0, "SPIRead devolve OK");
    assert_eq!(
        mcu.ler_palavra(DRAM_BASE),
        Some(u32::from_le_bytes(*b"ESP8"))
    );
    assert_eq!(
        &mcu.flash()[0x1000..0x1008],
        &[0x44, 0x33, 0x22, 0x11, 0xff, 0xff, 0xff, 0xff]
    );
    assert_eq!(mcu.flash()[0x1ff0], 0xff, "o setor inteiro foi apagado");
}

#[test]
fn spi0_por_registradores_le_a_flash() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("spi", SPI0),
            ("dram", DRAM_BASE),
            ("ende", 0x20 | (4 << 24)),
            ("ler", 1 << 31),
        ],
        false,
    );
    m.l32r(2, "spi").l32r(3, "ende").s32i(3, 2, 0x04);
    m.l32r(3, "ler").s32i(3, 2, 0x00);
    m.rotulo("espera").l32i(3, 2, 0x00).bnez(3, "espera");
    m.l32i(4, 2, 0x40).l32r(5, "dram").s32i(4, 5, 0);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    let mut flash = vec![0xffu8; 0x40];
    flash[0x20..0x24].copy_from_slice(&0xcafe_f00du32.to_le_bytes());
    mcu.carregar_flash(&flash);
    mcu.rodar_ciclos(200);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0xcafe_f00d));
}

#[test]
fn cache_read_enable_troca_o_mb_da_janela() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("cache", 0x4000_4678),
            ("flash", FLASH_BASE),
            ("dram", DRAM_BASE),
        ],
        false,
    );
    // Cache_Read_Enable(0, 1, 1): segundo MB da flash na janela
    m.movi(2, 0)
        .movi(3, 1)
        .movi(4, 1)
        .l32r(8, "cache")
        .callx0(8);
    m.l32r(2, "flash")
        .l32i(3, 2, 0)
        .l32r(4, "dram")
        .s32i(3, 4, 0);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    let mut flash = vec![0xffu8; (1 << 20) + 4];
    flash[1 << 20..].copy_from_slice(&0x0bad_cafeu32.to_le_bytes());
    mcu.carregar_flash(&flash);
    mcu.rodar_ciclos(200);
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0x0bad_cafe));
}

#[test]
fn boot_por_elf_com_bss_e_segmento_na_flash() {
    let msg = FLASH_BASE + 0x1_0000;
    let p = programa_imprime(msg);
    let elf = Elf {
        entrada: p.rotulo("inicio"),
        segmentos: vec![
            SegmentoElf {
                endereco: IRAM_BASE,
                dados: p.bytes.clone(),
                tamanho_memoria: p.bytes.len() as u32,
            },
            SegmentoElf {
                endereco: msg,
                dados: b"do ELF\n\0".to_vec(),
                tamanho_memoria: 8,
            },
            SegmentoElf {
                endereco: DRAM_BASE,
                dados: vec![],
                tamanho_memoria: 64,
            },
        ],
    };
    let mut mcu = Esp8266::novo();
    mcu.escrever_memoria(DRAM_BASE, &[0xaa; 4]).unwrap();
    {
        let chip: &mut dyn Microcontrolador = &mut mcu;
        assert_eq!(
            chip.carregar(Firmware::Arquivo(&elf.serializar())),
            Ok(FormatoFirmware::Elf)
        );
        chip.executar_ate(Instante::de_ms(1));
        assert_eq!(chip.uart_ler(0).unwrap(), b"do ELF\n");
    }
    assert_eq!(mcu.ler_palavra(DRAM_BASE), Some(0), ".bss zerado");
    assert_eq!(&mcu.flash()[0x1_0000..0x1_0003], b"do ");
}

#[test]
fn imagem_inteira_do_arduino_da_boot_no_app_sem_o_eboot() {
    // eboot falso em 0 (escreveria 'E'); app em 0x1000 com o texto num segmento XIP.
    let eboot = programa_imprime(DRAM_BASE);
    let img_eboot = Imagem {
        entrada: eboot.rotulo("inicio"),
        modo_flash: 0,
        tamanho_frequencia: 0x40,
        segmentos: vec![
            Segmento {
                endereco: IRAM_BASE,
                dados: eboot.bytes.clone(),
            },
            Segmento {
                endereco: DRAM_BASE,
                dados: b"E\0".to_vec(),
            },
        ],
    };
    // o primeiro segmento do app fica em 0x1010 no arquivo → 0x4020_1010 na janela
    let texto = FLASH_BASE + 0x1010;
    let app = programa_imprime(texto);
    let img_app = Imagem {
        entrada: app.rotulo("inicio"),
        modo_flash: 0,
        tamanho_frequencia: 0x40,
        segmentos: vec![
            Segmento {
                endereco: texto,
                dados: b"app do Arduino\n\0\0\0\0\0".to_vec(),
            },
            Segmento {
                endereco: IRAM_BASE,
                dados: app.bytes.clone(),
            },
        ],
    };
    let mut flash = img_eboot.serializar();
    flash.resize(0x1000, 0xff);
    flash.extend(img_app.serializar());
    let mut mcu = Esp8266::com_placa(mcu_esp8266::placa::ESP01);
    assert_eq!(
        mcu.carregar(Firmware::Arquivo(&flash)),
        Ok(FormatoFirmware::ImagemFlash)
    );
    mcu.executar_ate(Instante::de_ms(1));
    assert_eq!(mcu.uart_ler(0).unwrap(), b"app do Arduino\n");
    // segmento XIP fora do lugar é recusado
    let mut torto = img_app.clone();
    torto.segmentos[0].endereco += 4;
    let mut flash2 = img_eboot.serializar();
    flash2.resize(0x1000, 0xff);
    flash2.extend(torto.serializar());
    assert!(matches!(
        Esp8266::novo().carregar(Firmware::Arquivo(&flash2)),
        Err(Erro::Firmware(m)) if m.contains("janela da flash")
    ));
}

#[test]
fn trait_microcontrolador_do_esp8266() {
    let p = programa_ola();
    let img = Imagem {
        entrada: p.rotulo("inicio"),
        modo_flash: 0,
        tamanho_frequencia: 0x40,
        segmentos: vec![
            Segmento {
                endereco: IRAM_BASE,
                dados: p.bytes.clone(),
            },
            Segmento {
                endereco: DRAM_BASE,
                dados: OLA.to_vec(),
            },
        ],
    }
    .serializar();
    let mut mcu: Box<dyn Microcontrolador> =
        Box::new(Esp8266::com_placa(mcu_esp8266::placa::D1_MINI));
    let info = mcu.info();
    assert_eq!(
        (info.familia, info.chip, info.uarts),
        ("esp8266", "esp8266", 2)
    );
    assert_eq!(info.placa.id, "d1-mini");
    assert_eq!(info.frequencia_hz, 80_000_000);
    assert!(matches!(
        mcu.carregar(Firmware::Arquivo(b"\x02\x00")),
        Err(Erro::Firmware(_))
    ));
    assert!(matches!(
        mcu.carregar(Firmware::Partes {
            bootloader: &[],
            particoes: &[],
            app: &[]
        }),
        Err(Erro::NaoSuportado(_))
    ));
    assert_eq!(
        mcu.carregar(Firmware::Arquivo(&img)),
        Ok(FormatoFirmware::App)
    );
    assert_eq!(mcu.executar_ate(Instante::de_ms(1)), EstadoNucleo::Rodando);
    assert_eq!(mcu.agora(), Instante::de_ms(1));
    assert_eq!(mcu.uart_ler(0).unwrap(), b"Ola, ESP8266!\n");
    assert_eq!(mcu.uart_ler(1).unwrap(), b"");
    assert_eq!(mcu.uart_ler(2), Err(Erro::PortaInexistente(2)));
    assert!(matches!(
        mcu.uart_escrever(1, b"x"),
        Err(Erro::NaoSuportado(_))
    ));
    // depois de rodar, não troca o firmware
    assert!(matches!(
        mcu.carregar(Firmware::Arquivo(&img)),
        Err(Erro::Estado(_))
    ));
    // reset: roda de novo, o relógio segue
    mcu.reset();
    mcu.executar_ate(Instante::de_ms(2));
    assert_eq!(mcu.uart_ler(0).unwrap(), b"Ola, ESP8266!\n");
    assert_eq!(mcu.agora(), Instante::de_ms(2));
    // pinos
    assert_eq!(mcu.pino_ler(PinoId(17)), None);
    assert_eq!(
        mcu.pino_definir(PinoId(17), Nivel::Alto),
        Err(Erro::PinoInexistente(PinoId(17)))
    );
    mcu.observar_pinos(true);
    mcu.pino_definir(PinoId(5), Nivel::Alto).unwrap();
    assert_eq!(mcu.pino_ler(PinoId(5)), Some(Nivel::Alto));
    mcu.pino_soltar(PinoId(5)).unwrap();
    assert_eq!(mcu.pino_ler(PinoId(5)), Some(Nivel::Baixo));
    let ev = mcu.eventos_pino();
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0].t, Instante::de_ms(2));
    assert!(mcu.analogico_definir(PinoId(17), 500).is_err());
    assert_eq!(mcu.analogico_ler(PinoId(17)), None);
}

#[test]
fn gpio16_do_nodemcu_pelo_firmware() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("rtc", 0x6000_0700)], false);
    m.l32r(2, "rtc").movi(3, 1);
    m.s32i(3, 2, 0x74).s32i(3, 2, 0x68); // GP16E = 1, GP16O = 1
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    mcu.gpio_observar(true);
    mcu.rodar_ciclos(100);
    assert_eq!(mcu.gpio_ler(16), Some(true));
    let ev = mcu.gpio_eventos();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].pino, 16);
}

#[test]
fn rom_sem_gancho_diz_o_nome_da_funcao() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(&mut m, &[("rom", 0x4000_0e04)], false);
    m.l32r(5, "rom").callx0(5);
    let mut mcu: Box<dyn Microcontrolador> = Box::new(carregar(&m.montar()));
    match mcu.executar_ate(Instante::de_ms(1)) {
        EstadoNucleo::Parado(msg) => assert!(msg.contains("ets_run"), "{msg}"),
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn ets_delay_us_longo_respeita_o_alvo() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("atraso", programas::ETS_DELAY_US),
            ("putc", 0x4000_3b30),
            ("cem_ms", 100_000),
        ],
        false,
    );
    m.l32r(2, "cem_ms").l32r(8, "atraso").callx0(8);
    m.movi(2, i32::from(b'!')).l32r(8, "putc").callx0(8);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu: Box<dyn Microcontrolador> = Box::new(carregar(&m.montar()));
    mcu.executar_ate(Instante::de_ms(10));
    assert_eq!(mcu.agora(), Instante::de_ms(10));
    assert_eq!(mcu.uart_ler(0).unwrap(), b"");
    mcu.executar_ate(Instante::de_ms(101));
    assert_eq!(mcu.uart_ler(0).unwrap(), b"!");
}

#[test]
fn divisao_de_64_bits_pela_rom() {
    let mut m = Montador::novo(IRAM_BASE);
    esqueleto(
        &mut m,
        &[
            ("udivdi3", 0x4000_d310),
            ("baixo", (1_000_000_000_000u64 & 0xffff_ffff) as u32),
            ("alto", (1_000_000_000_000u64 >> 32) as u32),
            ("udivsi3", 0x4000_e21c),
        ],
        false,
    );
    m.l32r(2, "baixo").l32r(3, "alto").movi(4, 1000).movi(5, 0);
    m.l32r(8, "udivdi3").callx0(8).mov(12, 2).mov(13, 3);
    m.movi(2, 100)
        .movi(3, 7)
        .l32r(8, "udivsi3")
        .callx0(8)
        .mov(14, 2);
    m.rotulo("fim").waiti(0).j("fim");
    let mut mcu = carregar(&m.montar());
    mcu.rodar_ciclos(500);
    assert_eq!(mcu.parada(), None);
    assert_eq!(mcu.registrador(12), 1_000_000_000);
    assert_eq!(mcu.registrador(13), 0);
    assert_eq!(mcu.registrador(14), 14);
}
