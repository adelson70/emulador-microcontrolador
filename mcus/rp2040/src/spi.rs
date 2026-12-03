//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/spi.ts`. Copyright (c) 2021
//! Uri Shaked.
//!
//! SPI (ARM PL022) em modo mestre, formato Motorola, quadros de 4 a 16 bits, FIFOs de 8.
//!
//! Diferenças em relação ao rp2040js: lá o quadro termina na hora (`onTransmit`); aqui cada
//! quadro dura `bits × período do SCK` e gera a forma de onda nos pinos (SCK, MOSI e CSn com os
//! modos CPOL/CPHA) para as peças do circuito decodificarem. O byte que volta (MISO) vem de um
//! [`DispositivoSpi`] ligado pelo dono do emulador ou, sem ele, do nível do pino MISO.

use std::collections::VecDeque;

/// Papéis dos pinos de SPI (GPIO `p`: `p % 4`).
pub const PAPEL_RX: u8 = 0;
pub const PAPEL_CS: u8 = 1;
pub const PAPEL_SCK: u8 = 2;
pub const PAPEL_TX: u8 = 3;

/// Máscara dos GPIO com o papel `papel` no SPI `n`.
pub fn pinos(n: usize, papel: u8) -> u32 {
    (0..30u32)
        .filter(|p| (p / 8) as usize % 2 == n && (p % 4) as u8 == papel)
        .fold(0, |m, p| m | (1 << p))
}

/// Peça SPI ligada direto ao controlador (sem passar pelos pinos).
pub trait DispositivoSpi: Send {
    /// Recebe o quadro enviado e devolve o que a peça põe no MISO.
    fn transferir(&mut self, enviado: u16) -> u16;
}

/// Uma mudança de linha agendada (para o barramento aplicar no instante certo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Linha {
    pub tempo_ps: u64,
    pub papel: u8,
    pub nivel: bool,
}

#[derive(Debug, Clone)]
pub struct Spi {
    cr0: u32,
    cr1: u32,
    cpsr: u32,
    imsc: u32,
    ris_erros: u32,
    dmacr: u32,
    pub tx: VecDeque<u16>,
    pub rx: VecDeque<u16>,
    /// Quadro em curso: (termina em, valor recebido).
    quadro: Option<(u64, u16)>,
    /// Quadros enviados (para inspeção nos testes e no dono do emulador).
    pub enviados: Vec<u16>,
}

impl Default for Spi {
    fn default() -> Self {
        Self::novo()
    }
}

impl Spi {
    pub fn novo() -> Self {
        Spi {
            cr0: 0,
            cr1: 0,
            cpsr: 0,
            imsc: 0,
            ris_erros: 0,
            dmacr: 0,
            tx: VecDeque::new(),
            rx: VecDeque::new(),
            quadro: None,
            enviados: Vec::new(),
        }
    }

    fn bits(&self) -> u32 {
        (self.cr0 & 0xf) + 1
    }
    fn habilitado(&self) -> bool {
        self.cr1 & 2 != 0
    }
    pub fn cpol(&self) -> bool {
        self.cr0 & (1 << 6) != 0
    }
    fn cpha(&self) -> bool {
        self.cr0 & (1 << 7) != 0
    }

    fn ris(&self) -> u32 {
        let mut r = self.ris_erros;
        if self.tx.len() <= 4 {
            r |= 1 << 3; // TX
        }
        if self.rx.len() >= 4 {
            r |= 1 << 2; // RX
        }
        r
    }

    pub fn irq(&self) -> bool {
        self.ris() & self.imsc != 0
    }

    pub fn dreq(&self, rx: bool) -> bool {
        if rx {
            self.dmacr & 1 != 0 && !self.rx.is_empty()
        } else {
            self.dmacr & 2 != 0 && self.tx.len() < 8
        }
    }

    pub fn proximo_ps(&self) -> Option<u64> {
        self.quadro.map(|q| q.0)
    }

    /// Período do SCK em ps.
    fn periodo_ps(&self, clk_peri: u32) -> u64 {
        let scr = u64::from((self.cr0 >> 8) & 0xff);
        let div = u64::from(self.cpsr.max(2)) * (1 + scr);
        (div * 1_000_000_000_000 / u64::from(clk_peri.max(1))).max(1)
    }

    /// Começa o próximo quadro, se houver. `trocar` faz a troca com a peça.
    fn iniciar(
        &mut self,
        agora: u64,
        clk_peri: u32,
        trocar: &mut dyn FnMut(u16) -> u16,
        linhas: &mut Vec<Linha>,
    ) {
        if self.quadro.is_some() || !self.habilitado() {
            return;
        }
        let Some(v) = self.tx.pop_front() else {
            return;
        };
        let bits = self.bits();
        let per = self.periodo_ps(clk_peri);
        let meio = per / 2;
        let (cpol, cpha) = (self.cpol(), self.cpha());
        let mut l = |t: u64, papel: u8, nivel: bool| {
            linhas.push(Linha {
                tempo_ps: t,
                papel,
                nivel,
            })
        };
        l(agora, PAPEL_CS, false);
        for i in 0..bits {
            let bit = v & (1 << (bits - 1 - i)) != 0;
            let t = agora + u64::from(i) * per;
            if cpha {
                // dado muda na primeira borda, amostra na segunda
                l(t, PAPEL_SCK, !cpol);
                l(t, PAPEL_TX, bit);
                l(t + meio, PAPEL_SCK, cpol);
            } else {
                l(t, PAPEL_TX, bit);
                l(t + meio, PAPEL_SCK, !cpol);
                l(t + per, PAPEL_SCK, cpol);
            }
        }
        let fim = agora + u64::from(bits) * per;
        l(fim, PAPEL_CS, true);
        self.enviados.push(v);
        let recebido = trocar(v) & ((1u32 << bits) - 1) as u16;
        self.quadro = Some((fim, recebido));
    }

    /// Termina quadros cujo instante chegou e começa os seguintes.
    pub fn avancar(
        &mut self,
        agora: u64,
        clk_peri: u32,
        trocar: &mut dyn FnMut(u16) -> u16,
        linhas: &mut Vec<Linha>,
    ) -> bool {
        let mut mudou = false;
        while let Some((fim, v)) = self.quadro {
            if fim > agora {
                break;
            }
            self.quadro = None;
            if self.rx.len() < 8 {
                self.rx.push_back(v);
            } else {
                self.ris_erros |= 1; // overrun
            }
            mudou = true;
            self.iniciar(fim, clk_peri, trocar, linhas);
        }
        mudou
    }

    pub fn ler(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.cr0,
            0x04 => self.cr1,
            0x08 => u32::from(self.rx.pop_front().unwrap_or(0)),
            0x0c => {
                let ocupado = self.quadro.is_some() || !self.tx.is_empty();
                u32::from(self.tx.is_empty())
                    | (u32::from(self.tx.len() < 8) << 1)
                    | (u32::from(!self.rx.is_empty()) << 2)
                    | (u32::from(self.rx.len() >= 8) << 3)
                    | (u32::from(ocupado) << 4)
            }
            0x10 => self.cpsr,
            0x14 => self.imsc,
            0x18 => self.ris(),
            0x1c => self.ris() & self.imsc,
            0x24 => self.dmacr,
            0xfe0 => 0x22,
            0xfe4 => 0x10,
            0xfe8 => 0x34,
            0xff0 => 0x0d,
            0xff4 => 0xf0,
            0xff8 => 0x05,
            0xffc => 0xb1,
            _ => 0,
        }
    }

    pub fn escrever(
        &mut self,
        off: u32,
        v: u32,
        agora: u64,
        clk_peri: u32,
        trocar: &mut dyn FnMut(u16) -> u16,
        linhas: &mut Vec<Linha>,
    ) {
        match off {
            0x00 => self.cr0 = v & 0xffff,
            0x04 => {
                self.cr1 = v & 0xf;
                self.iniciar(agora, clk_peri, trocar, linhas);
            }
            0x08 => {
                if self.tx.len() < 8 {
                    let mascara = (1u32 << self.bits()) - 1;
                    self.tx.push_back((v & mascara) as u16);
                    self.iniciar(agora, clk_peri, trocar, linhas);
                }
            }
            0x10 => self.cpsr = v & 0xfe,
            0x14 => self.imsc = v & 0xf,
            0x20 => self.ris_erros &= !(v & 3),
            0x24 => self.dmacr = v & 3,
            _ => {}
        }
    }
}
