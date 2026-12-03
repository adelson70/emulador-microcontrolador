//! DS18B20: termômetro digital 1-Wire (família 0x28).
//!
//! Comandos de função: 0x44 CONVERT T (9/10/11/12 bits = 93,75/187,5/375/750 ms; enquanto
//! converte, os slots de leitura dão 0 e depois 1), 0xBE READ SCRATCHPAD (9 bytes, o último é o
//! CRC-8), 0x4E WRITE SCRATCHPAD (TH, TL, configuração), 0x48 COPY SCRATCHPAD (10 ms de EEPROM),
//! 0xB8 RECALL E², 0xB4 READ POWER SUPPLY (1 = alimentação externa). Ao ligar, a temperatura do
//! scratchpad é +85 °C (0x0550), como no chip real. A temperatura é a da propriedade no fim da
//! conversão, com a resolução escolhida (bits baixos indefinidos ficam em 0).

use crate::tipos::*;
use crate::umfio::{crc8, rom, DispositivoUmFio, EscravoUmFio, Proximo};

pub const INFO: InfoTipo = InfoTipo {
    id: "ds18b20",
    nome: "Termômetro DS18B20 (1-Wire)",
    pinos: &["GND", "DQ", "VCC"],
    propriedades: &[
        InfoPropriedade {
            nome: "temperatura",
            padrao: 22.0,
            min: -55.0,
            max: 125.0,
            unidade: "°C",
            descricao: "Temperatura medida (passo de 0,0625 °C em 12 bits).",
        },
        InfoPropriedade {
            nome: "serie",
            padrao: 1.0,
            min: 0.0,
            max: 281_474_976_710_655.0,
            unidade: "",
            descricao: "Número de série de 48 bits da ROM (vários sensores no mesmo fio).",
        },
    ],
    criar: || Box::new(Ds18b20::novo()),
};

const PINO_DQ: usize = 1;
const FAMILIA: u8 = 0x28;
/// Tempo de conversão máximo do datasheet por resolução (9 a 12 bits).
pub const CONVERSAO: [Ns; 4] = [93_750 * US, 187_500 * US, 375 * MS, 750 * MS];
const COPIA_EEPROM: Ns = 10 * MS;

#[derive(Clone, Copy, PartialEq)]
enum Lendo {
    Nada,
    /// Bits de status (conversão / cópia): 1 quando terminar em `ate`.
    Ocupado(Ns),
    Scratchpad,
    Alimentacao,
}

pub struct Chip {
    temperatura: f64,
    serie: u64,
    /// temp LSB, temp MSB, TH, TL, config.
    regs: [u8; 5],
    eeprom: [u8; 3],
    conversao: Option<(Ns, Ns)>,
    lendo: Lendo,
    bit: u16,
    escrevendo: u8,
}

impl Chip {
    fn novo() -> Self {
        Chip {
            temperatura: 22.0,
            serie: 1,
            regs: [0x50, 0x05, 0x4B, 0x46, 0x7F],
            eeprom: [0x4B, 0x46, 0x7F],
            conversao: None,
            lendo: Lendo::Nada,
            bit: 0,
            escrevendo: 0,
        }
    }

    fn resolucao(&self) -> usize {
        ((self.regs[4] >> 5) & 3) as usize
    }

    /// Termina uma conversão vencida até `t`.
    fn atualizar(&mut self, t: Ns) {
        if let Some((_, fim)) = self.conversao {
            if t >= fim {
                let bruto = (self.temperatura * 16.0).round() as i16;
                let mascara: i16 = !((1 << (3 - self.resolucao())) - 1);
                let v = (bruto & mascara) as u16;
                self.regs[0] = v as u8;
                self.regs[1] = (v >> 8) as u8;
                self.conversao = None;
            }
        }
    }

    pub fn scratchpad(&self) -> [u8; 9] {
        let r = &self.regs;
        let mut s = [r[0], r[1], r[2], r[3], r[4], 0xFF, 0x0C, 0x10, 0];
        s[8] = crc8(&s[..8]);
        s
    }

    fn temperatura_registrada(&self) -> f64 {
        f64::from(i16::from_le_bytes([self.regs[0], self.regs[1]])) / 16.0
    }
}

impl DispositivoUmFio for Chip {
    fn rom(&self) -> [u8; 8] {
        rom(FAMILIA, self.serie)
    }

    fn alarme(&self) -> bool {
        let t = self.temperatura_registrada();
        t > f64::from(self.regs[2] as i8) || t < f64::from(self.regs[3] as i8)
    }

    fn comando(&mut self, t: Ns, cmd: u8) -> Proximo {
        self.atualizar(t);
        self.bit = 0;
        match cmd {
            0x44 => {
                let fim = t + CONVERSAO[self.resolucao()];
                self.conversao = Some((t, fim));
                self.lendo = Lendo::Ocupado(fim);
                Proximo::Enviar
            }
            0xBE => {
                self.lendo = Lendo::Scratchpad;
                Proximo::Enviar
            }
            0x4E => {
                self.escrevendo = 0;
                Proximo::Receber
            }
            0x48 => {
                self.eeprom.copy_from_slice(&self.regs[2..5]);
                self.lendo = Lendo::Ocupado(t + COPIA_EEPROM);
                Proximo::Enviar
            }
            0xB8 => {
                self.regs[2..5].copy_from_slice(&self.eeprom);
                self.lendo = Lendo::Ocupado(t);
                Proximo::Enviar
            }
            0xB4 => {
                self.lendo = Lendo::Alimentacao;
                Proximo::Enviar
            }
            _ => {
                self.lendo = Lendo::Nada;
                Proximo::Receber
            }
        }
    }

    fn byte(&mut self, _t: Ns, b: u8) -> Proximo {
        if self.escrevendo < 3 {
            let i = 2 + self.escrevendo as usize;
            // config: só os bits R1/R0 são graváveis
            self.regs[i] = if i == 4 { (b & 0x60) | 0x1F } else { b };
            self.escrevendo += 1;
        }
        Proximo::Receber
    }

    fn bit_para_ler(&mut self, t: Ns) -> bool {
        self.atualizar(t);
        match self.lendo {
            Lendo::Nada => true,
            Lendo::Ocupado(ate) => t >= ate,
            Lendo::Alimentacao => true,
            Lendo::Scratchpad => {
                let s = self.scratchpad();
                let i = self.bit;
                self.bit += 1;
                if i >= 72 {
                    return true;
                }
                s[(i / 8) as usize] & (1 << (i % 8)) != 0
            }
        }
    }

    fn reset(&mut self) {
        self.lendo = Lendo::Nada;
    }
}

pub struct Ds18b20 {
    fio: EscravoUmFio,
    chip: Chip,
}

impl Ds18b20 {
    pub fn novo() -> Self {
        Ds18b20 {
            fio: EscravoUmFio::novo(PINO_DQ),
            chip: Chip::novo(),
        }
    }

    pub fn rom(&self) -> [u8; 8] {
        self.chip.rom()
    }

    /// Scratchpad como o chip entregaria agora (sem atualizar conversão pendente).
    pub fn scratchpad(&self) -> [u8; 9] {
        self.chip.scratchpad()
    }

    /// Pulsos de presença já dados.
    pub fn presencas(&self) -> u32 {
        self.fio.presencas()
    }
}

impl Peca for Ds18b20 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "temperatura" => Some(self.chip.temperatura),
            "serie" => Some(self.chip.serie as f64),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO, nome, valor)?;
        match nome {
            "temperatura" => self.chip.temperatura = v,
            _ => self.chip.serie = v.round() as u64,
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        if pino == PINO_DQ {
            self.fio.ao_mudar(t, nivel, &mut self.chip, saidas);
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Texto(vec![format!(
            "{:.4} °C",
            self.chip.temperatura_registrada()
        )])
    }
}
