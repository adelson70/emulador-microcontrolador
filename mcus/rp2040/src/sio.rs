//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/sio.ts`. Copyright (c) 2021 Uri Shaked.
//!
//! SIO: GPIO rápido, divisor por hardware, spinlocks, interpoladores e os FIFOs entre núcleos.
//! O rp2040js não tem o segundo núcleo: CPUID por núcleo, os dois FIFOs de 8 palavras, o
//! divisor e os interpoladores por núcleo e o lançador (a espera da bootrom no núcleo 1) são
//! código nosso, escrito a partir do datasheet (seção 2.3.1) e do protocolo do pico-sdk.

use crate::interpolador::Interpolador;
use std::collections::VecDeque;

pub const MASCARA_GPIO: u32 = 0x3fff_ffff;
/// Profundidade de cada FIFO entre núcleos.
pub const FIFO_PROFUNDIDADE: usize = 8;

/// Divisor e interpoladores: cada núcleo tem os seus.
#[derive(Debug, Clone)]
pub struct PorNucleo {
    dividendo: u32,
    divisor: u32,
    quociente: u32,
    resto: u32,
    csr_div: u32,
    pub interp: [Interpolador; 2],
    /// Bits ROE (leu vazio) e WOF (escreveu cheio) de FIFO_ST.
    fifo_erros: u32,
}

impl PorNucleo {
    fn novo() -> Self {
        PorNucleo {
            dividendo: 0,
            divisor: 1,
            quociente: 0,
            resto: 0,
            csr_div: 0,
            interp: [Interpolador::novo(0), Interpolador::novo(1)],
            fifo_erros: 0,
        }
    }
}

/// O que a bootrom faz no núcleo 1 enquanto espera ser lançado (sem bootrom carregada).
///
/// Protocolo do `multicore_launch_core1` (pico-sdk) e do `Core::spawn` (rp2040-hal): o núcleo 0
/// manda `0, 0, 1, vtor, sp, entrada`; o núcleo 1 devolve cada palavra (eco). Um 0 esvazia o
/// FIFO de entrada e recomeça a sequência.
#[derive(Debug, Clone, Default)]
pub struct Lancador {
    seq: usize,
    valores: [u32; 3],
}

impl Lancador {
    /// Processa uma palavra. Devolve `(vtor, sp, entrada)` quando a sequência fecha.
    fn receber(&mut self, cmd: u32) -> Option<(u32, u32, u32)> {
        let esperado_ok = match self.seq {
            0 | 1 => cmd == 0,
            2 => cmd == 1,
            _ => true,
        };
        if !esperado_ok {
            self.seq = usize::from(cmd == 0);
            return None;
        }
        if self.seq >= 3 {
            self.valores[self.seq - 3] = cmd;
        }
        self.seq += 1;
        if self.seq == 6 {
            self.seq = 0;
            let [vtor, sp, pc] = self.valores;
            return Some((vtor, sp, pc));
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct Sio {
    pub gpio_saida: u32,
    pub gpio_oe: u32,
    pub qspi_saida: u32,
    pub qspi_oe: u32,
    spinlocks: u32,
    pub nucleos: [PorNucleo; 2],
    /// `fifo[n]`: o que o núcleo `n` vai ler (escrito pelo outro).
    pub fifo: [VecDeque<u32>; 2],
    /// `Some` enquanto o núcleo 1 está na espera da bootrom emulada (sem bootrom real).
    pub lancador: Option<Lancador>,
    /// Lançamento pedido ao núcleo 1: `(vtor, sp, entrada)`.
    pub lancamento: Option<(u32, u32, u32)>,
    /// Ciclos extras que a última operação custou (o divisor leva 8).
    pub ciclos_extra: u32,
}

impl Default for Sio {
    fn default() -> Self {
        Self::novo()
    }
}

impl Sio {
    pub fn novo() -> Self {
        Sio {
            gpio_saida: 0,
            gpio_oe: 0,
            qspi_saida: 0,
            qspi_oe: 0,
            spinlocks: 0,
            nucleos: [PorNucleo::novo(), PorNucleo::novo()],
            fifo: [VecDeque::new(), VecDeque::new()],
            lancador: Some(Lancador::default()),
            lancamento: None,
            ciclos_extra: 0,
        }
    }

    /// Interpoladores do núcleo 0 (compatibilidade com os testes antigos).
    pub fn interp(&self) -> &[Interpolador; 2] {
        &self.nucleos[0].interp
    }

    /// `SIO_IRQ_PROCn`: o FIFO de entrada tem dado ou houve erro (ROE/WOF).
    pub fn irq_fifo(&self, nucleo: usize) -> bool {
        !self.fifo[nucleo].is_empty() || self.nucleos[nucleo].fifo_erros != 0
    }

    /// FIFO_ST do núcleo `n`: VLD (tem o que ler), RDY (cabe escrita), WOF, ROE.
    fn fifo_st(&self, n: usize) -> u32 {
        u32::from(!self.fifo[n].is_empty())
            | (u32::from(self.fifo[n ^ 1].len() < FIFO_PROFUNDIDADE) << 1)
            | self.nucleos[n].fifo_erros
    }

    /// O núcleo `n` escreve no FIFO do outro.
    fn fifo_escrever(&mut self, n: usize, v: u32) {
        if n == 0 {
            if let Some(l) = self.lancador.as_mut() {
                // a "bootrom" do núcleo 1 responde na hora
                if v == 0 {
                    self.fifo[1].clear();
                }
                if let Some(t) = l.receber(v) {
                    self.lancamento = Some(t);
                    self.lancador = None;
                }
                if self.fifo[0].len() < FIFO_PROFUNDIDADE {
                    self.fifo[0].push_back(v);
                }
                return;
            }
        }
        let destino = &mut self.fifo[n ^ 1];
        if destino.len() < FIFO_PROFUNDIDADE {
            destino.push_back(v);
        } else {
            self.nucleos[n].fifo_erros |= 0b0100; // WOF
        }
    }

    fn atualizar_divisor(&mut self, n: usize, com_sinal: bool) {
        let d = &mut self.nucleos[n];
        if d.divisor == 0 {
            // divisão por zero: quociente -1 (ou 1 se dividendo negativo com sinal)
            d.quociente = if com_sinal && (d.dividendo as i32) < 0 {
                1
            } else {
                0xffff_ffff
            };
            d.resto = d.dividendo;
        } else if com_sinal {
            let (a, b) = (d.dividendo as i32, d.divisor as i32);
            d.quociente = a.wrapping_div(b) as u32;
            d.resto = a.wrapping_rem(b) as u32;
        } else {
            d.quociente = d.dividendo / d.divisor;
            d.resto = d.dividendo % d.divisor;
        }
        d.csr_div = 0b11;
        self.ciclos_extra += 8;
    }

    /// Leitura pelo núcleo `n`. `qspi_entrada` e `gpio_entrada` vêm do banco de pinos.
    pub fn ler(&mut self, off: u32, n: usize, gpio_entrada: u32, qspi_entrada: u32) -> u32 {
        if (0x100..=0x17c).contains(&off) {
            let bit = 1u32 << ((off - 0x100) / 4);
            if self.spinlocks & bit != 0 {
                return 0;
            }
            self.spinlocks |= bit;
            return bit;
        }
        match off {
            0x000 => n as u32, // CPUID
            0x004 => gpio_entrada,
            0x008 => qspi_entrada,
            0x010 => self.gpio_saida,
            0x020 => self.gpio_oe,
            0x030 => self.qspi_saida,
            0x040 => self.qspi_oe,
            0x014 | 0x018 | 0x01c | 0x024 | 0x028 | 0x02c | 0x034 | 0x038 | 0x03c | 0x044
            | 0x048 | 0x04c => 0,
            0x050 => self.fifo_st(n),
            0x054 => 0,
            0x058 => match self.fifo[n].pop_front() {
                Some(v) => v,
                None => {
                    self.nucleos[n].fifo_erros |= 0b1000; // ROE
                    0
                }
            },
            0x05c => self.spinlocks,
            0x060 | 0x068 => self.nucleos[n].dividendo,
            0x064 | 0x06c => self.nucleos[n].divisor,
            0x070 => {
                self.nucleos[n].csr_div &= !0b10;
                self.nucleos[n].quociente
            }
            0x074 => self.nucleos[n].resto,
            0x078 => self.nucleos[n].csr_div,
            0x080..=0x0fc => self.ler_interpolador(off, n),
            _ => 0xffff_ffff,
        }
    }

    fn ler_interpolador(&mut self, off: u32, n: usize) -> u32 {
        let i = ((off - 0x80) / 0x40) as usize;
        let reg = (off - 0x80) % 0x40;
        let ip = &mut self.nucleos[n].interp[i];
        match reg {
            0x00 => ip.accum0,
            0x04 => ip.accum1,
            0x08 => ip.base0,
            0x0c => ip.base1,
            0x10 => ip.base2,
            0x14 => {
                let v = ip.resultado0;
                ip.gravar_de_volta();
                v
            }
            0x18 => {
                let v = ip.resultado1;
                ip.gravar_de_volta();
                v
            }
            0x1c => {
                let v = ip.resultado2;
                ip.gravar_de_volta();
                v
            }
            0x20 => ip.resultado0,
            0x24 => ip.resultado1,
            0x28 => ip.resultado2,
            0x2c => ip.ctrl0,
            0x30 => ip.ctrl1,
            0x34 => ip.resultado_sm0,
            0x38 => ip.resultado_sm1,
            _ => 0xffff_ffff,
        }
    }

    /// Escrita pelo núcleo `n`. Devolve a máscara dos pinos GPIO cuja saída ou OE mudou.
    pub fn escrever(&mut self, off: u32, n: usize, v: u32) -> u32 {
        if (0x100..=0x17c).contains(&off) {
            self.spinlocks &= !(1 << ((off - 0x100) / 4));
            return 0;
        }
        let (saida_antes, oe_antes) = (self.gpio_saida, self.gpio_oe);
        match off {
            0x010 => self.gpio_saida = v & MASCARA_GPIO,
            0x014 => self.gpio_saida |= v & MASCARA_GPIO,
            0x018 => self.gpio_saida &= !v,
            0x01c => self.gpio_saida ^= v & MASCARA_GPIO,
            0x020 => self.gpio_oe = v & MASCARA_GPIO,
            0x024 => self.gpio_oe |= v & MASCARA_GPIO,
            0x028 => self.gpio_oe &= !v,
            0x02c => self.gpio_oe ^= v & MASCARA_GPIO,
            0x030 => self.qspi_saida = v & MASCARA_GPIO,
            0x034 => self.qspi_saida |= v & MASCARA_GPIO,
            0x038 => self.qspi_saida &= !v,
            0x03c => self.qspi_saida ^= v & MASCARA_GPIO,
            0x040 => self.qspi_oe = v & MASCARA_GPIO,
            0x044 => self.qspi_oe |= v & MASCARA_GPIO,
            0x048 => self.qspi_oe &= !v,
            0x04c => self.qspi_oe ^= v & MASCARA_GPIO,
            // FIFO_ST: escrever qualquer coisa limpa ROE e WOF
            0x050 => self.nucleos[n].fifo_erros = 0,
            0x054 => self.fifo_escrever(n, v),
            0x058 => {}
            0x060 => {
                self.nucleos[n].dividendo = v;
                self.atualizar_divisor(n, false);
            }
            0x068 => {
                self.nucleos[n].dividendo = v;
                self.atualizar_divisor(n, true);
            }
            0x064 => {
                self.nucleos[n].divisor = v;
                self.atualizar_divisor(n, false);
            }
            0x06c => {
                self.nucleos[n].divisor = v;
                self.atualizar_divisor(n, true);
            }
            0x070 => {
                self.nucleos[n].quociente = v;
                self.nucleos[n].csr_div = 0b11;
            }
            0x074 => {
                self.nucleos[n].resto = v;
                self.nucleos[n].csr_div = 0b11;
            }
            0x080..=0x0fc => self.escrever_interpolador(off, n, v),
            _ => {}
        }
        (self.gpio_saida ^ saida_antes) | (self.gpio_oe ^ oe_antes)
    }

    fn escrever_interpolador(&mut self, off: u32, n: usize, v: u32) {
        let i = ((off - 0x80) / 0x40) as usize;
        let reg = (off - 0x80) % 0x40;
        let ip = &mut self.nucleos[n].interp[i];
        match reg {
            0x00 => ip.accum0 = v,
            0x04 => ip.accum1 = v,
            0x08 => ip.base0 = v,
            0x0c => ip.base1 = v,
            0x10 => ip.base2 = v,
            0x2c => ip.ctrl0 = v,
            0x30 => ip.ctrl1 = v,
            0x34 => ip.accum0 = ip.accum0.wrapping_add(v),
            0x38 => ip.accum1 = ip.accum1.wrapping_add(v),
            0x3c => {
                ip.definir_base01(v);
                return;
            }
            _ => return,
        }
        ip.atualizar();
    }
}
