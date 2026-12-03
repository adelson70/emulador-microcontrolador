//! Serviços mínimos da ROM do ESP8266, feitos em Rust (boot direto, sem a ROM de máscara).
//!
//! A ROM do ESP8266 não é distribuída pela Espressif com licença que permita baixar e usar (não
//! está no `esp-rom-elfs`, que traz só os chips ESP32). Então, sem ROM fornecida pelo usuário,
//! uma chamada a `0x4000_xxxx` cai aqui: se o endereço é de uma função que sabemos fazer, o
//! gancho faz o trabalho e volta (`ret`); senão a execução para dizendo o nome da função.
//!
//! Endereços: mapa de símbolos da ROM (`eagle.rom.addr.v6.ld`, SDK NONOS 3.x, como vem no núcleo
//! Arduino ESP8266). São fatos sobre o chip; o arquivo não foi copiado, só os endereços das
//! funções abaixo. Comportamento: o documentado nas APIs do SDK, não comparado com o chip real.

use crate::barramento::{FLASH_JANELA, ROM_BASE};
use crate::flash::{self, BLOCO, SETOR};
use crate::perifericos::CICLOS_POR_SEGUNDO;
use crate::Esp8266;
use emu_core::{Bus, Core};

/// O que cada gancho faz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gancho {
    AtrasoUs,
    FrequenciaMhz,
    AtualizarFrequencia,
    Putc,
    UartRx,
    UartDivModify,
    Memcpy,
    Memmove,
    Memset,
    Memcmp,
    Bzero,
    Strlen,
    Strcmp,
    Strncmp,
    Strcpy,
    Strncpy,
    DivSi,
    UdivSi,
    UmodSi,
    MulDi,
    DivDi,
    UdivDi,
    UmodDi,
    Printf,
    NadaZero,
    IsrMask,
    IsrUnmask,
    IntsOn,
    IntsOff,
    IntClear,
    Ccount,
    SpiRead,
    SpiWrite,
    SpiApagarSetor,
    SpiApagarBloco,
    SpiApagarChip,
    CacheLiga,
    CacheDesliga,
    MotivoReset,
}

use Gancho as G;

/// Funções da ROM com gancho.
pub(crate) const GANCHOS: &[(u32, &str, Gancho)] = &[
    (0x4000_2ecc, "ets_delay_us", G::AtrasoUs),
    (0x4000_2f0c, "ets_get_cpu_frequency", G::FrequenciaMhz),
    (
        0x4000_2f04,
        "ets_update_cpu_frequency",
        G::AtualizarFrequencia,
    ),
    (0x4000_2be8, "ets_putc", G::Putc),
    (0x4000_3b30, "uart_tx_one_char", G::Putc),
    (0x4000_3b8c, "uart_rx_one_char", G::UartRx),
    (0x4000_39d8, "uart_div_modify", G::UartDivModify),
    (0x4000_18b4, "ets_memcpy", G::Memcpy),
    (0x4000_df48, "memcpy", G::Memcpy),
    (0x4000_e04c, "memmove", G::Memmove),
    (0x4000_18a4, "ets_memset", G::Memset),
    (0x4000_e190, "memset", G::Memset),
    (0x4000_dea8, "memcmp", G::Memcmp),
    (0x4000_de84, "bzero", G::Bzero),
    (0x4000_2ae8, "ets_bzero", G::Bzero),
    (0x4000_bf4c, "strlen", G::Strlen),
    (0x4000_2ac8, "ets_strlen", G::Strlen),
    (0x4000_bdc8, "strcmp", G::Strcmp),
    (0x4000_bfa8, "strncmp", G::Strncmp),
    (0x4000_bec8, "strcpy", G::Strcpy),
    (0x4000_c0a0, "strncpy", G::Strncpy),
    (0x4000_dc88, "__divsi3", G::DivSi),
    (0x4000_e21c, "__udivsi3", G::UdivSi),
    (0x4000_e268, "__umodsi3", G::UmodSi),
    (0x4000_0650, "__muldi3", G::MulDi),
    (0x4000_ce60, "__divdi3", G::DivDi),
    (0x4000_d310, "__udivdi3", G::UdivDi),
    (0x4000_d770, "__umoddi3", G::UmodDi),
    (0x4000_24cc, "ets_printf", G::Printf),
    (0x4000_242c, "ets_install_putc1", G::NadaZero),
    (0x4000_2438, "ets_install_uart_printf", G::NadaZero),
    (0x4000_30f0, "ets_wdt_disable", G::NadaZero),
    (0x4000_2fa0, "ets_wdt_enable", G::NadaZero),
    (0x4000_3170, "ets_wdt_init", G::NadaZero),
    (0x4000_3158, "ets_wdt_restore", G::NadaZero),
    (0x4000_72d8, "rom_i2c_writeReg", G::NadaZero),
    (0x4000_730c, "rom_i2c_writeReg_Mask", G::NadaZero),
    (0x4000_7268, "rom_i2c_readReg", G::NadaZero),
    (0x4000_729c, "rom_i2c_readReg_Mask", G::NadaZero),
    (0x4000_0f98, "ets_isr_mask", G::IsrMask),
    (0x4000_0fa8, "ets_isr_unmask", G::IsrUnmask),
    (0x4000_bd84, "_xtos_ints_on", G::IntsOn),
    (0x4000_bda4, "_xtos_ints_off", G::IntsOff),
    (0x4000_dd60, "xthal_set_intclear", G::IntClear),
    (0x4000_dd38, "xthal_get_ccount", G::Ccount),
    (0x4000_4b1c, "SPIRead", G::SpiRead),
    (0x4000_4a4c, "SPIWrite", G::SpiWrite),
    (0x4000_4a00, "SPIEraseSector", G::SpiApagarSetor),
    (0x4000_49b4, "SPIEraseBlock", G::SpiApagarBloco),
    (0x4000_4984, "SPIEraseChip", G::SpiApagarChip),
    (0x4000_4878, "SPIUnlock", G::NadaZero),
    (0x4000_448c, "Wait_SPI_Idle", G::NadaZero),
    (0x4000_4678, "Cache_Read_Enable", G::CacheLiga),
    (0x4000_47f0, "Cache_Read_Disable", G::CacheDesliga),
    (0x4000_25e0, "rtc_get_reset_reason", G::MotivoReset),
];

/// Funções da ROM sem gancho, só para dizer o nome quando o firmware as chama.
const SEM_GANCHO: &[(u32, &str)] = &[
    (0x4000_0000, "vetores da ROM"),
    (0x4000_0080, "_ResetVector"),
    (0x4000_048c, "_xtos_l1int_handler"),
    (0x4000_0e04, "ets_run"),
    (0x4000_0dd0, "ets_task"),
    (0x4000_0e24, "ets_post"),
    (0x4000_0dc0, "ets_set_idle_cb"),
    (0x4000_0f88, "ets_isr_attach"),
    (0x4000_bd70, "_xtos_set_interrupt_handler"),
    (0x4000_bd28, "_xtos_set_interrupt_handler_arg"),
    (0x4000_0454, "_xtos_set_exception_handler"),
    (0x4000_2cc4, "ets_timer_arm"),
    (0x4000_2d40, "ets_timer_disarm"),
    (0x4000_2c48, "ets_timer_setfn"),
    (0x4000_2e68, "ets_timer_init"),
    (0x4000_2da8, "ets_timer_handler_isr"),
    (0x4000_1f00, "ets_vprintf"),
    (0x4000_2544, "ets_uart_printf"),
    (0x4000_3a14, "Uart_Init"),
    (0x4000_4c2c, "SPIParamCfg"),
    (0x4000_48a8, "SPILock"),
    (0x4000_43c8, "SPI_read_status"),
    (0x4000_9818, "MD5Init"),
    (0x4000_9834, "MD5Update"),
    (0x4000_9900, "MD5Final"),
];

pub(crate) fn gancho(endereco: u32) -> Option<Gancho> {
    GANCHOS.iter().find(|g| g.0 == endereco).map(|&(_, _, g)| g)
}

/// Nome da função da ROM nesse endereço, se conhecido.
pub fn nome(endereco: u32) -> Option<&'static str> {
    GANCHOS
        .iter()
        .map(|&(a, n, _)| (a, n))
        .chain(SEM_GANCHO.iter().copied())
        .find(|&(a, _)| a == endereco)
        .map(|(_, n)| n)
}

/// O endereço está na região da ROM de máscara?
pub fn eh_rom(endereco: u32) -> bool {
    endereco & 0xffff_0000 == ROM_BASE
}

// Registradores especiais usados pelos ganchos.
const SR_INTCLEAR: u32 = 227;
const SR_INTENABLE: u32 = 228;
const SR_CCOUNT: u32 = 234;

/// `SPI_FLASH_RESULT_OK` / `SPI_FLASH_RESULT_ERR`.
const SPI_OK: u32 = 0;
const SPI_ERRO: u32 = 1;

impl Esp8266 {
    fn ler8(&mut self, a: u32) -> u8 {
        self.barramento.read8(a).unwrap_or(0)
    }

    fn escrever8(&mut self, a: u32, v: u8) {
        let _ = self.barramento.write8(a, v);
    }

    /// Texto terminado em zero (no máximo 4 KB, para não travar em memória sem zero).
    fn ler_texto(&mut self, a: u32) -> Vec<u8> {
        let mut t = Vec::new();
        for i in 0..4096 {
            let b = self.ler8(a.wrapping_add(i));
            if b == 0 {
                break;
            }
            t.push(b);
        }
        t
    }

    /// Argumento `n` (0 = a2) de uma função variádica call0: a2..a7, depois a pilha (`a1`).
    fn argumento(&mut self, n: u32) -> u32 {
        if n < 6 {
            self.nucleo.get_ar(2 + n as u8)
        } else {
            let sp = self.nucleo.get_ar(1);
            self.barramento
                .read32(sp.wrapping_add(4 * (n - 6)))
                .unwrap_or(0)
        }
    }

    /// Executa o gancho do endereço `pc` (na ROM) e volta ao chamador. Para se não houver gancho.
    pub(crate) fn gancho_rom(&mut self, pc: u32) {
        let Some(g) = gancho(pc) else {
            self.parada = Some(crate::Parada::RomSemGancho {
                endereco: pc,
                nome: nome(pc),
            });
            return;
        };
        let a = |s: &Self, n: u8| s.nucleo.get_ar(n);
        let (a2, a3, a4) = (a(self, 2), a(self, 3), a(self, 4));
        let mut custo = 4u64; // chamada + retorno
        let mut alto: Option<u32> = None; // a3, para retornos de 64 bits
        let retorno = match g {
            G::AtrasoUs => {
                self.ocupado_ate = self.ciclos + u64::from(a2) * CICLOS_POR_SEGUNDO / 1_000_000;
                0
            }
            G::FrequenciaMhz => self.mhz_informado,
            G::AtualizarFrequencia => {
                self.mhz_informado = a2;
                0
            }
            G::Putc => {
                self.barramento.perifericos.uart[0].transmitir(a2 as u8);
                0
            }
            G::UartRx => match self.barramento.perifericos.uart[0].tirar() {
                Some(b) => {
                    self.escrever8(a2, b);
                    0
                }
                None => 1,
            },
            G::UartDivModify => {
                if let Some(u) = self.barramento.perifericos.uart.get_mut(a2 as usize) {
                    u.definir_divisor(a3);
                }
                0
            }
            G::Memcpy | G::Memmove => {
                let dados: Vec<u8> = (0..a4).map(|i| self.ler8(a3.wrapping_add(i))).collect();
                for (i, b) in dados.into_iter().enumerate() {
                    self.escrever8(a2.wrapping_add(i as u32), b);
                }
                custo += u64::from(a4);
                a2
            }
            G::Memset => {
                for i in 0..a4 {
                    self.escrever8(a2.wrapping_add(i), a3 as u8);
                }
                custo += u64::from(a4);
                a2
            }
            G::Bzero => {
                for i in 0..a3 {
                    self.escrever8(a2.wrapping_add(i), 0);
                }
                custo += u64::from(a3);
                0
            }
            G::Memcmp => {
                let mut r = 0i32;
                for i in 0..a4 {
                    let (x, y) = (self.ler8(a2.wrapping_add(i)), self.ler8(a3.wrapping_add(i)));
                    if x != y {
                        r = i32::from(x) - i32::from(y);
                        break;
                    }
                }
                custo += u64::from(a4);
                r as u32
            }
            G::Strlen => {
                let n = self.ler_texto(a2).len() as u32;
                custo += u64::from(n);
                n
            }
            G::Strcmp | G::Strncmp => {
                let limite = if g == G::Strncmp { a4 } else { u32::MAX };
                let mut r = 0i32;
                let mut i = 0;
                while i < limite {
                    let (x, y) = (self.ler8(a2.wrapping_add(i)), self.ler8(a3.wrapping_add(i)));
                    if x != y || x == 0 {
                        r = i32::from(x) - i32::from(y);
                        break;
                    }
                    i += 1;
                }
                custo += u64::from(i);
                r as u32
            }
            G::Strcpy => {
                let t = self.ler_texto(a3);
                for (i, &b) in t.iter().chain(&[0]).enumerate() {
                    self.escrever8(a2.wrapping_add(i as u32), b);
                }
                custo += t.len() as u64;
                a2
            }
            G::Strncpy => {
                let t = self.ler_texto(a3);
                for i in 0..a4 {
                    let b = t.get(i as usize).copied().unwrap_or(0);
                    self.escrever8(a2.wrapping_add(i), b);
                }
                custo += u64::from(a4);
                a2
            }
            G::DivSi => (a2 as i32).checked_div(a3 as i32).unwrap_or(0) as u32,
            G::UdivSi => a2.checked_div(a3).unwrap_or(0),
            G::UmodSi => a2.checked_rem(a3).unwrap_or(0),
            G::MulDi | G::DivDi | G::UdivDi | G::UmodDi => {
                let x = u64::from(a2) | (u64::from(a3) << 32);
                let y = u64::from(a4) | (u64::from(a(self, 5)) << 32);
                let r = match g {
                    G::MulDi => x.wrapping_mul(y),
                    G::DivDi => (x as i64).checked_div(y as i64).unwrap_or(0) as u64,
                    G::UdivDi => x.checked_div(y).unwrap_or(0),
                    _ => x.checked_rem(y).unwrap_or(0),
                };
                alto = Some((r >> 32) as u32);
                custo += 40;
                r as u32
            }
            G::Printf => {
                let fmt = self.ler_texto(a2);
                let mut n = 1;
                let texto = formatar(
                    &fmt,
                    |e: &mut Self, s| e.ler_texto(s),
                    self,
                    |e| {
                        let v = e.argumento(n);
                        n += 1;
                        v
                    },
                );
                custo += texto.len() as u64 * 10;
                for &b in &texto {
                    self.barramento.perifericos.uart[0].transmitir(b);
                }
                texto.len() as u32
            }
            G::NadaZero => 0,
            G::IsrMask | G::IsrUnmask | G::IntsOn | G::IntsOff => {
                let antes = self.nucleo.read_sr(SR_INTENABLE).unwrap_or(0);
                let novo = if matches!(g, G::IsrMask | G::IntsOff) {
                    antes & !a2
                } else {
                    antes | a2
                };
                self.nucleo.write_sr(SR_INTENABLE, novo);
                antes
            }
            G::IntClear => {
                self.nucleo.write_sr(SR_INTCLEAR, a2);
                0
            }
            G::Ccount => self.nucleo.read_sr(SR_CCOUNT).unwrap_or(0),
            G::SpiRead => {
                let tam = self.barramento.flash.len();
                match (a2 as usize).checked_add(a4 as usize) {
                    Some(fim) if fim <= tam => {
                        let dados = self.barramento.flash[a2 as usize..fim].to_vec();
                        for (i, b) in dados.into_iter().enumerate() {
                            self.escrever8(a3.wrapping_add(i as u32), b);
                        }
                        custo += u64::from(a4) * 2;
                        SPI_OK
                    }
                    _ => SPI_ERRO,
                }
            }
            G::SpiWrite => {
                let dados: Vec<u8> = (0..a4).map(|i| self.ler8(a3.wrapping_add(i))).collect();
                custo += u64::from(a4) * 2;
                if flash::programar(&mut self.barramento.flash, a2 as usize, &dados) {
                    self.barramento.spi.alterada = true;
                    SPI_OK
                } else {
                    SPI_ERRO
                }
            }
            G::SpiApagarSetor | G::SpiApagarBloco => {
                let tam = if g == G::SpiApagarSetor { SETOR } else { BLOCO };
                let ok = (a2 as usize)
                    .checked_mul(tam)
                    .is_some_and(|e| flash::apagar(&mut self.barramento.flash, e, tam));
                self.barramento.spi.alterada |= ok;
                if ok {
                    SPI_OK
                } else {
                    SPI_ERRO
                }
            }
            G::SpiApagarChip => {
                self.barramento.flash.fill(0xff);
                self.barramento.spi.alterada = true;
                SPI_OK
            }
            G::CacheLiga => {
                // Cache_Read_Enable(odd_even, mb_count, _): escolhe qual MB aparece na janela.
                let pagina = (((a2 & 1) * 2 + (a3 & 1)) as usize) * FLASH_JANELA;
                self.barramento.pagina_flash = if pagina < self.barramento.flash.len() {
                    pagina
                } else {
                    0
                };
                self.barramento.cache_ligado = true;
                0
            }
            G::CacheDesliga => {
                self.barramento.cache_ligado = false;
                0
            }
            G::MotivoReset => self.motivo_reset,
        };
        if let Some(v) = alto {
            self.nucleo.set_ar(3, v);
        }
        self.nucleo.return_from_stub(&mut self.barramento, retorno);
        // `return_from_stub` já cobrou 1 ciclo.
        self.passar(custo.saturating_sub(1).max(1));
    }
}

/// `printf` mínimo da ROM: `%d %i %u %x %X %c %s %p %%`, com largura, `0` e `-`; `l` é ignorado.
fn formatar<E>(
    fmt: &[u8],
    mut texto: impl FnMut(&mut E, u32) -> Vec<u8>,
    e: &mut E,
    mut proximo: impl FnMut(&mut E) -> u32,
) -> Vec<u8> {
    let mut o = Vec::new();
    let mut i = 0;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            o.push(c);
            continue;
        }
        let mut esquerda = false;
        let mut zero = false;
        while let Some(&f) = fmt.get(i) {
            match f {
                b'-' => esquerda = true,
                b'0' => zero = true,
                _ => break,
            }
            i += 1;
        }
        let mut largura = 0usize;
        while let Some(d) = fmt.get(i).filter(|d| d.is_ascii_digit()) {
            largura = largura * 10 + usize::from(d - b'0');
            i += 1;
        }
        while fmt.get(i) == Some(&b'l') {
            i += 1;
        }
        let Some(&conv) = fmt.get(i) else { break };
        i += 1;
        let campo: Vec<u8> = match conv {
            b'd' | b'i' => (proximo(e) as i32).to_string().into_bytes(),
            b'u' => proximo(e).to_string().into_bytes(),
            b'x' => format!("{:x}", proximo(e)).into_bytes(),
            b'X' => format!("{:X}", proximo(e)).into_bytes(),
            b'p' => format!("0x{:08x}", proximo(e)).into_bytes(),
            b'c' => vec![proximo(e) as u8],
            b's' => {
                let p = proximo(e);
                texto(e, p)
            }
            b'%' => vec![b'%'],
            outro => vec![b'%', outro],
        };
        let falta = largura.saturating_sub(campo.len());
        if esquerda {
            o.extend_from_slice(&campo);
            o.extend(std::iter::repeat_n(b' ', falta));
        } else if zero && !matches!(conv, b's' | b'c') {
            let (sinal, resto) = match campo.split_first() {
                Some((b'-', r)) => (Some(b'-'), r),
                _ => (None, &campo[..]),
            };
            o.extend(sinal);
            o.extend(std::iter::repeat_n(b'0', falta));
            o.extend_from_slice(resto);
        } else {
            o.extend(std::iter::repeat_n(b' ', falta));
            o.extend_from_slice(&campo);
        }
    }
    o
}

#[cfg(test)]
mod testes {
    use super::*;

    fn fmt(f: &str, args: &[u32]) -> String {
        let mut it = args.iter().copied();
        let mut nada = ();
        let o = formatar(
            f.as_bytes(),
            |_: &mut (), _| b"txt".to_vec(),
            &mut nada,
            |_| it.next().unwrap_or(0),
        );
        String::from_utf8(o).unwrap()
    }

    #[test]
    fn printf_minimo() {
        assert_eq!(fmt("n=%d!", &[(-5i32) as u32]), "n=-5!");
        assert_eq!(fmt("%04x|%-3u|%3d", &[0xab, 7, 42]), "00ab|7  | 42");
        assert_eq!(fmt("%s %c %%", &[0, b'z' as u32]), "txt z %");
        assert_eq!(fmt("%05d", &[(-12i32) as u32]), "-0012");
        assert_eq!(fmt("%lu %p", &[3, 0x4010_0000]), "3 0x40100000");
    }

    #[test]
    fn nomes_da_rom() {
        assert_eq!(nome(0x4000_2ecc), Some("ets_delay_us"));
        assert_eq!(nome(0x4000_0e04), Some("ets_run"));
        assert_eq!(nome(0x4000_1234), None);
        assert!(gancho(0x4000_0e04).is_none());
        // sem endereços repetidos
        let mut todos: Vec<u32> = GANCHOS.iter().map(|g| g.0).collect();
        todos.extend(SEM_GANCHO.iter().map(|g| g.0));
        let n = todos.len();
        todos.sort_unstable();
        todos.dedup();
        assert_eq!(todos.len(), n);
    }
}
