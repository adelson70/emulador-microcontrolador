//! Programas de exemplo montados à mão (código nosso), usados nos testes e em `exemplos/`.
#![allow(dead_code)]

use crate::montador::Montador;
use mcu_esp8266::barramento::{DRAM_BASE, IRAM_BASE};
use mcu_esp8266::imagem::{Imagem, Segmento};

pub const ETS_PRINTF: u32 = 0x4000_24cc;
pub const ETS_DELAY_US: u32 = 0x4000_2ecc;
pub const GPIO: u32 = 0x6000_0300;

pub const SAUDACAO: &[u8] = b"Ola do ESP8266 emulado!\n\0";
pub const FORMATO_PISCA: &[u8] = b"pisca %d\n\0";

/// `exemplos/pisca.bin`: saúda pela UART0 (`ets_printf`) e pisca o LED do GPIO2 (ativo em
/// nível baixo, como no NodeMCU e no D1 mini) a cada 500 ms, contando as piscadas.
pub fn pisca() -> Imagem {
    let fmt = DRAM_BASE + SAUDACAO.len() as u32;
    let mut m = Montador::novo(IRAM_BASE);
    m.j("inicio").alinhar(4);
    for (nome, v) in [
        ("printf", ETS_PRINTF),
        ("atraso", ETS_DELAY_US),
        ("gpio", GPIO),
        ("ola", DRAM_BASE),
        ("fmt", fmt),
        ("meio", 500_000),
    ] {
        m.rotulo(nome).palavra(v);
    }
    m.alinhar(4).rotulo("inicio");
    m.l32r(2, "ola").l32r(8, "printf").callx0(8);
    m.l32r(13, "gpio");
    m.movi(2, 4).s32i(2, 13, 0x10); // GPIO2 como saída
    m.movi(12, 0);
    m.rotulo("laco");
    m.movi(2, 4).s32i(2, 13, 0x08); // nível baixo: LED aceso
    m.l32r(2, "fmt").mov(3, 12).l32r(8, "printf").callx0(8);
    m.l32r(2, "meio").l32r(8, "atraso").callx0(8);
    m.movi(2, 4).s32i(2, 13, 0x04); // nível alto: LED apagado
    m.l32r(2, "meio").l32r(8, "atraso").callx0(8);
    m.addi(12, 12, 1).j("laco");
    let p = m.montar();
    let mut dados = SAUDACAO.to_vec();
    dados.extend_from_slice(FORMATO_PISCA);
    Imagem {
        entrada: p.rotulo("inicio"),
        modo_flash: 0,            // QIO
        tamanho_frequencia: 0x40, // 4 MB, 40 MHz
        segmentos: vec![
            Segmento {
                endereco: IRAM_BASE,
                dados: p.bytes,
            },
            Segmento {
                endereco: DRAM_BASE,
                dados,
            },
        ],
    }
}
