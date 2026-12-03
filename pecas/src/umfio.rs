//! 1-Wire genérico (escravo): reset/presença, slots de bit e a camada de ROM. A função do
//! dispositivo (DS18B20, EEPROM…) fica num `DispositivoUmFio`.
//!
//! Tempos (datasheet do DS18B20 / nota de aplicação 126 da Maxim):
//! - reset: o mestre segura o fio baixo por ≥ 480 µs e solta; o escravo espera 15–60 µs
//!   (aqui 30 µs) e responde presença baixa por 60–240 µs (aqui 120 µs);
//! - escrita: o mestre baixa o fio; o escravo amostra 30 µs depois da borda (janela 15–60 µs).
//!   Baixo por 1–15 µs = bit 1; por 60–120 µs = bit 0;
//! - leitura: o mestre baixa por ≥ 1 µs e solta; para mandar 0 o escravo segura o fio baixo
//!   até 30 µs depois da borda (o mestre amostra antes de 15 µs); para 1 não faz nada.
//!
//! Bytes vão com o bit menos significativo primeiro. Camada de ROM: 0x33 READ ROM, 0x55 MATCH
//! ROM, 0xCC SKIP ROM, 0xF0 SEARCH ROM, 0xEC ALARM SEARCH. O escravo não distingue slot de
//! leitura de escrita de 1 (no fio são iguais): quem decide é o estado do protocolo, como no
//! chip real.

use crate::tipos::*;

pub const RESET_MIN: Ns = 480 * US;
pub const ESPERA_PRESENCA: Ns = 30 * US;
pub const PULSO_PRESENCA: Ns = 120 * US;
/// Instante, depois da borda de descida, em que o escravo amostra um slot de escrita.
pub const AMOSTRA_ESCRITA: Ns = 30 * US;
/// Quanto o escravo segura o fio baixo para mandar um 0.
pub const SEGURA_ZERO: Ns = 30 * US;

/// CRC-8 do 1-Wire (Dallas/Maxim): x⁸ + x⁵ + x⁴ + 1, refletido (0x8C), valor inicial 0.
pub fn crc8(dados: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in dados {
        let mut x = b;
        for _ in 0..8 {
            let mistura = (crc ^ x) & 1;
            crc >>= 1;
            if mistura != 0 {
                crc ^= 0x8C;
            }
            x >>= 1;
        }
    }
    crc
}

/// ROM de 64 bits: família, 48 bits de série (LSB primeiro) e CRC-8.
pub fn rom(familia: u8, serie: u64) -> [u8; 8] {
    let mut r = [0u8; 8];
    r[0] = familia;
    for i in 0..6 {
        r[1 + i] = (serie >> (8 * i)) as u8;
    }
    r[7] = crc8(&r[..7]);
    r
}

/// O que o dispositivo quer depois de um byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proximo {
    /// Espera mais bytes do mestre (slots de escrita).
    Receber,
    /// Responde aos próximos slots com `bit_para_ler`.
    Enviar,
}

/// A parte de função de um dispositivo 1-Wire.
pub trait DispositivoUmFio {
    fn rom(&self) -> [u8; 8];
    /// Participa do ALARM SEARCH (0xEC)?
    fn alarme(&self) -> bool {
        false
    }
    /// Primeiro byte depois da ROM (comando de função).
    fn comando(&mut self, t: Ns, cmd: u8) -> Proximo;
    /// Byte que o mestre escreveu depois do comando.
    fn byte(&mut self, _t: Ns, _b: u8) -> Proximo {
        Proximo::Receber
    }
    /// Bit que o escravo põe no fio num slot de leitura.
    fn bit_para_ler(&mut self, t: Ns) -> bool;
    /// O mestre deu reset (fim de qualquer transação).
    fn reset(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fase {
    /// Sem reset ainda, ou não selecionado: só observa o reset.
    Inativo,
    ComandoRom,
    /// MATCH ROM: recebendo os 8 bytes.
    Casar,
    /// READ ROM: mandando os 64 bits.
    LerRom,
    /// SEARCH: (bit da ROM, complemento, bit do mestre) por posição.
    Busca,
    Funcao,
    Dados(Proximo),
}

/// Motor de escravo 1-Wire de uma peça.
pub struct EscravoUmFio {
    pino: usize,
    fase: Fase,
    baixo_desde: Option<Ns>,
    /// Janela em que nós mesmos estamos segurando o fio (bordas nossas são ignoradas).
    proprio: Option<(Ns, Ns)>,
    bits: u8,
    byte: u8,
    contador: u8,
    rom_lida: [u8; 8],
    /// Na busca: 0 = manda o bit, 1 = manda o complemento, 2 = lê o bit do mestre.
    passo_busca: u8,
    selecionado_por_busca: bool,
    presencas: u32,
    /// O slot que começou na última borda de descida é de leitura (nós mandamos).
    slot_leitura: bool,
}

impl EscravoUmFio {
    pub fn novo(pino: usize) -> Self {
        EscravoUmFio {
            pino,
            fase: Fase::Inativo,
            baixo_desde: None,
            proprio: None,
            bits: 0,
            byte: 0,
            contador: 0,
            rom_lida: [0; 8],
            passo_busca: 0,
            selecionado_por_busca: false,
            presencas: 0,
            slot_leitura: false,
        }
    }

    /// Quantos pulsos de presença já demos.
    pub fn presencas(&self) -> u32 {
        self.presencas
    }

    fn segurar(&mut self, de: Ns, ate: Ns, out: &mut Vec<EventoPeca>) {
        self.proprio = Some((de, ate));
        out.push(EventoPeca::Pino {
            t: de,
            pino: self.pino,
            saida: Saida::Baixo,
        });
        out.push(EventoPeca::Pino {
            t: ate,
            pino: self.pino,
            saida: Saida::Solto,
        });
    }

    fn eh_proprio(&self, t: Ns) -> bool {
        self.proprio.is_some_and(|(a, b)| t >= a && t <= b)
    }

    fn bit_da_rom(rom: &[u8; 8], i: u8) -> bool {
        rom[(i / 8) as usize] & (1 << (i % 8)) != 0
    }

    /// Estamos mandando bits (slots de leitura)?
    fn transmitindo(&self) -> bool {
        match self.fase {
            Fase::LerRom | Fase::Dados(Proximo::Enviar) => true,
            Fase::Busca => self.passo_busca < 2,
            _ => false,
        }
    }

    /// Bit que vamos pôr no slot de leitura atual (e avança o estado).
    fn proximo_bit(&mut self, t: Ns, disp: &mut impl DispositivoUmFio) -> bool {
        match self.fase {
            Fase::LerRom => {
                let b = Self::bit_da_rom(&disp.rom(), self.contador);
                self.contador += 1;
                if self.contador == 64 {
                    self.fase = Fase::Funcao;
                    self.bits = 0;
                    self.byte = 0;
                }
                b
            }
            Fase::Busca => {
                let b = Self::bit_da_rom(&disp.rom(), self.contador);
                let saida = if self.passo_busca == 0 { b } else { !b };
                self.passo_busca += 1;
                saida
            }
            _ => disp.bit_para_ler(t),
        }
    }

    /// Bit escrito pelo mestre.
    fn receber_bit(&mut self, t: Ns, bit: bool, disp: &mut impl DispositivoUmFio) {
        if self.fase == Fase::Busca {
            let meu = Self::bit_da_rom(&disp.rom(), self.contador);
            self.passo_busca = 0;
            if bit != meu {
                self.fase = Fase::Inativo;
                return;
            }
            self.contador += 1;
            if self.contador == 64 {
                self.selecionado_por_busca = true;
                self.fase = Fase::Funcao;
                self.bits = 0;
                self.byte = 0;
            }
            return;
        }
        self.byte |= u8::from(bit) << self.bits;
        self.bits += 1;
        if self.bits < 8 {
            return;
        }
        let b = self.byte;
        self.bits = 0;
        self.byte = 0;
        match self.fase {
            Fase::ComandoRom => match b {
                0x33 => {
                    self.fase = Fase::LerRom;
                    self.contador = 0;
                }
                0x55 => {
                    self.fase = Fase::Casar;
                    self.contador = 0;
                }
                0xCC => self.fase = Fase::Funcao,
                0xF0 => {
                    self.fase = Fase::Busca;
                    self.contador = 0;
                    self.passo_busca = 0;
                }
                0xEC if disp.alarme() => {
                    self.fase = Fase::Busca;
                    self.contador = 0;
                    self.passo_busca = 0;
                }
                _ => self.fase = Fase::Inativo,
            },
            Fase::Casar => {
                self.rom_lida[self.contador as usize] = b;
                self.contador += 1;
                if self.contador == 8 {
                    self.fase = if self.rom_lida == disp.rom() {
                        Fase::Funcao
                    } else {
                        Fase::Inativo
                    };
                }
            }
            Fase::Funcao => self.fase = Fase::Dados(disp.comando(t, b)),
            Fase::Dados(Proximo::Receber) => self.fase = Fase::Dados(disp.byte(t, b)),
            _ => {}
        }
    }

    /// O fio mudou de nível em `t` (nível resolvido do nó).
    pub fn ao_mudar(
        &mut self,
        t: Ns,
        nivel: Nivel,
        disp: &mut impl DispositivoUmFio,
        out: &mut Vec<EventoPeca>,
    ) {
        if self.eh_proprio(t) {
            return;
        }
        match nivel {
            Nivel::Baixo => {
                self.baixo_desde = Some(t);
                self.slot_leitura = self.fase != Fase::Inativo && self.transmitindo();
                if self.slot_leitura && !self.proximo_bit(t, disp) {
                    self.segurar(t, t + SEGURA_ZERO, out);
                }
            }
            Nivel::Alto => {
                let Some(desde) = self.baixo_desde.take() else {
                    return;
                };
                let dur = t - desde;
                if dur >= RESET_MIN {
                    disp.reset();
                    self.fase = Fase::ComandoRom;
                    self.bits = 0;
                    self.byte = 0;
                    self.selecionado_por_busca = false;
                    self.slot_leitura = false;
                    self.presencas += 1;
                    self.segurar(
                        t + ESPERA_PRESENCA,
                        t + ESPERA_PRESENCA + PULSO_PRESENCA,
                        out,
                    );
                    return;
                }
                if self.fase == Fase::Inativo || self.slot_leitura {
                    return;
                }
                // slot de escrita: o fio ainda estava baixo na hora da amostra?
                self.receber_bit(t, dur < AMOSTRA_ESCRITA, disp);
            }
        }
    }
}
