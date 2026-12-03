//! Tipos comuns: tempo, níveis, eventos e o trait `Peca`.

use std::any::Any;

/// Tempo emulado em nanossegundos.
pub type Ns = u64;
pub const US: Ns = 1_000;
pub const MS: Ns = 1_000_000;
pub const S: Ns = 1_000_000_000;

/// Nível lógico de um nó (já resolvido pelo circuito: inclui pull-up e quem mais dirige).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Nivel {
    Baixo,
    Alto,
}

impl Nivel {
    pub fn alto(self) -> bool {
        self == Nivel::Alto
    }
}

impl From<bool> for Nivel {
    fn from(b: bool) -> Self {
        if b {
            Nivel::Alto
        } else {
            Nivel::Baixo
        }
    }
}

/// O que a peça dirige num pino. `Solto` = alta impedância (dreno aberto liberado).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Saida {
    Solto,
    Baixo,
    Alto,
}

impl Saida {
    pub fn de_bit(b: bool) -> Self {
        if b {
            Saida::Alto
        } else {
            Saida::Baixo
        }
    }
}

/// Algo que a peça faz no circuito, com a hora exata.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventoPeca {
    /// A peça passa a dirigir `pino` (índice em `Peca::pinos`) com `saida`.
    Pino { t: Ns, pino: usize, saida: Saida },
    /// Contato interno entre dois pinos da peça (botão, contatos do relé).
    Chave {
        t: Ns,
        a: usize,
        b: usize,
        fechada: bool,
    },
}

impl EventoPeca {
    pub fn t(&self) -> Ns {
        match self {
            EventoPeca::Pino { t, .. } | EventoPeca::Chave { t, .. } => *t,
        }
    }
}

/// Valor analógico que a peça apresenta ao circuito (peças sem lógica digital).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Analogico {
    /// Resistência entre os dois pinos (LDR, NTC).
    Ohms(f64),
    /// Divisor: tensão do pino de saída ÷ (VCC − GND), de 0.0 a 1.0 (potenciômetro).
    Razao(f64),
    /// Capacitância do pino ao terra, em pF (eletrodo de toque do ESP32).
    Picofarads(f64),
}

/// O que a interface deve desenhar.
#[derive(Clone, Debug, PartialEq)]
pub enum EstadoVisual {
    Nenhum,
    Ligado(bool),
    /// Ângulo em graus (servo).
    Angulo(f64),
    /// Frequência em Hz (buzzer); 0 = mudo.
    Frequencia(f64),
    /// Cores RGB (NeoPixel).
    Cores(Vec<[u8; 3]>),
    /// Linhas de texto (LCD).
    Texto(Vec<String>),
    /// Tela monocromática: 1 bit por pixel, linha a linha, MSB primeiro, cada linha
    /// preenchida até o byte (`ceil(largura/8)` bytes por linha).
    Bits {
        largura: usize,
        altura: usize,
        dados: Vec<u8>,
    },
}

/// Propriedade ajustável de uma peça (catálogo e interface).
#[derive(Clone, Copy, Debug)]
pub struct InfoPropriedade {
    pub nome: &'static str,
    pub padrao: f64,
    pub min: f64,
    pub max: f64,
    pub unidade: &'static str,
    pub descricao: &'static str,
}

/// Descrição estática de um tipo de peça.
pub struct InfoTipo {
    pub id: &'static str,
    pub nome: &'static str,
    pub pinos: &'static [&'static str],
    pub propriedades: &'static [InfoPropriedade],
    pub criar: fn() -> Box<dyn Peca>,
}

/// Uma peça. Recebe eventos de pino datados em ns e devolve o que passa a dirigir.
///
/// Contrato com quem integra (o circuito):
/// - os eventos chegam em ordem de tempo;
/// - antes de entregar um evento em `t`, chame `avancar(t)` se `proximo_evento()` for ≤ `t`;
/// - `ao_mudar_pino` recebe o nível **resolvido** do nó (inclui o que a própria peça dirige);
/// - alimentação (VCC/GND) não é modelada aqui: o circuito avisa pino solto ou sem energia.
pub trait Peca {
    fn info(&self) -> &'static InfoTipo;

    fn tipo(&self) -> &'static str {
        self.info().id
    }
    fn pinos(&self) -> &'static [&'static str] {
        self.info().pinos
    }
    fn indice_pino(&self, nome: &str) -> Option<usize> {
        self.pinos().iter().position(|p| *p == nome)
    }
    fn propriedades(&self) -> &'static [InfoPropriedade] {
        self.info().propriedades
    }

    /// Valor atual de uma propriedade.
    fn propriedade(&self, _nome: &str) -> Option<f64> {
        None
    }
    /// Muda uma propriedade em `t` (apertar botão, mudar a temperatura…). Pode gerar eventos.
    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        _valor: f64,
        _saidas: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        Err(format!(
            "a peça {} não tem a propriedade {nome}",
            self.tipo()
        ))
    }

    /// Um pino da peça mudou de nível em `t`.
    fn ao_mudar_pino(
        &mut self,
        _t: Ns,
        _pino: usize,
        _nivel: Nivel,
        _saidas: &mut Vec<EventoPeca>,
    ) {
    }

    /// Executa os eventos internos agendados até `ate` (inclusive), em ordem.
    fn avancar(&mut self, _ate: Ns, _saidas: &mut Vec<EventoPeca>) {}

    /// Hora do próximo evento interno agendado.
    fn proximo_evento(&self) -> Option<Ns> {
        None
    }

    fn analogico(&self) -> Option<Analogico> {
        None
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Nenhum
    }

    /// Para os testes e a interface acessarem o tipo concreto (framebuffer, cartão SD…).
    fn como_any(&self) -> &dyn Any;

    /// Acesso mutável ao tipo concreto (mandar bytes por uma UART, por exemplo). Quem usa
    /// `como_any!()` já ganha esta; o padrão devolve `None`.
    fn como_any_mut(&mut self) -> Option<&mut dyn Any> {
        None
    }
}

/// Implementa `como_any` dentro de um `impl Peca for X`.
#[macro_export]
macro_rules! como_any {
    () => {
        fn como_any(&self) -> &dyn ::std::any::Any {
            self
        }
        fn como_any_mut(&mut self) -> Option<&mut dyn ::std::any::Any> {
            Some(self)
        }
    };
}

/// Confere nome e faixa de uma propriedade; devolve o valor aceito.
pub(crate) fn validar(info: &InfoTipo, nome: &str, valor: f64) -> Result<f64, String> {
    let p = info
        .propriedades
        .iter()
        .find(|p| p.nome == nome)
        .ok_or_else(|| format!("a peça {} não tem a propriedade {nome}", info.id))?;
    if !valor.is_finite() || valor < p.min || valor > p.max {
        return Err(format!(
            "{nome} fora da faixa ({} a {} {})",
            p.min, p.max, p.unidade
        ));
    }
    Ok(valor)
}
