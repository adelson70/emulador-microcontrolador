//! Entradas de usuário: sensor de toque do ESP32, encoder rotativo KY-040 e teclado matricial
//! 4x4.

use crate::agenda::Agenda;
use crate::tipos::*;

// ---------------------------------------------------------------------------------------------
// Toque (touch) do ESP32

pub const INFO_TOUCH: InfoTipo = InfoTipo {
    id: "touch-esp32",
    nome: "Eletrodo de toque (touch do ESP32)",
    pinos: &["T"],
    propriedades: &[
        InfoPropriedade {
            nome: "tocado",
            padrao: 0.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "0 = solto, 1 = dedo encostado; valores no meio = dedo chegando perto.",
        },
        InfoPropriedade {
            nome: "capacitancia_pf",
            padrao: 20.0,
            min: 1.0,
            max: 1000.0,
            unidade: "pF",
            descricao: "Capacitância do eletrodo e do fio, sem dedo.",
        },
        InfoPropriedade {
            nome: "dedo_pf",
            padrao: 80.0,
            min: 0.0,
            max: 1000.0,
            unidade: "pF",
            descricao: "Capacitância que o dedo acrescenta ao encostar.",
        },
    ],
    criar: || Box::new(Touch::novo()),
};

/// Constante da contagem do ESP32 clássico: leitura ≈ K / C(pF). Calibrada para dar ~75 solto
/// (20 pF) e ~15 tocado (100 pF), a faixa que o `touchRead` costuma mostrar com um fio curto.
/// É uma aproximação, não medida em placa.
pub const K_TOUCH_ESP32: f64 = 1500.0;

/// Eletrodo de toque. Não tem lógica digital: apresenta uma capacitância ao pino
/// (`Analogico::Picofarads`). O periférico de toque do chip transforma em contagem; para o
/// ESP32 clássico use `leitura_esp32` (cai ao tocar, como o `touchRead`).
pub struct Touch {
    tocado: f64,
    base: f64,
    dedo: f64,
}

impl Touch {
    pub fn novo() -> Self {
        Touch {
            tocado: 0.0,
            base: 20.0,
            dedo: 80.0,
        }
    }

    /// Capacitância total no pino, em pF.
    pub fn capacitancia(&self) -> f64 {
        self.base + self.tocado * self.dedo
    }

    /// O que o `touchRead` do ESP32 clássico devolveria.
    pub fn leitura_esp32(&self) -> u16 {
        (K_TOUCH_ESP32 / self.capacitancia())
            .round()
            .clamp(0.0, 65535.0) as u16
    }
}

impl Peca for Touch {
    fn info(&self) -> &'static InfoTipo {
        &INFO_TOUCH
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "tocado" => Some(self.tocado),
            "capacitancia_pf" => Some(self.base),
            "dedo_pf" => Some(self.dedo),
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
        let v = validar(&INFO_TOUCH, nome, valor)?;
        match nome {
            "tocado" => self.tocado = v,
            "capacitancia_pf" => self.base = v,
            _ => self.dedo = v,
        }
        Ok(())
    }

    fn analogico(&self) -> Option<Analogico> {
        Some(Analogico::Picofarads(self.capacitancia()))
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Ligado(self.tocado >= 0.5)
    }
}

// ---------------------------------------------------------------------------------------------
// Encoder rotativo KY-040

pub const INFO_ENCODER: InfoTipo = InfoTipo {
    id: "encoder-ky040",
    nome: "Encoder rotativo KY-040",
    pinos: &["CLK", "DT", "SW", "VCC", "GND"],
    propriedades: &[
        InfoPropriedade {
            nome: "posicao",
            padrao: 0.0,
            min: -100_000.0,
            max: 100_000.0,
            unidade: "detentes",
            descricao:
                "Posição do eixo. Mudar gira o eixo até lá (+ = horário), um pulso por detente.",
        },
        InfoPropriedade {
            nome: "pressionado",
            padrao: 0.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = botão do eixo apertado (SW em baixo).",
        },
        InfoPropriedade {
            nome: "passo_ms",
            padrao: 2.0,
            min: 0.1,
            max: 1000.0,
            unidade: "ms",
            descricao: "Tempo para girar um detente (mão rápida ≈ 2 ms, devagar ≈ 50 ms).",
        },
    ],
    criar: || Box::new(Encoder::novo()),
};

const ENC_CLK: usize = 0;
const ENC_DT: usize = 1;
const ENC_SW: usize = 2;

/// Encoder de quadratura com 20 detentes por volta (EC11 do KY-040). Em repouso CLK e DT
/// ficam altos (pull-ups de 10 kΩ do módulo, aqui dirigidos em alto). Cada detente é um ciclo
/// completo: no sentido horário CLK desce antes de DT (CLK↓, DT↓, CLK↑, DT↑, um quarto de
/// `passo_ms` entre cada um); no anti-horário DT vem primeiro. Assim, na descida de CLK,
/// `DT != CLK` = horário, como nos exemplos do Arduino. SW é dreno aberto (precisa de
/// `INPUT_PULLUP`).
pub struct Encoder {
    posicao: i64,
    pressionado: bool,
    passo_ms: f64,
    agenda: Agenda,
    livre_em: Ns,
}

impl Encoder {
    pub fn novo() -> Self {
        let mut agenda = Agenda::default();
        for pino in [ENC_CLK, ENC_DT] {
            agenda.agendar(EventoPeca::Pino {
                t: 0,
                pino,
                saida: Saida::Alto,
            });
        }
        Encoder {
            posicao: 0,
            pressionado: false,
            passo_ms: 2.0,
            agenda,
            livre_em: 0,
        }
    }

    pub fn posicao(&self) -> i64 {
        self.posicao
    }

    fn girar(&mut self, t: Ns, detentes: i64) {
        let passo = (self.passo_ms * MS as f64) as Ns;
        let q = passo / 4;
        let (primeiro, segundo) = if detentes > 0 {
            (ENC_CLK, ENC_DT)
        } else {
            (ENC_DT, ENC_CLK)
        };
        let mut t0 = t.max(self.livre_em);
        for _ in 0..detentes.unsigned_abs() {
            let seq = [
                (primeiro, Saida::Baixo),
                (segundo, Saida::Baixo),
                (primeiro, Saida::Alto),
                (segundo, Saida::Alto),
            ];
            for (i, (pino, saida)) in seq.into_iter().enumerate() {
                self.agenda.agendar(EventoPeca::Pino {
                    t: t0 + i as Ns * q,
                    pino,
                    saida,
                });
            }
            t0 += passo;
        }
        self.livre_em = t0;
    }
}

impl Peca for Encoder {
    fn info(&self) -> &'static InfoTipo {
        &INFO_ENCODER
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "posicao" => Some(self.posicao as f64),
            "pressionado" => Some(f64::from(u8::from(self.pressionado))),
            "passo_ms" => Some(self.passo_ms),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        saidas: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO_ENCODER, nome, valor)?;
        match nome {
            "posicao" => {
                let nova = v.round() as i64;
                let d = nova - self.posicao;
                self.posicao = nova;
                if d != 0 {
                    self.girar(t, d);
                }
            }
            "pressionado" => {
                self.pressionado = v >= 0.5;
                saidas.push(EventoPeca::Pino {
                    t,
                    pino: ENC_SW,
                    saida: if self.pressionado {
                        Saida::Baixo
                    } else {
                        Saida::Solto
                    },
                });
            }
            _ => self.passo_ms = v,
        }
        self.agenda.emitir_ate(t, saidas);
        Ok(())
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.agenda.emitir_ate(ate, saidas);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo((self.posicao as f64 * 18.0).rem_euclid(360.0))
    }
}

// ---------------------------------------------------------------------------------------------
// Teclado matricial 4x4

pub const INFO_TECLADO: InfoTipo = InfoTipo {
    id: "teclado-4x4",
    nome: "Teclado matricial 4x4 (membrana)",
    pinos: &["R1", "R2", "R3", "R4", "C1", "C2", "C3", "C4"],
    propriedades: &[InfoPropriedade {
        nome: "tecla",
        padrao: 0.0,
        min: 0.0,
        max: 16.0,
        unidade: "",
        descricao:
            "Tecla apertada: 0 = nenhuma; 1 a 16 na ordem 1 2 3 A / 4 5 6 B / 7 8 9 C / * 0 # D.",
    }],
    criar: || Box::new(Teclado::novo()),
};

/// Rótulos na ordem das linhas (R1..R4) e colunas (C1..C4).
pub const TECLAS_4X4: [char; 16] = [
    '1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D',
];

/// Número da tecla (1 a 16) pelo rótulo.
pub fn numero_tecla(c: char) -> Option<u8> {
    TECLAS_4X4.iter().position(|x| *x == c).map(|i| i as u8 + 1)
}

/// Teclado de membrana: cada tecla é um contato entre a linha e a coluna dela (sem diodo).
/// Apertar gera `EventoPeca::Chave` entre `R<linha>` e `C<coluna>`; quem varre (biblioteca
/// Keypad) põe uma coluna em baixo por vez e lê as linhas com pull-up.
pub struct Teclado {
    tecla: u8,
}

impl Teclado {
    pub fn novo() -> Self {
        Teclado { tecla: 0 }
    }

    /// Rótulo da tecla apertada.
    pub fn tecla(&self) -> Option<char> {
        (self.tecla > 0).then(|| TECLAS_4X4[self.tecla as usize - 1])
    }

    fn contato(n: u8, fechada: bool, t: Ns) -> EventoPeca {
        let i = (n - 1) as usize;
        EventoPeca::Chave {
            t,
            a: i / 4,
            b: 4 + i % 4,
            fechada,
        }
    }
}

impl Peca for Teclado {
    fn info(&self) -> &'static InfoTipo {
        &INFO_TECLADO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "tecla").then_some(f64::from(self.tecla))
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        saidas: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let n = validar(&INFO_TECLADO, nome, valor)?.round() as u8;
        if n == self.tecla {
            return Ok(());
        }
        if self.tecla > 0 {
            saidas.push(Self::contato(self.tecla, false, t));
        }
        if n > 0 {
            saidas.push(Self::contato(n, true, t));
        }
        self.tecla = n;
        Ok(())
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Texto(
            self.tecla()
                .map(|c| vec![c.to_string()])
                .unwrap_or_default(),
        )
    }
}
