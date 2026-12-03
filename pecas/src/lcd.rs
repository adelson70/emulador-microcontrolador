//! LCD de caracteres (HD44780) atrás de um expansor PCF8574 por I2C (endereço 0x27).
//!
//! Ligação padrão do módulo: P0 = RS, P1 = RW, P2 = E, P3 = luz de fundo, P4–P7 = D4–D7.
//! O PCF8574 recebe bytes; o HD44780 trava um nibble na **descida** de E. Entende a sequência
//! de inicialização em 4 bits, limpar, home, modo de entrada, liga/desliga, deslocamento do
//! cursor/tela, endereço da DDRAM/CGRAM e escrita de dados. Leitura (RW=1) não é modelada.
//!
//! Texto: a ROM A00 é igual ao ASCII entre 0x20 e 0x7D (0x5C é ¥, 0x7E é →, 0x7F é ←);
//! 0xDF vira °, 0xE4 µ. Outros códigos aparecem como `?`. Os 8 caracteres customizados
//! (CGRAM) ficam em `cgram()`, mas o texto os mostra como `?`.

use crate::i2c::{DispositivoI2c, PortaI2c};
use crate::tipos::*;

pub const INFO_16X2: InfoTipo = InfoTipo {
    id: "lcd1602-i2c",
    nome: "LCD 16x2 com módulo I2C (PCF8574)",
    pinos: &["GND", "VCC", "SDA", "SCL"],
    propriedades: &[InfoPropriedade {
        nome: "endereco",
        padrao: 39.0,
        min: 0.0,
        max: 127.0,
        unidade: "",
        descricao: "Endereço I2C de 7 bits (0x27 = 39; módulos PCF8574A usam 0x3F = 63).",
    }],
    criar: || Box::new(Lcd::novo(16, 2)),
};

pub const INFO_20X4: InfoTipo = InfoTipo {
    id: "lcd2004-i2c",
    nome: "LCD 20x4 com módulo I2C (PCF8574)",
    pinos: &["GND", "VCC", "SDA", "SCL"],
    propriedades: &[InfoPropriedade {
        nome: "endereco",
        padrao: 39.0,
        min: 0.0,
        max: 127.0,
        unidade: "",
        descricao: "Endereço I2C de 7 bits (0x27 = 39).",
    }],
    criar: || Box::new(Lcd::novo(20, 4)),
};

const PINO_SDA: usize = 2;
const PINO_SCL: usize = 3;

/// Controlador HD44780 + PCF8574 (é o `DispositivoI2c`).
pub struct Controlador {
    endereco: u8,
    colunas: usize,
    linhas: usize,
    ddram: [u8; 128],
    cgram: [u8; 64],
    endereco_ram: u8,
    em_cgram: bool,
    incrementa: bool,
    desloca_na_escrita: bool,
    deslocamento: i32,
    exibe: bool,
    cursor: bool,
    pisca: bool,
    modo4: bool,
    alto: Option<u8>,
    ultimo: u8,
    luz: bool,
}

impl Controlador {
    fn novo(colunas: usize, linhas: usize) -> Self {
        Controlador {
            endereco: 0x27,
            colunas,
            linhas,
            ddram: [0x20; 128],
            cgram: [0; 64],
            endereco_ram: 0,
            em_cgram: false,
            incrementa: true,
            desloca_na_escrita: false,
            deslocamento: 0,
            exibe: false,
            cursor: false,
            pisca: false,
            modo4: false,
            alto: None,
            ultimo: 0,
            luz: false,
        }
    }

    fn limpar(&mut self) {
        self.ddram = [0x20; 128];
        self.endereco_ram = 0;
        self.em_cgram = false;
        self.deslocamento = 0;
        self.incrementa = true;
    }

    fn comando(&mut self, c: u8) {
        match c {
            0x00 => {}
            0x01 => self.limpar(),
            0x02..=0x03 => {
                self.endereco_ram = 0;
                self.em_cgram = false;
                self.deslocamento = 0;
            }
            0x04..=0x07 => {
                self.incrementa = c & 2 != 0;
                self.desloca_na_escrita = c & 1 != 0;
            }
            0x08..=0x0F => {
                self.exibe = c & 4 != 0;
                self.cursor = c & 2 != 0;
                self.pisca = c & 1 != 0;
            }
            0x10..=0x1F => {
                let direita = c & 4 != 0;
                if c & 8 != 0 {
                    // a tela desloca para a direita: o texto anda para a direita, a janela para trás
                    self.deslocamento += if direita { -1 } else { 1 };
                } else {
                    let passo = if direita { 1 } else { -1 };
                    self.endereco_ram = (self.endereco_ram as i32 + passo).rem_euclid(128) as u8;
                }
            }
            0x20..=0x3F => {} // função: 4/8 bits e linhas já vêm do tipo da peça
            0x40..=0x7F => {
                self.em_cgram = true;
                self.endereco_ram = c & 0x3F;
            }
            _ => {
                self.em_cgram = false;
                self.endereco_ram = c & 0x7F;
            }
        }
    }

    fn dado(&mut self, d: u8) {
        if self.em_cgram {
            self.cgram[(self.endereco_ram & 0x3F) as usize] = d;
            self.endereco_ram = if self.incrementa {
                (self.endereco_ram + 1) & 0x3F
            } else {
                self.endereco_ram.wrapping_sub(1) & 0x3F
            };
        } else {
            self.ddram[(self.endereco_ram & 0x7F) as usize] = d;
            self.endereco_ram = (self.endereco_ram as i32 + if self.incrementa { 1 } else { -1 })
                .rem_euclid(128) as u8;
            if self.desloca_na_escrita {
                self.deslocamento += if self.incrementa { 1 } else { -1 }; // I/D=1 e S=1: a tela anda para a esquerda
            }
        }
    }

    /// Chega um nibble (D7–D4) na descida de E.
    fn nibble(&mut self, n: u8, rs: bool) {
        if !self.modo4 {
            // reset em modo 8 bits: só D7–D4 estão ligados, cada escrita é a metade alta de um byte
            let c = n << 4;
            if c == 0x20 {
                self.modo4 = true; // "função: 4 bits"
                self.alto = None;
            } else if rs {
                self.dado(c);
            } else {
                self.comando(c);
            }
            return;
        }
        match self.alto.take() {
            None => self.alto = Some(n),
            Some(a) => {
                let b = (a << 4) | n;
                if rs {
                    self.dado(b);
                } else {
                    self.comando(b);
                }
            }
        }
    }

    fn caractere(c: u8) -> char {
        match c {
            0x20..=0x5B | 0x5D..=0x7D => c as char,
            0x5C => '¥',
            0x7E => '→',
            0x7F => '←',
            0xDF => '°',
            0xE4 => 'µ',
            _ => '?',
        }
    }

    fn base_da_linha(&self, l: usize) -> usize {
        if self.linhas >= 4 {
            [0x00, 0x40, 0x14, 0x54][l]
        } else {
            [0x00, 0x40][l.min(1)]
        }
    }

    fn texto(&self) -> Vec<String> {
        (0..self.linhas)
            .map(|l| {
                (0..self.colunas)
                    .map(|c| {
                        if !self.exibe {
                            return ' ';
                        }
                        // cada linha lógica tem 40 posições (modo de 2 linhas); a de 1 linha não é suportada
                        let off = (c as i32 + self.deslocamento).rem_euclid(40) as usize;
                        let base = self.base_da_linha(l);
                        let idx = if self.linhas >= 4 {
                            (base + off) & 0x7F
                        } else {
                            base + off
                        };
                        Self::caractere(self.ddram[idx & 0x7F])
                    })
                    .collect()
            })
            .collect()
    }
}

impl DispositivoI2c for Controlador {
    fn endereco(&self) -> u8 {
        self.endereco
    }

    fn escrever(&mut self, b: u8) -> bool {
        let e_antes = self.ultimo & 0x04 != 0;
        let e_agora = b & 0x04 != 0;
        self.luz = b & 0x08 != 0;
        if e_antes && !e_agora && b & 0x02 == 0 {
            self.nibble(b >> 4, b & 1 != 0);
        }
        self.ultimo = b;
        true
    }

    fn ler(&mut self) -> u8 {
        self.ultimo // o PCF8574 devolve o que está nos pinos; sem leitura do HD44780
    }
}

pub struct Lcd {
    info: &'static InfoTipo,
    porta: PortaI2c,
    ctrl: Controlador,
}

impl Lcd {
    pub fn novo(colunas: usize, linhas: usize) -> Self {
        let info = if linhas >= 4 { &INFO_20X4 } else { &INFO_16X2 };
        Lcd {
            info,
            porta: PortaI2c::nova(PINO_SCL, PINO_SDA),
            ctrl: Controlador::novo(colunas, linhas),
        }
    }

    /// O que a tela mostra, uma `String` por linha (já com a tela ligada/desligada e o deslocamento).
    pub fn texto(&self) -> Vec<String> {
        self.ctrl.texto()
    }

    pub fn luz(&self) -> bool {
        self.ctrl.luz
    }
    pub fn tela_ligada(&self) -> bool {
        self.ctrl.exibe
    }
    pub fn cursor(&self) -> bool {
        self.ctrl.cursor
    }
    pub fn pisca(&self) -> bool {
        self.ctrl.pisca
    }
    /// Os 8 caracteres customizados (8 bytes cada, 5 bits por linha).
    pub fn cgram(&self) -> &[u8; 64] {
        &self.ctrl.cgram
    }
    /// Posição do cursor (linha, coluna) na tela, se estiver sobre a janela visível.
    pub fn posicao_cursor(&self) -> Option<(usize, usize)> {
        if self.ctrl.em_cgram {
            return None;
        }
        let a = self.ctrl.endereco_ram as usize;
        (0..self.ctrl.linhas).find_map(|l| {
            let base = self.ctrl.base_da_linha(l);
            let off = a.checked_sub(base)?;
            if off >= 40 {
                return None;
            }
            let col = (off as i32 - self.ctrl.deslocamento).rem_euclid(40) as usize;
            (col < self.ctrl.colunas).then_some((l, col))
        })
    }
}

impl Peca for Lcd {
    fn info(&self) -> &'static InfoTipo {
        self.info
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "endereco").then_some(self.ctrl.endereco as f64)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        self.ctrl.endereco = validar(self.info, nome, valor)? as u8;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        if let Some(l) = self.porta.linha_de(pino) {
            self.porta.ao_mudar(t, l, nivel, &mut self.ctrl, saidas);
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Texto(self.texto())
    }
}
