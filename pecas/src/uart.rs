//! UART genérica (8N1) a partir de eventos de pino: transmissor, receptor e a peça `uart`
//! (terminal serial do lado de fora do chip).
//!
//! Quadro 8N1: linha ociosa em alto, start bit baixo, 8 bits de dado (LSB primeiro), stop bit
//! alto. O tempo de bit é `1e9 / baud` ns; os instantes são calculados a partir do início do
//! quadro (sem acumular erro de arredondamento). O receptor amostra no meio de cada bit, como
//! uma UART de hardware; se o stop bit vier baixo, o byte é marcado como erro de quadro.

use crate::agenda::Agenda;
use crate::tipos::*;

/// Instante do bit `k` (0 = start) de um quadro que começa em `t0`.
fn instante(t0: Ns, bit_ns: f64, k: f64) -> Ns {
    t0 + (k * bit_ns).round() as Ns
}

/// Agenda bytes num pino, um quadro 8N1 depois do outro.
pub struct TransmissorUart {
    pino: usize,
    bit_ns: f64,
    livre_em: Ns,
}

impl TransmissorUart {
    pub fn novo(pino: usize, baud: f64) -> Self {
        TransmissorUart {
            pino,
            bit_ns: 1e9 / baud,
            livre_em: 0,
        }
    }

    pub fn definir_baud(&mut self, baud: f64) {
        self.bit_ns = 1e9 / baud;
    }

    /// Duração de um bit em ns.
    pub fn bit_ns(&self) -> f64 {
        self.bit_ns
    }

    /// Quando termina o último quadro já agendado.
    pub fn livre_em(&self) -> Ns {
        self.livre_em
    }

    /// Agenda `bytes` a partir de `t` (ou do fim do que já estava na fila). Devolve o instante
    /// em que o último stop bit termina.
    pub fn enviar(&mut self, t: Ns, bytes: &[u8], agenda: &mut Agenda) -> Ns {
        let mut t0 = t.max(self.livre_em);
        let pino = self.pino;
        for &b in bytes {
            let mut nivel_atual = true;
            // start bit + 8 dados + stop: só agenda as transições
            let bits = std::iter::once(false)
                .chain((0..8).map(|i| b & (1 << i) != 0))
                .chain(std::iter::once(true));
            for (k, bit) in bits.enumerate() {
                if bit != nivel_atual {
                    agenda.agendar(EventoPeca::Pino {
                        t: instante(t0, self.bit_ns, k as f64),
                        pino,
                        saida: Saida::de_bit(bit),
                    });
                    nivel_atual = bit;
                }
            }
            t0 = instante(t0, self.bit_ns, 10.0);
        }
        self.livre_em = t0;
        t0
    }
}

/// Um byte recebido (ou o erro de quadro, com o que foi lido).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteUart {
    Ok(u8),
    /// Stop bit veio baixo (baud errado, ruído ou BREAK).
    ErroQuadro(u8),
}

/// Receptor 8N1 que amostra no meio de cada bit.
pub struct ReceptorUart {
    bit_ns: f64,
    nivel: Nivel,
    inicio: Option<Ns>,
    /// Próxima amostra: 0 = confere o start bit, 1..=8 dados, 9 = stop.
    k: u8,
    dado: u8,
}

impl ReceptorUart {
    pub fn novo(baud: f64) -> Self {
        ReceptorUart {
            bit_ns: 1e9 / baud,
            nivel: Nivel::Alto,
            inicio: None,
            k: 0,
            dado: 0,
        }
    }

    pub fn definir_baud(&mut self, baud: f64) {
        self.bit_ns = 1e9 / baud;
        self.inicio = None;
    }

    fn amostra(&self, ini: Ns) -> Ns {
        instante(ini, self.bit_ns, f64::from(self.k) + 0.5)
    }

    /// Resolve as amostras que vencem antes de `t` (`inclusive` = também em `t`).
    fn resolver(&mut self, t: Ns, inclusive: bool, saida: &mut Vec<ByteUart>) {
        while let Some(ini) = self.inicio {
            let ts = self.amostra(ini);
            if ts > t || (ts == t && !inclusive) {
                break;
            }
            let b = self.nivel.alto();
            match self.k {
                0 if b => {
                    // pulso curto demais: não era start bit
                    self.inicio = None;
                    continue;
                }
                0 => {}
                1..=8 => self.dado |= u8::from(b) << (self.k - 1),
                _ => {
                    saida.push(if b {
                        ByteUart::Ok(self.dado)
                    } else {
                        ByteUart::ErroQuadro(self.dado)
                    });
                    self.inicio = None;
                    continue;
                }
            }
            self.k += 1;
        }
    }

    /// A linha mudou de nível em `t`.
    pub fn ao_mudar(&mut self, t: Ns, nivel: Nivel, saida: &mut Vec<ByteUart>) {
        self.resolver(t, false, saida);
        self.nivel = nivel;
        if self.inicio.is_none() && nivel == Nivel::Baixo {
            self.inicio = Some(t);
            self.k = 0;
            self.dado = 0;
        }
    }

    /// Hora da próxima amostra pendente (para fechar o último byte sem esperar outra borda).
    pub fn proximo(&self) -> Option<Ns> {
        self.inicio.map(|ini| self.amostra(ini))
    }

    pub fn avancar(&mut self, ate: Ns, saida: &mut Vec<ByteUart>) {
        self.resolver(ate, true, saida);
    }
}

pub const INFO: InfoTipo = InfoTipo {
    id: "uart",
    nome: "Terminal serial (UART genérica)",
    pinos: &["TX", "RX", "GND"],
    propriedades: &[
        InfoPropriedade {
            nome: "baud",
            padrao: 115200.0,
            min: 300.0,
            max: 2_000_000.0,
            unidade: "bit/s",
            descricao: "Velocidade (8N1).",
        },
        InfoPropriedade {
            nome: "enviar_byte",
            padrao: 0.0,
            min: 0.0,
            max: 255.0,
            unidade: "",
            descricao: "Mudar o valor manda esse byte pelo TX (fila depois do que já está saindo).",
        },
    ],
    criar: || Box::new(Uart::nova()),
};

const PINO_TX: usize = 0;
const PINO_RX: usize = 1;
/// Linhas guardadas para o desenho.
const MAX_LINHAS: usize = 20;

/// Terminal serial: o que chega no `RX` (vindo do TX do chip) vira texto; o que se manda sai no
/// `TX` (para o RX do chip). Idle em alto desde o instante 0.
pub struct Uart {
    baud: f64,
    ultimo_enviado: f64,
    tx: TransmissorUart,
    rx: ReceptorUart,
    agenda: Agenda,
    recebidos: Vec<u8>,
    erros: u32,
    iniciado: bool,
}

impl Uart {
    pub fn nova() -> Self {
        let mut agenda = Agenda::default();
        agenda.agendar(EventoPeca::Pino {
            t: 0,
            pino: PINO_TX,
            saida: Saida::Alto,
        });
        Uart {
            baud: 115200.0,
            ultimo_enviado: 0.0,
            tx: TransmissorUart::novo(PINO_TX, 115200.0),
            rx: ReceptorUart::novo(115200.0),
            agenda,
            recebidos: vec![],
            erros: 0,
            iniciado: false,
        }
    }

    /// Bytes recebidos no RX até agora (sem os que tiveram erro de quadro).
    pub fn recebidos(&self) -> &[u8] {
        &self.recebidos
    }

    /// Recebidos como texto (UTF-8 com substituição).
    pub fn texto(&self) -> String {
        String::from_utf8_lossy(&self.recebidos).into_owned()
    }

    /// Quantos bytes chegaram com erro de quadro.
    pub fn erros_de_quadro(&self) -> u32 {
        self.erros
    }

    pub fn limpar(&mut self) {
        self.recebidos.clear();
    }

    /// Manda `bytes` pelo TX a partir de `t`. Os eventos já vencidos vão para `saidas`; o resto
    /// sai por `avancar`.
    pub fn enviar(&mut self, t: Ns, bytes: &[u8], saidas: &mut Vec<EventoPeca>) {
        self.tx.enviar(t, bytes, &mut self.agenda);
        self.agenda.emitir_ate(t, saidas);
    }

    fn guardar(&mut self, v: Vec<ByteUart>) {
        for b in v {
            match b {
                ByteUart::Ok(x) => self.recebidos.push(x),
                ByteUart::ErroQuadro(_) => self.erros += 1,
            }
        }
    }
}

impl Peca for Uart {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "baud" => Some(self.baud),
            "enviar_byte" => Some(self.ultimo_enviado),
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
        let v = validar(&INFO, nome, valor)?;
        if nome == "baud" {
            self.baud = v;
            self.tx.definir_baud(v);
            self.rx.definir_baud(v);
        } else {
            self.ultimo_enviado = v.round();
            // a peça nasce com o padrão 0: só manda quando alguém muda de fato
            if self.iniciado || t > 0 {
                self.enviar(t, &[v.round() as u8], saidas);
            }
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino == PINO_RX {
            self.iniciado = true;
            let mut v = vec![];
            self.rx.ao_mudar(t, nivel, &mut v);
            self.guardar(v);
        }
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.iniciado = true;
        self.agenda.emitir_ate(ate, saidas);
        let mut v = vec![];
        self.rx.avancar(ate, &mut v);
        self.guardar(v);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        match (self.agenda.proximo(), self.rx.proximo()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        let texto = self.texto();
        let linhas: Vec<String> = texto.lines().map(str::to_string).collect();
        let ini = linhas.len().saturating_sub(MAX_LINHAS);
        EstadoVisual::Texto(linhas[ini..].to_vec())
    }
}
