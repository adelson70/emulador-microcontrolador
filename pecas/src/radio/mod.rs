//! Peças de rádio (fase 4): SX1276 (LoRa) e nRF24L01+, ligadas ao "ar" do crate `radio`.
//!
//! Uma peça de rádio é uma `Peca` comum (pinos SPI, IRQ…) e também uma `PecaRadio`: devolve o
//! que fez no ar (`EventoAr`: escutar, transmitir) e recebe os quadros que o ar decidiu
//! entregar (`Entrega`). Quem integra junta as duas coisas; `BancadaRadio` é o integrador
//! mínimo usado nos testes e serve de modelo para a execução (ver `docs/progresso/f4-radio.md`).

mod bancada;
mod nrf24;
mod sx1276;

pub use bancada::BancadaRadio;
pub use nrf24::Nrf24;
pub(crate) use nrf24::INFO as INFO_NRF24;
pub use sx1276::Sx1276;
pub(crate) use sx1276::INFO as INFO_SX1276;

use crate::tipos::{EventoPeca, Nivel, Ns, Peca, Saida};
pub use ::radio::{Canal, Entrega, EventoAr};

/// Lado "ar" de uma peça de rádio.
pub trait PecaRadio: Peca {
    /// Tira o que a peça fez no ar desde a última chamada, em ordem de tempo.
    fn tirar_eventos_ar(&mut self) -> Vec<EventoAr>;
    /// O ar entregou um quadro em `entrega.t`. Chame `avancar` até `entrega.t` antes.
    fn receber(&mut self, entrega: &Entrega, saidas: &mut Vec<EventoPeca>);
}

/// O que um escravo SPI de rádio faz com cada byte. Diferente de `spi::DispositivoSpi`, sabe a
/// hora e escolhe o primeiro byte (o nRF24 devolve o STATUS durante o byte de comando).
pub(crate) trait DispositivoSpiRadio {
    /// CS desceu: devolve o byte que sai durante o primeiro byte.
    fn selecionar(&mut self, t: Ns) -> u8;
    /// CS subiu.
    fn desselecionar(&mut self, t: Ns);
    /// Chegou um byte do mestre; devolve o que sai no byte seguinte.
    fn trocar(&mut self, t: Ns, mosi: u8) -> u8;
}

/// Escravo SPI modo 0 (amostra na subida do SCK, muda na descida), MSB primeiro.
pub(crate) struct EscravoSpi {
    idx_miso: usize,
    cs: Nivel,
    sck: Nivel,
    mosi: Nivel,
    dirigindo: Saida,
    selecionado: bool,
    bits: u8,
    rx: u8,
    tx: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinhaSpi {
    Cs,
    Sck,
    Mosi,
}

impl EscravoSpi {
    pub fn novo(idx_miso: usize) -> Self {
        EscravoSpi {
            idx_miso,
            cs: Nivel::Alto,
            sck: Nivel::Baixo,
            mosi: Nivel::Baixo,
            dirigindo: Saida::Solto,
            selecionado: false,
            bits: 0,
            rx: 0,
            tx: 0xFF,
        }
    }

    fn dirigir(&mut self, t: Ns, s: Saida, out: &mut Vec<EventoPeca>) {
        if s != self.dirigindo {
            self.dirigindo = s;
            out.push(EventoPeca::Pino {
                t,
                pino: self.idx_miso,
                saida: s,
            });
        }
    }

    fn bit_de_saida(&mut self, t: Ns, out: &mut Vec<EventoPeca>) {
        let b = self.tx & (0x80 >> self.bits) != 0;
        self.dirigir(t, Saida::de_bit(b), out);
    }

    pub fn ao_mudar(
        &mut self,
        t: Ns,
        linha: LinhaSpi,
        nivel: Nivel,
        disp: &mut impl DispositivoSpiRadio,
        out: &mut Vec<EventoPeca>,
    ) {
        match linha {
            LinhaSpi::Mosi => self.mosi = nivel,
            LinhaSpi::Cs => {
                let antes = self.cs;
                self.cs = nivel;
                if antes == Nivel::Alto && nivel == Nivel::Baixo {
                    self.selecionado = true;
                    self.bits = 0;
                    self.rx = 0;
                    self.tx = disp.selecionar(t);
                    self.bit_de_saida(t, out);
                } else if antes == Nivel::Baixo && nivel == Nivel::Alto {
                    self.selecionado = false;
                    disp.desselecionar(t);
                    self.dirigir(t, Saida::Solto, out);
                }
            }
            LinhaSpi::Sck => {
                let antes = self.sck;
                self.sck = nivel;
                if !self.selecionado || antes == nivel {
                    return;
                }
                if nivel == Nivel::Alto {
                    self.rx = (self.rx << 1) | u8::from(self.mosi == Nivel::Alto);
                    self.bits += 1;
                    if self.bits == 8 {
                        self.tx = disp.trocar(t, self.rx);
                        self.bits = 0;
                        self.rx = 0;
                    }
                } else {
                    self.bit_de_saida(t, out);
                }
            }
        }
    }
}

/// Agenda de tarefas internas de um chip de rádio, em ordem de tempo.
pub(crate) struct Agenda<T> {
    itens: Vec<(Ns, T)>,
}

impl<T> Default for Agenda<T> {
    fn default() -> Self {
        Agenda { itens: vec![] }
    }
}

impl<T> Agenda<T> {
    pub fn agendar(&mut self, t: Ns, tarefa: T) {
        let pos = self.itens.partition_point(|x| x.0 <= t);
        self.itens.insert(pos, (t, tarefa));
    }
    pub fn proximo(&self) -> Option<Ns> {
        self.itens.first().map(|x| x.0)
    }
    /// Tira a primeira tarefa se ela vence até `ate`.
    pub fn tirar_ate(&mut self, ate: Ns) -> Option<(Ns, T)> {
        if self.itens.first().is_some_and(|x| x.0 <= ate) {
            Some(self.itens.remove(0))
        } else {
            None
        }
    }
    pub fn cancelar(&mut self, f: impl Fn(&T) -> bool) {
        self.itens.retain(|x| !f(&x.1));
    }
    pub fn tem(&self, f: impl Fn(&T) -> bool) -> bool {
        self.itens.iter().any(|x| f(&x.1))
    }
    pub fn limpar(&mut self) {
        self.itens.clear();
    }
}
