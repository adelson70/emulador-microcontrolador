//! SPI a partir de eventos de pino: escravo ativo (`PortaSpi`, modos 0 e 3) e decodificador
//! passivo (modos 0 a 3). Ordem de bits MSB primeiro.

use crate::tipos::{EventoPeca, Nivel, Ns, Saida};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinhaSpi {
    Cs,
    Sck,
    Mosi,
    Miso,
}

/// O que o escravo faz com cada byte.
pub trait DispositivoSpi {
    /// CS desceu.
    fn selecionar(&mut self) {}
    /// CS subiu.
    fn desselecionar(&mut self) {}
    /// Chegou um byte do mestre (`mosi`). Devolve o byte que sairá no **próximo** envio:
    /// o escravo SPI só responde no byte seguinte, por isso cartão SD tem a latência de 1 byte.
    fn trocar(&mut self, mosi: u8) -> u8;
}

/// Motor de escravo SPI (amostra na subida do SCK, muda na descida: modos 0 e 3).
pub struct PortaSpi {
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

impl PortaSpi {
    pub fn nova(idx_miso: usize) -> Self {
        PortaSpi {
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
        disp: &mut impl DispositivoSpi,
        out: &mut Vec<EventoPeca>,
    ) {
        match linha {
            LinhaSpi::Miso => {}
            LinhaSpi::Mosi => self.mosi = nivel,
            LinhaSpi::Cs => {
                let antes = self.cs;
                self.cs = nivel;
                if antes == Nivel::Alto && nivel == Nivel::Baixo {
                    self.selecionado = true;
                    self.bits = 0;
                    self.rx = 0;
                    self.tx = 0xFF;
                    disp.selecionar();
                    self.bit_de_saida(t, out);
                } else if antes == Nivel::Baixo && nivel == Nivel::Alto {
                    self.selecionado = false;
                    disp.desselecionar();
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
                        self.tx = disp.trocar(self.rx);
                        self.bits = 0;
                        self.rx = 0;
                        // o primeiro bit do próximo byte sai na próxima descida
                    }
                } else {
                    self.bit_de_saida(t, out);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Decodificador passivo

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteSpi {
    pub t: Ns,
    pub mosi: u8,
    pub miso: u8,
}

/// Escuta CS/SCK/MOSI/MISO e devolve cada byte trocado.
pub struct DecodificadorSpi {
    modo: u8,
    cs: Nivel,
    sck: Nivel,
    mosi: Nivel,
    miso: Nivel,
    bits: u8,
    m: u8,
    s: u8,
}

impl DecodificadorSpi {
    /// `modo` 0 a 3 (CPOL = bit 1, CPHA = bit 0).
    pub fn novo(modo: u8) -> Self {
        let modo = modo & 3;
        DecodificadorSpi {
            modo,
            cs: Nivel::Alto,
            sck: if modo & 2 != 0 {
                Nivel::Alto
            } else {
                Nivel::Baixo
            },
            mosi: Nivel::Baixo,
            miso: Nivel::Baixo,
            bits: 0,
            m: 0,
            s: 0,
        }
    }

    pub fn ao_mudar(&mut self, t: Ns, linha: LinhaSpi, nivel: Nivel) -> Option<ByteSpi> {
        match linha {
            LinhaSpi::Mosi => self.mosi = nivel,
            LinhaSpi::Miso => self.miso = nivel,
            LinhaSpi::Cs => {
                self.cs = nivel;
                if nivel == Nivel::Baixo {
                    self.bits = 0;
                    self.m = 0;
                    self.s = 0;
                }
            }
            LinhaSpi::Sck => {
                let antes = self.sck;
                self.sck = nivel;
                if self.cs == Nivel::Alto || antes == nivel {
                    return None;
                }
                // amostra na subida nos modos 0 e 3 (CPOL xor CPHA = 0), na descida nos 1 e 2
                let amostra_na_subida = (self.modo >> 1) ^ (self.modo & 1) == 0;
                if (nivel == Nivel::Alto) == amostra_na_subida {
                    self.m = (self.m << 1) | u8::from(self.mosi == Nivel::Alto);
                    self.s = (self.s << 1) | u8::from(self.miso == Nivel::Alto);
                    self.bits += 1;
                    if self.bits == 8 {
                        let b = ByteSpi {
                            t,
                            mosi: self.m,
                            miso: self.s,
                        };
                        self.bits = 0;
                        self.m = 0;
                        self.s = 0;
                        return Some(b);
                    }
                }
            }
        }
        None
    }
}
