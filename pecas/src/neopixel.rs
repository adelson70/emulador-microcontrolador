//! NeoPixel WS2812/WS2812B: decodifica os bits pela largura do pulso alto.
//!
//! Bit 0: alto ~0,4 µs; bit 1: alto ~0,8 µs (limite de decisão: 0,6 µs). Cada pixel recebe 24
//! bits na ordem G, R, B (MSB primeiro). Fio baixo por ≥ 50 µs = reset: os dados recebidos
//! passam a valer (latch). Com vários pixels (tira) o primeiro pixel fica com os primeiros 24
//! bits, o segundo com os 24 seguintes e assim por diante. Bits além dos `pixels` são ignorados
//! (numa tira real seguiriam para DOUT).

use crate::tipos::*;

pub const INFO: InfoTipo = InfoTipo {
    id: "neopixel",
    nome: "NeoPixel WS2812 (um pixel ou tira)",
    pinos: &["VDD", "DOUT", "VSS", "DIN"],
    propriedades: &[InfoPropriedade {
        nome: "pixels",
        padrao: 1.0,
        min: 1.0,
        max: 1024.0,
        unidade: "",
        descricao: "Quantos pixels em série (a tira é uma peça só).",
    }],
    criar: || Box::new(NeoPixel::novo(1)),
};

const PINO_DIN: usize = 3;
const LIMITE_BIT: Ns = 600;
const RESET: Ns = 50 * US;

pub struct NeoPixel {
    pixels: usize,
    cores: Vec<[u8; 3]>,
    bytes: Vec<u8>,
    bits: u8,
    atual: u8,
    subida: Option<Ns>,
    latch_em: Option<Ns>,
    latches: u32,
}

impl NeoPixel {
    pub fn novo(pixels: usize) -> Self {
        let pixels = pixels.clamp(1, 1024);
        NeoPixel {
            pixels,
            cores: vec![[0; 3]; pixels],
            bytes: vec![],
            bits: 0,
            atual: 0,
            subida: None,
            latch_em: None,
            latches: 0,
        }
    }

    /// Cores `[R, G, B]` de cada pixel depois do último reset.
    pub fn cores(&self) -> &[[u8; 3]] {
        &self.cores
    }

    /// Recebe as cores de um quadro inteiro já decodificado (o RMT do ESP32 entrega assim, sem
    /// a forma de onda no pino). Conta como uma atualização.
    pub fn receber_quadro(&mut self, cores: &[[u8; 3]]) {
        for (i, c) in cores.iter().enumerate().take(self.pixels) {
            self.cores[i] = *c;
        }
        if !cores.is_empty() {
            self.latches += 1;
        }
    }

    /// Quantos resets (atualizações) a peça já viu com dados.
    pub fn latches(&self) -> u32 {
        self.latches
    }

    fn latch(&mut self) {
        let (trios, _) = self.bytes.as_chunks::<3>();
        for (i, g) in trios.iter().enumerate().take(self.pixels) {
            self.cores[i] = [g[1], g[0], g[2]]; // chega G, R, B
        }
        if !self.bytes.is_empty() {
            self.latches += 1;
        }
        self.bytes.clear();
        self.bits = 0;
        self.atual = 0;
        self.latch_em = None;
    }
}

impl Peca for NeoPixel {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "pixels").then_some(self.pixels as f64)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let n = validar(&INFO, nome, valor)? as usize;
        self.pixels = n;
        self.cores.resize(n, [0; 3]);
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino != PINO_DIN {
            return;
        }
        match nivel {
            Nivel::Alto => {
                if self.latch_em.is_some_and(|l| t >= l) {
                    self.latch();
                }
                self.latch_em = None;
                self.subida = Some(t);
            }
            Nivel::Baixo => {
                if let Some(s) = self.subida.take() {
                    let bit = (t - s) >= LIMITE_BIT;
                    self.atual = (self.atual << 1) | u8::from(bit);
                    self.bits += 1;
                    if self.bits == 8 {
                        if self.bytes.len() < self.pixels * 3 {
                            self.bytes.push(self.atual);
                        }
                        self.bits = 0;
                        self.atual = 0;
                    }
                }
                self.latch_em = Some(t + RESET);
            }
        }
    }

    fn avancar(&mut self, ate: Ns, _s: &mut Vec<EventoPeca>) {
        if self.latch_em.is_some_and(|l| ate >= l) {
            self.latch();
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.latch_em
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Cores(self.cores.clone())
    }
}
