//! OLED SSD1306 128x64 por I2C (endereço 0x3C, ou 0x3D com `endereco`).
//!
//! Entende o fluxo de controle (0x00 comandos / 0x40 dados / bit Co em 0x80 e 0xC0), os três
//! modos de endereçamento (horizontal, vertical, página), janela de colunas/páginas, contraste,
//! tela ligada/desligada e invertida. Rolagem por hardware é aceita e ignorada.
//! O framebuffer (GDDRAM) tem 8 páginas de 128 colunas; o bit `n` do byte é a linha `página*8+n`.
//! Remapeamento de segmentos/COM (0xA0/0xA1, 0xC0/0xC8) não gira a imagem exportada: a imagem
//! sai como a biblioteca a desenhou, que é como o módulo é montado.

use crate::i2c::{DispositivoI2c, PortaI2c};
use crate::png;
use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "ssd1306",
    nome: "Display OLED SSD1306 128x64 (I2C)",
    pinos: &["GND", "VCC", "SCL", "SDA"],
    propriedades: &[InfoPropriedade {
        nome: "endereco",
        padrao: 60.0,
        min: 0.0,
        max: 127.0,
        unidade: "",
        descricao: "Endereço I2C de 7 bits (0x3C = 60, 0x3D = 61).",
    }],
    criar: || Box::new(Ssd1306::novo()),
};

pub const LARGURA: usize = 128;
pub const ALTURA: usize = 64;
const PAGINAS: usize = 8;
const PINO_SCL: usize = 2;
const PINO_SDA: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FaseFluxo {
    Controle,
    Dados,
}

/// O estado interno do controlador (é o `DispositivoI2c`).
pub struct Tela {
    endereco: u8,
    gddram: [u8; LARGURA * PAGINAS],
    fase: FaseFluxo,
    dc_dados: bool,
    co: bool,
    comando: Option<(u8, Vec<u8>, usize)>,
    modo: u8,
    col: usize,
    col_ini: usize,
    col_fim: usize,
    pag: usize,
    pag_ini: usize,
    pag_fim: usize,
    ligado: bool,
    invertido: bool,
    contraste: u8,
    seg_remap: bool,
    com_invertido: bool,
    bytes_dados: u64,
}

/// Quantos argumentos cada comando de vários bytes leva.
fn argumentos(cmd: u8) -> usize {
    match cmd {
        0x20 | 0x81 | 0x8D | 0xA8 | 0xD3 | 0xD5 | 0xD9 | 0xDA | 0xDB | 0xAB => 1,
        0x21 | 0x22 | 0xA3 => 2,
        0x29 | 0x2A => 5,
        0x26 | 0x27 => 6,
        _ => 0,
    }
}

impl Tela {
    fn nova() -> Self {
        Tela {
            endereco: 0x3C,
            gddram: [0; LARGURA * PAGINAS],
            fase: FaseFluxo::Controle,
            dc_dados: false,
            co: false,
            comando: None,
            modo: 2,
            col: 0,
            col_ini: 0,
            col_fim: LARGURA - 1,
            pag: 0,
            pag_ini: 0,
            pag_fim: PAGINAS - 1,
            ligado: false,
            invertido: false,
            contraste: 0x7F,
            seg_remap: false,
            com_invertido: false,
            bytes_dados: 0,
        }
    }

    fn comando(&mut self, b: u8) {
        if let Some((cmd, mut args, falta)) = self.comando.take() {
            args.push(b);
            if falta > 1 {
                self.comando = Some((cmd, args, falta - 1));
            } else {
                self.executar(cmd, &args);
            }
            return;
        }
        match b {
            0x00..=0x0F => self.col = (self.col & 0xF0) | b as usize,
            0x10..=0x1F => self.col = (self.col & 0x0F) | ((b as usize & 0x0F) << 4),
            0xB0..=0xB7 => self.pag = (b & 7) as usize,
            0x40..=0x7F => {} // linha inicial de exibição
            0xA0 => self.seg_remap = false,
            0xA1 => self.seg_remap = true,
            0xC0 => self.com_invertido = false,
            0xC8 => self.com_invertido = true,
            0xA4 | 0xA5 => {} // tela mostra a RAM / tudo aceso (não modelado)
            0xA6 => self.invertido = false,
            0xA7 => self.invertido = true,
            0xAE => self.ligado = false,
            0xAF => self.ligado = true,
            0x2E | 0x2F | 0xE3 => {}
            _ => {
                let n = argumentos(b);
                if n > 0 {
                    self.comando = Some((b, Vec::new(), n));
                }
            }
        }
    }

    fn executar(&mut self, cmd: u8, a: &[u8]) {
        match cmd {
            0x20 => self.modo = a[0] & 3,
            0x21 => {
                self.col_ini = (a[0] & 0x7F) as usize;
                self.col_fim = ((a[1] & 0x7F) as usize).max(self.col_ini);
                self.col = self.col_ini;
            }
            0x22 => {
                self.pag_ini = (a[0] & 7) as usize;
                self.pag_fim = ((a[1] & 7) as usize).max(self.pag_ini);
                self.pag = self.pag_ini;
            }
            0x81 => self.contraste = a[0],
            _ => {} // relógio, pré-carga, charge pump, multiplex, deslocamento… não mudam a imagem
        }
    }

    fn dado(&mut self, b: u8) {
        self.gddram[self.pag * LARGURA + self.col] = b;
        self.bytes_dados += 1;
        match self.modo {
            0 => {
                self.col += 1;
                if self.col > self.col_fim {
                    self.col = self.col_ini;
                    self.pag += 1;
                    if self.pag > self.pag_fim {
                        self.pag = self.pag_ini;
                    }
                }
            }
            1 => {
                self.pag += 1;
                if self.pag > self.pag_fim {
                    self.pag = self.pag_ini;
                    self.col += 1;
                    if self.col > self.col_fim {
                        self.col = self.col_ini;
                    }
                }
            }
            _ => self.col = (self.col + 1) % LARGURA,
        }
    }
}

impl DispositivoI2c for Tela {
    fn endereco(&self) -> u8 {
        self.endereco
    }

    fn iniciar(&mut self, _leitura: bool) {
        self.fase = FaseFluxo::Controle;
        self.comando = None;
    }

    fn escrever(&mut self, b: u8) -> bool {
        match self.fase {
            FaseFluxo::Controle => {
                self.co = b & 0x80 != 0;
                self.dc_dados = b & 0x40 != 0;
                self.fase = FaseFluxo::Dados;
            }
            FaseFluxo::Dados => {
                if self.dc_dados {
                    self.dado(b);
                } else {
                    self.comando(b);
                }
                if self.co {
                    self.fase = FaseFluxo::Controle;
                }
            }
        }
        true
    }

    fn ler(&mut self) -> u8 {
        // byte de status: bit 7 = ocupado (nunca), bit 6 = tela desligada
        if self.ligado {
            0x00
        } else {
            0x40
        }
    }
}

pub struct Ssd1306 {
    porta: PortaI2c,
    tela: Tela,
}

impl Ssd1306 {
    pub fn novo() -> Self {
        Ssd1306 {
            porta: PortaI2c::nova(PINO_SCL, PINO_SDA),
            tela: Tela::nova(),
        }
    }

    /// GDDRAM crua: 8 páginas × 128 colunas (1024 bytes).
    pub fn gddram(&self) -> &[u8] {
        &self.tela.gddram
    }

    /// O pixel (x, y) está aceso na tela (considera tela ligada e inversão)?
    pub fn pixel(&self, x: usize, y: usize) -> bool {
        if x >= LARGURA || y >= ALTURA || !self.tela.ligado {
            return false;
        }
        let aceso = self.tela.gddram[(y / 8) * LARGURA + x] >> (y % 8) & 1 != 0;
        aceso != self.tela.invertido
    }

    pub fn ligado(&self) -> bool {
        self.tela.ligado
    }
    pub fn contraste(&self) -> u8 {
        self.tela.contraste
    }
    pub fn invertido(&self) -> bool {
        self.tela.invertido
    }
    /// Quantos bytes de dado (pixels) já foram escritos.
    pub fn bytes_escritos(&self) -> u64 {
        self.tela.bytes_dados
    }

    /// Imagem em bits: linha a linha, MSB primeiro (16 bytes por linha, 1024 no total).
    pub fn bits(&self) -> Vec<u8> {
        let mut v = vec![0u8; ALTURA * LARGURA / 8];
        for y in 0..ALTURA {
            for x in 0..LARGURA {
                if self.pixel(x, y) {
                    v[y * (LARGURA / 8) + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        v
    }

    /// PNG em tons de cinza, pixel aceso = branco, ampliado `escala` vezes (1 a 16).
    pub fn para_png(&self, escala: usize) -> Vec<u8> {
        let e = escala.clamp(1, 16);
        let (w, h) = (LARGURA * e, ALTURA * e);
        let mut px = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                if self.pixel(x / e, y / e) {
                    px[y * w + x] = 255;
                }
            }
        }
        png::cinza(w as u32, h as u32, &px)
    }

    /// Arte ASCII (`#` aceso, `.` apagado), útil em testes e no terminal.
    pub fn para_ascii(&self) -> String {
        (0..ALTURA)
            .map(|y| {
                (0..LARGURA)
                    .map(|x| if self.pixel(x, y) { '#' } else { '.' })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Peca for Ssd1306 {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "endereco").then_some(self.tela.endereco as f64)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        self.tela.endereco = validar(&INFO, nome, valor)? as u8;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, saidas: &mut Vec<EventoPeca>) {
        if let Some(l) = self.porta.linha_de(pino) {
            self.porta.ao_mudar(t, l, nivel, &mut self.tela, saidas);
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Bits {
            largura: LARGURA,
            altura: ALTURA,
            dados: self.bits(),
        }
    }
}
