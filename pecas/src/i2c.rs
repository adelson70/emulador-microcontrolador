//! I2C a partir de eventos de pino: escravo ativo (`PortaI2c`) e decodificador passivo.
//!
//! O escravo segue o protocolo bit a bit pelas bordas de SCL/SDA: START/STOP (SDA muda com
//! SCL alto), endereço de 7 bits + R/W, ACK no 9º pulso, leitura com ACK/NACK do mestre.
//! Velocidade não importa: só a ordem das bordas.

use crate::tipos::{EventoPeca, Nivel, Ns, Saida};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinhaI2c {
    Scl,
    Sda,
}

/// O que a peça faz quando o mestre fala com ela.
pub trait DispositivoI2c {
    /// Endereço de 7 bits.
    fn endereco(&self) -> u8;
    /// Endereço reconhecido; `leitura` = o mestre vai ler.
    fn iniciar(&mut self, _leitura: bool) {}
    /// Byte escrito pelo mestre. Devolve `true` para dar ACK.
    fn escrever(&mut self, byte: u8) -> bool;
    /// Próximo byte que o mestre lê.
    fn ler(&mut self) -> u8;
    /// STOP (ou novo START) depois de ter sido endereçado.
    fn parar(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fase {
    Ocioso,
    /// Recebendo bits do mestre (endereço ou dado).
    Rx,
    /// Nós dirigindo o ACK do byte recebido (9º pulso).
    AckEscravo,
    /// Enviando bits ao mestre.
    Tx,
    /// 9º pulso de uma leitura: o mestre responde ACK/NACK.
    AckMestre,
    /// Não é conosco (ou NACK): ignora até STOP/START.
    Ignorar,
}

/// Motor de escravo I2C de uma peça.
pub struct PortaI2c {
    idx_scl: usize,
    idx_sda: usize,
    scl: Nivel,
    sda: Nivel,
    dirigindo: Saida,
    fase: Fase,
    bits: u8,
    atual: u8,
    primeiro: bool,
    enderecado: bool,
    leitura: bool,
    ack_pendente: bool,
    mestre_ack: bool,
    saindo: u8,
}

impl PortaI2c {
    pub fn nova(idx_scl: usize, idx_sda: usize) -> Self {
        PortaI2c {
            idx_scl,
            idx_sda,
            scl: Nivel::Alto,
            sda: Nivel::Alto,
            dirigindo: Saida::Solto,
            fase: Fase::Ocioso,
            bits: 0,
            atual: 0,
            primeiro: true,
            enderecado: false,
            leitura: false,
            ack_pendente: false,
            mestre_ack: false,
            saindo: 0,
        }
    }

    /// Qual linha é o pino `pino` da peça, se for uma das duas.
    pub fn linha_de(&self, pino: usize) -> Option<LinhaI2c> {
        if pino == self.idx_scl {
            Some(LinhaI2c::Scl)
        } else if pino == self.idx_sda {
            Some(LinhaI2c::Sda)
        } else {
            None
        }
    }

    fn dirigir(&mut self, t: Ns, s: Saida, out: &mut Vec<EventoPeca>) {
        if s != self.dirigindo {
            self.dirigindo = s;
            out.push(EventoPeca::Pino {
                t,
                pino: self.idx_sda,
                saida: s,
            });
        }
    }

    fn comecar(&mut self, t: Ns, disp: &mut impl DispositivoI2c, out: &mut Vec<EventoPeca>) {
        if self.enderecado {
            disp.parar();
        }
        self.enderecado = false;
        self.fase = Fase::Rx;
        self.bits = 0;
        self.atual = 0;
        self.primeiro = true;
        self.dirigir(t, Saida::Solto, out);
    }

    fn terminar(&mut self, t: Ns, disp: &mut impl DispositivoI2c, out: &mut Vec<EventoPeca>) {
        if self.enderecado {
            disp.parar();
        }
        self.enderecado = false;
        self.fase = Fase::Ocioso;
        self.dirigir(t, Saida::Solto, out);
    }

    fn carregar_byte(&mut self, t: Ns, disp: &mut impl DispositivoI2c, out: &mut Vec<EventoPeca>) {
        self.saindo = disp.ler();
        self.bits = 0;
        self.fase = Fase::Tx;
        let b = self.saindo & 0x80 != 0;
        self.dirigir(t, if b { Saida::Solto } else { Saida::Baixo }, out);
    }

    /// Chame quando SCL ou SDA muda de nível (nível resolvido do nó).
    pub fn ao_mudar(
        &mut self,
        t: Ns,
        linha: LinhaI2c,
        nivel: Nivel,
        disp: &mut impl DispositivoI2c,
        out: &mut Vec<EventoPeca>,
    ) {
        match linha {
            LinhaI2c::Sda => {
                let antes = self.sda;
                self.sda = nivel;
                if self.scl == Nivel::Alto && antes != nivel {
                    if nivel == Nivel::Baixo {
                        self.comecar(t, disp, out);
                    } else {
                        self.terminar(t, disp, out);
                    }
                }
            }
            LinhaI2c::Scl => {
                let antes = self.scl;
                self.scl = nivel;
                if antes == Nivel::Baixo && nivel == Nivel::Alto {
                    self.subida(disp);
                } else if antes == Nivel::Alto && nivel == Nivel::Baixo {
                    self.descida(t, disp, out);
                }
            }
        }
    }

    fn subida(&mut self, disp: &mut impl DispositivoI2c) {
        match self.fase {
            Fase::Rx => {
                self.atual = (self.atual << 1) | u8::from(self.sda == Nivel::Alto);
                self.bits += 1;
                if self.bits == 8 {
                    if self.primeiro {
                        let endereco = self.atual >> 1;
                        let leitura = self.atual & 1 != 0;
                        if endereco == disp.endereco() {
                            self.primeiro = false;
                            self.enderecado = true;
                            self.leitura = leitura;
                            disp.iniciar(leitura);
                            self.ack_pendente = true;
                        } else {
                            self.ack_pendente = false;
                        }
                    } else {
                        self.ack_pendente = disp.escrever(self.atual);
                    }
                }
            }
            Fase::AckMestre => self.mestre_ack = self.sda == Nivel::Baixo,
            _ => {}
        }
    }

    fn descida(&mut self, t: Ns, disp: &mut impl DispositivoI2c, out: &mut Vec<EventoPeca>) {
        match self.fase {
            Fase::Rx if self.bits == 8 => {
                if self.ack_pendente {
                    self.dirigir(t, Saida::Baixo, out);
                    self.fase = Fase::AckEscravo;
                } else {
                    self.fase = Fase::Ignorar;
                }
            }
            Fase::AckEscravo => {
                self.dirigir(t, Saida::Solto, out);
                if self.leitura {
                    self.carregar_byte(t, disp, out);
                } else {
                    self.fase = Fase::Rx;
                    self.bits = 0;
                    self.atual = 0;
                }
            }
            Fase::Tx => {
                self.bits += 1;
                if self.bits < 8 {
                    let b = self.saindo & (0x80 >> self.bits) != 0;
                    self.dirigir(t, if b { Saida::Solto } else { Saida::Baixo }, out);
                } else {
                    self.dirigir(t, Saida::Solto, out);
                    self.fase = Fase::AckMestre;
                }
            }
            Fase::AckMestre => {
                if self.mestre_ack {
                    self.carregar_byte(t, disp, out);
                } else {
                    self.fase = Fase::Ignorar;
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Decodificador passivo (analisador lógico)

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventoI2c {
    Start {
        t: Ns,
    },
    /// Primeiro byte depois do START. `ack` = o escravo respondeu.
    Endereco {
        t: Ns,
        endereco: u8,
        leitura: bool,
        ack: bool,
    },
    Dado {
        t: Ns,
        valor: u8,
        ack: bool,
    },
    Stop {
        t: Ns,
    },
}

/// Uma transação (START … STOP) montada a partir dos eventos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransacaoI2c {
    pub t: Ns,
    pub endereco: u8,
    pub leitura: bool,
    /// O endereço teve ACK?
    pub ack: bool,
    pub dados: Vec<u8>,
}

/// Escuta SCL/SDA sem dirigir nada e devolve o que passou no barramento.
pub struct DecodificadorI2c {
    scl: Nivel,
    sda: Nivel,
    ativo: bool,
    bits: u8,
    atual: u8,
    primeiro: bool,
    ultimo_endereco: Option<(u8, bool)>,
}

impl Default for DecodificadorI2c {
    fn default() -> Self {
        DecodificadorI2c {
            scl: Nivel::Alto,
            sda: Nivel::Alto,
            ativo: false,
            bits: 0,
            atual: 0,
            primeiro: true,
            ultimo_endereco: None,
        }
    }
}

impl DecodificadorI2c {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn ao_mudar(&mut self, t: Ns, linha: LinhaI2c, nivel: Nivel, eventos: &mut Vec<EventoI2c>) {
        match linha {
            LinhaI2c::Sda => {
                let antes = self.sda;
                self.sda = nivel;
                if self.scl == Nivel::Alto && antes != nivel {
                    if nivel == Nivel::Baixo {
                        self.ativo = true;
                        self.bits = 0;
                        self.atual = 0;
                        self.primeiro = true;
                        eventos.push(EventoI2c::Start { t });
                    } else if self.ativo {
                        self.ativo = false;
                        eventos.push(EventoI2c::Stop { t });
                    }
                }
            }
            LinhaI2c::Scl => {
                let antes = self.scl;
                self.scl = nivel;
                if antes == Nivel::Baixo && nivel == Nivel::Alto && self.ativo {
                    let bit = self.sda == Nivel::Alto;
                    if self.bits < 8 {
                        self.atual = (self.atual << 1) | u8::from(bit);
                        self.bits += 1;
                    } else {
                        let ack = !bit;
                        if self.primeiro {
                            let (endereco, leitura) = (self.atual >> 1, self.atual & 1 != 0);
                            self.ultimo_endereco = Some((endereco, leitura));
                            eventos.push(EventoI2c::Endereco {
                                t,
                                endereco,
                                leitura,
                                ack,
                            });
                            self.primeiro = false;
                        } else {
                            eventos.push(EventoI2c::Dado {
                                t,
                                valor: self.atual,
                                ack,
                            });
                        }
                        self.bits = 0;
                        self.atual = 0;
                    }
                }
            }
        }
    }

    /// Endereço e sentido da última transação vista.
    pub fn ultimo_endereco(&self) -> Option<(u8, bool)> {
        self.ultimo_endereco
    }
}

/// Junta os eventos em transações (START repetido abre outra).
pub fn agrupar(eventos: &[EventoI2c]) -> Vec<TransacaoI2c> {
    let mut v: Vec<TransacaoI2c> = Vec::new();
    let mut aberta = false;
    for e in eventos {
        match e {
            EventoI2c::Start { .. } => aberta = false,
            EventoI2c::Endereco {
                t,
                endereco,
                leitura,
                ack,
            } => {
                v.push(TransacaoI2c {
                    t: *t,
                    endereco: *endereco,
                    leitura: *leitura,
                    ack: *ack,
                    dados: vec![],
                });
                aberta = true;
            }
            EventoI2c::Dado { valor, .. } if aberta => v.last_mut().unwrap().dados.push(*valor),
            _ => {}
        }
    }
    v
}
