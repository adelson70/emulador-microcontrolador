//! Ponte H L298N (módulo de duas pontes) e motor DC.
//!
//! **L298N.** Por ponte (A: ENA, IN1, IN2 → OUT1, OUT2; B: ENB, IN3, IN4 → OUT3, OUT4), pela
//! tabela do datasheet: EN alto e IN1 ≠ IN2 → o motor gira (OUT segue IN); EN alto e IN1 = IN2
//! → freio rápido (as duas saídas no mesmo nível); EN baixo → saídas soltas (motor livre).
//! As saídas mudam 2 µs depois da entrada (atraso típico de ligação do datasheet, T ≈ 1,5 a
//! 2 µs; aqui o mesmo para todas as transições). No módulo, o jumper de ENA/ENB prende o
//! enable em alto: com `jumper_ena` = 1 o pino ENA é ignorado.
//!
//! **Motor DC.** Tensão nos terminais = nível de M1 − nível de M2 (−1, 0 ou +1 vez a tensão
//! nominal). Modelo de primeira ordem: a rotação tende a `rpm_max` × tensão com constante de
//! tempo `constante_ms`; em PWM a rotação média fica em ciclo × `rpm_max`. Entre eventos a
//! conta é exata (exponencial), sem passo fixo. Enquanto gira, a peça agenda um tique a cada
//! 20 ms para o desenho andar.

use crate::agenda::Agenda;
use crate::tipos::*;

pub const INFO_L298N: InfoTipo = InfoTipo {
    id: "l298n",
    nome: "Ponte H dupla L298N (módulo)",
    pinos: &[
        "ENA", "IN1", "IN2", "IN3", "IN4", "ENB", "OUT1", "OUT2", "OUT3", "OUT4", "VCC", "GND",
    ],
    propriedades: &[
        InfoPropriedade {
            nome: "jumper_ena",
            padrao: 1.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = jumper no ENA (ponte A sempre habilitada; tire para usar PWM no ENA).",
        },
        InfoPropriedade {
            nome: "jumper_enb",
            padrao: 1.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = jumper no ENB (ponte B sempre habilitada).",
        },
    ],
    criar: || Box::new(L298n::novo()),
};

/// Atraso entrada → saída.
pub const ATRASO_L298N: Ns = 2 * US;

const ENA: usize = 0;
const ENB: usize = 5;
const OUT1: usize = 6;

pub struct L298n {
    /// ENA, IN1, IN2, IN3, IN4, ENB.
    entradas: [Nivel; 6],
    jumper: [bool; 2],
    saidas: [Saida; 4],
    agenda: Agenda,
}

impl L298n {
    pub fn novo() -> Self {
        let mut l = L298n {
            entradas: [Nivel::Baixo; 6],
            jumper: [true, true],
            saidas: [Saida::Solto; 4],
            agenda: Agenda::default(),
        };
        // com os jumpers e as entradas em baixo o módulo já nasce freando (saídas em baixo)
        l.reavaliar(0);
        l
    }

    /// O que cada OUT1..OUT4 vai dirigir (já decidido; pode estar no atraso).
    pub fn saidas(&self) -> [Saida; 4] {
        self.saidas
    }

    fn calcular(&self) -> [Saida; 4] {
        let mut s = [Saida::Solto; 4];
        for ponte in 0..2 {
            let (en, ia, ib) = if ponte == 0 { (ENA, 1, 2) } else { (ENB, 3, 4) };
            let habilitada = self.jumper[ponte] || self.entradas[en].alto();
            if habilitada {
                s[ponte * 2] = Saida::de_bit(self.entradas[ia].alto());
                s[ponte * 2 + 1] = Saida::de_bit(self.entradas[ib].alto());
            }
        }
        s
    }

    fn reavaliar(&mut self, t: Ns) {
        let novas = self.calcular();
        for (i, n) in novas.iter().enumerate() {
            if *n != self.saidas[i] {
                self.saidas[i] = *n;
                self.agenda.agendar(EventoPeca::Pino {
                    t: t + ATRASO_L298N,
                    pino: OUT1 + i,
                    saida: *n,
                });
            }
        }
    }

    fn estado_ponte(&self, ponte: usize) -> &'static str {
        match (self.saidas[ponte * 2], self.saidas[ponte * 2 + 1]) {
            (Saida::Alto, Saida::Baixo) => "frente",
            (Saida::Baixo, Saida::Alto) => "ré",
            (Saida::Solto, _) | (_, Saida::Solto) => "livre",
            _ => "freio",
        }
    }
}

impl Peca for L298n {
    fn info(&self) -> &'static InfoTipo {
        &INFO_L298N
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "jumper_ena" => Some(f64::from(u8::from(self.jumper[0]))),
            "jumper_enb" => Some(f64::from(u8::from(self.jumper[1]))),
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
        let v = validar(&INFO_L298N, nome, valor)? >= 0.5;
        self.jumper[usize::from(nome == "jumper_enb")] = v;
        self.reavaliar(t);
        self.agenda.emitir_ate(t, saidas);
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino < 6 {
            self.entradas[pino] = nivel;
            self.reavaliar(t);
        }
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        self.agenda.emitir_ate(ate, saidas);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.agenda.proximo()
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Texto(vec![
            format!("A: {}", self.estado_ponte(0)),
            format!("B: {}", self.estado_ponte(1)),
        ])
    }
}

pub const INFO_MOTOR: InfoTipo = InfoTipo {
    id: "motor-dc",
    nome: "Motor DC",
    pinos: &["M1", "M2"],
    propriedades: &[
        InfoPropriedade {
            nome: "rpm_max",
            padrao: 200.0,
            min: 1.0,
            max: 30000.0,
            unidade: "rpm",
            descricao: "Rotação sem carga na tensão nominal (motor TT com redução: ~200 rpm).",
        },
        InfoPropriedade {
            nome: "constante_ms",
            padrao: 50.0,
            min: 1.0,
            max: 5000.0,
            unidade: "ms",
            descricao: "Constante de tempo mecânica (63 % da rotação final).",
        },
    ],
    criar: || Box::new(MotorDc::novo()),
};

/// Intervalo do tique de desenho enquanto o motor gira.
pub const TIQUE_MOTOR: Ns = 20 * MS;

pub struct MotorDc {
    rpm_max: f64,
    tau_ms: f64,
    niveis: [Nivel; 2],
    /// rotação (rpm, + = horário visto de frente), ângulo (graus, acumulado), hora da conta.
    rpm: f64,
    angulo: f64,
    t: Ns,
}

impl MotorDc {
    pub fn novo() -> Self {
        MotorDc {
            rpm_max: 200.0,
            tau_ms: 50.0,
            niveis: [Nivel::Baixo; 2],
            rpm: 0.0,
            angulo: 0.0,
            t: 0,
        }
    }

    /// Tensão aplicada em unidades da nominal: −1, 0 ou +1.
    pub fn tensao(&self) -> f64 {
        f64::from(u8::from(self.niveis[0].alto())) - f64::from(u8::from(self.niveis[1].alto()))
    }

    /// (rpm, ângulo acumulado em graus) em `t` ≥ a última conta, sem mudar o estado.
    pub fn estado_em(&self, t: Ns) -> (f64, f64) {
        let dt = t.saturating_sub(self.t) as f64 / 1e9;
        let tau = self.tau_ms / 1000.0;
        let alvo = self.tensao() * self.rpm_max;
        let e = (-dt / tau).exp();
        let rpm = alvo + (self.rpm - alvo) * e;
        // ∫ rpm dt, em voltas → graus
        let voltas = (alvo * dt + (self.rpm - alvo) * tau * (1.0 - e)) / 60.0;
        (rpm, self.angulo + voltas * 360.0)
    }

    fn ir_ate(&mut self, t: Ns) {
        if t > self.t {
            let (rpm, ang) = self.estado_em(t);
            self.rpm = rpm;
            self.angulo = ang;
            self.t = t;
        }
    }

    /// Rotação na última conta (rpm; negativo = anti-horário).
    pub fn rpm(&self) -> f64 {
        self.rpm
    }

    /// Ângulo acumulado do eixo (graus) na última conta.
    pub fn angulo(&self) -> f64 {
        self.angulo
    }
}

impl Peca for MotorDc {
    fn info(&self) -> &'static InfoTipo {
        &INFO_MOTOR
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "rpm_max" => Some(self.rpm_max),
            "constante_ms" => Some(self.tau_ms),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO_MOTOR, nome, valor)?;
        self.ir_ate(t);
        if nome == "rpm_max" {
            self.rpm_max = v;
        } else {
            self.tau_ms = v;
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino < 2 {
            self.ir_ate(t);
            self.niveis[pino] = nivel;
        }
    }

    fn avancar(&mut self, ate: Ns, _s: &mut Vec<EventoPeca>) {
        self.ir_ate(ate);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        // gira (ou ainda está parando): tique para o desenho
        (self.tensao() != 0.0 || self.rpm.abs() > 0.01).then_some(self.t + TIQUE_MOTOR)
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo(self.angulo.rem_euclid(360.0))
    }
}
