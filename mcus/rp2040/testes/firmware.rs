//! Firmware real: binários compilados com o rp2040-hal 0.12 (Rust, `thumbv6m-none-eabi`) a partir
//! de `firmware/` e guardados em `dados/firmware/` (ELF sem símbolos). Rodam do jeito que sairiam
//! para a placa: boot2 genérico (03h) na flash, tabela de vetores em 0x10000100, relógios por
//! XOSC + PLL, periféricos pelo HAL.
//!
//! O teste da bootrom real roda só se o `b2.elf` estiver na pasta de dados (ou em
//! `$EMULADOR_ROM_DIR`), ou com `EMULADOR_TESTE_BOOTROM=1` (aí baixa).

use mcu_rp2040::gpio::{EstadoPino, EventoPino};
use mcu_rp2040::{bootrom, EstadoNucleo1, Parada, Rp2040};

const PS_MS: u64 = 1_000_000_000;

const PISCA: &[u8] = include_bytes!("../dados/firmware/pisca.elf");
const SERIAL: &[u8] = include_bytes!("../dados/firmware/serial.elf");
const WS2812: &[u8] = include_bytes!("../dados/firmware/ws2812.elf");
/// O mesmo WS2812 com os intrínsecos do rp2040-hal na ROM (`ctz` etc.): só roda com a bootrom.
const WS2812_ROM: &[u8] = include_bytes!("../dados/firmware/ws2812-rom.elf");
const NUCLEOS: &[u8] = include_bytes!("../dados/firmware/nucleos.elf");

fn pico(elf: &[u8]) -> Rp2040 {
    let mut p = Rp2040::novo();
    p.carregar_elf(elf).unwrap();
    p.reiniciar().unwrap();
    p
}

fn bordas(ev: &[EventoPino], pino: u8) -> Vec<(u64, EstadoPino)> {
    ev.iter()
        .filter(|e| e.pino == pino)
        .map(|e| (e.tempo_ps, e.estado))
        .collect()
}

fn conferir_pisca(p: &mut Rp2040) {
    let r = p.executar_ate_ps(55 * PS_MS);
    assert_eq!(r, Parada::Tempo);
    let ev = p.tomar_eventos_pino();
    let b = bordas(&ev, 25);
    let subidas: Vec<u64> = b
        .iter()
        .filter(|(_, e)| *e == EstadoPino::Alto)
        .map(|(t, _)| *t)
        .collect();
    assert!(subidas.len() >= 2, "LED não piscou: {b:?}");
    for w in subidas.windows(2) {
        let periodo = w[1] - w[0];
        // 10 ms aceso + 10 ms apagado pelo TIMER (µs inteiros: cada espera pode sair até 1 µs
        // antes), mais o tempo do laço
        assert!(
            (20 * PS_MS - 2_000_000..20 * PS_MS + PS_MS / 10).contains(&periodo),
            "período {periodo} ps"
        );
    }
}

#[test]
fn pisca_do_rp2040_hal() {
    let mut p = pico(PISCA);
    conferir_pisca(&mut p);
    assert_eq!(p.bus.clk_sys, 125_000_000, "PLL a 125 MHz pelo HAL");
}

#[test]
fn serial_do_rp2040_hal() {
    let mut p = pico(SERIAL);
    p.executar_ate_ps(5 * PS_MS);
    let texto = String::from_utf8(p.uart_saida(0)).unwrap();
    assert_eq!(texto, "Ola do Pico (rp2040-hal)\r\n");
    for b in b"oi" {
        p.uart_receber(0, *b);
    }
    let t = p.tempo_ps();
    p.executar_ate_ps(t + PS_MS);
    assert_eq!(p.uart_saida(0), b"OI");
    // o TX (GPIO0) fica em repouso alto com a função UART
    assert_eq!(p.estado_pino(0), Some(EstadoPino::Alto));
}

#[test]
fn ws2812_por_pio_do_rp2040_hal() {
    let mut p = pico(WS2812);
    conferir_ws2812(&mut p, 3);
}

fn conferir_ws2812(p: &mut Rp2040, ms: u64) {
    p.executar_ate_ps(ms * PS_MS);
    let ev = p.tomar_eventos_pino();
    let mut pulsos = Vec::new();
    let mut subida = None;
    for (t, e) in bordas(&ev, 16) {
        match e {
            EstadoPino::Alto => subida = Some(t),
            EstadoPino::Baixo => {
                if let Some(s) = subida.take() {
                    pulsos.push(t - s);
                }
            }
            _ => {}
        }
    }
    assert_eq!(pulsos.len(), 72, "3 pixels de 24 bits");
    let bits: Vec<bool> = pulsos.iter().map(|l| *l > 600_000).collect();
    let cores: Vec<u32> = bits
        .chunks(24)
        .map(|c| c.iter().fold(0, |v, b| (v << 1) | u32::from(*b)))
        .collect();
    // GRB: vermelho, verde, azul
    assert_eq!(cores, vec![0x00ff00, 0xff0000, 0x0000ff]);
}

#[test]
fn dois_nucleos_do_rp2040_hal() {
    let mut p = pico(NUCLEOS);
    p.executar_ate_ps(10 * PS_MS);
    let texto = String::from_utf8(p.uart_saida(0)).unwrap();
    assert_eq!(texto, "nucleo1: 2 3 4 5 6\r\n");
    assert_eq!(p.nucleo1, EstadoNucleo1::Rodando);
}

/// Pico com a bootrom real, se ela estiver no disco (ou com `EMULADOR_TESTE_BOOTROM=1`, que
/// baixa). Sem ela, `None` e o teste é pulado.
fn pico_com_bootrom(elf: &[u8]) -> Option<Rp2040> {
    let baixar = std::env::var_os("EMULADOR_TESTE_BOOTROM").is_some();
    if bootrom::localizar().is_none() && !baixar {
        eprintln!("bootrom b2 não encontrada: teste pulado (EMULADOR_TESTE_BOOTROM=1 baixa)");
        return None;
    }
    let imagem = bootrom::obter(baixar).expect("bootrom");
    let mut p = Rp2040::novo();
    p.carregar_bootrom(&imagem, Some(bootrom::SHA256_IMAGEM))
        .unwrap();
    p.carregar_elf(elf).unwrap();
    p.reiniciar().unwrap();
    Some(p)
}

#[test]
fn boot_pela_bootrom_real() {
    let Some(mut p) = pico_com_bootrom(PISCA) else {
        return;
    };
    assert_eq!(p.cpu.pc() >> 14, 0, "começa na bootrom");
    conferir_pisca(&mut p);
    // a bootrom deixou o núcleo 1 dormindo no laço de espera dele
    assert_eq!(p.nucleo1, EstadoNucleo1::Rodando);
    assert!(p.cpu1.pc() < 0x4000, "núcleo 1 ainda na bootrom");
}

#[test]
fn dois_nucleos_com_a_bootrom_real() {
    let Some(mut p) = pico_com_bootrom(NUCLEOS) else {
        return;
    };
    p.executar_ate_ps(15 * PS_MS);
    let texto = String::from_utf8(p.uart_saida(0)).unwrap();
    assert_eq!(texto, "nucleo1: 2 3 4 5 6\r\n");
}

#[test]
fn ws2812_com_funcoes_da_rom() {
    let Some(mut p) = pico_com_bootrom(WS2812_ROM) else {
        return;
    };
    // a bootrom roda a 6,5 MHz (ROSC) até o boot2: uns 8 ms antes do aplicativo
    conferir_ws2812(&mut p, 15);
}

#[test]
fn sem_bootrom_funcao_da_rom_vira_hardfault() {
    // documenta o limite: sem a bootrom, a tabela de funções da ROM está zerada
    let mut p = pico(WS2812_ROM);
    p.executar_ate_ps(3 * PS_MS);
    assert!(p.tomar_eventos_pino().iter().all(|e| e.pino != 16));
    assert_eq!(p.cpu.ipsr, 3, "parado no HardFault");
}
