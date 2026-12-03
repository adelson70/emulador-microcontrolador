//! Motores de passo: 28BYJ-48 com o driver ULN2003 e driver A4988 com motor bipolar.
//!
//! **28BYJ-48 + ULN2003.** IN1..IN4 altos energizam as bobinas A..D (o ULN2003 inverte e puxa
//! a bobina para o terra). A posição elétrica sai do padrão de bobinas na sequência de meio
//! passo (A, AB, B, BC, C, CD, D, DA). Datasheet: ângulo de passo 5,625°/64 (redução 1:64) →
//! 4096 meios passos ou 2048 passos completos por volta do eixo de saída. Mudança de ±1 posição
//! = meio passo, ±2 = passo completo; ±3 ou 4 (salto ambíguo) não move e conta passo perdido.
//! Padrões só valem depois de 50 µs parados (o firmware escreve os quatro pinos um depois do
//! outro; o rotor não segue transitórios de microssegundos). Passos mais rápidos que
//! `freq_max_hz` (datasheet: partida > 500 Hz, embalado > 900 Hz) também são perdidos.
//!
//! **A4988.** Conta pulsos de STEP pela borda de subida, com os tempos do datasheet: STEP alto
//! ≥ 1 µs e baixo ≥ 1 µs; DIR e MS1..MS3 precisam estar estáveis 200 ns antes da subida (senão
//! vale o nível anterior). MS1 MS2 MS3: 000 passo inteiro, 100 meio, 010 quarto, 110 oitavo,
//! 111 dezesseis avos (outras combinações: passo inteiro). EN alto desliga as saídas (o motor
//! não anda); RST ou SLP baixos ignoram passos; ao acordar (SLP sobe) espera 1 ms. Estado
//! inicial dos pinos não ligados: EN baixo, RST e SLP altos, MS em baixo (pull-down interno).

use crate::tipos::*;

pub const INFO_28BYJ48: InfoTipo = InfoTipo {
    id: "motor-passo-28byj48",
    nome: "Motor de passo 28BYJ-48 com driver ULN2003",
    pinos: &["IN1", "IN2", "IN3", "IN4", "VCC", "GND"],
    propriedades: &[
        InfoPropriedade {
            nome: "meios_passos_volta",
            padrao: 4096.0,
            min: 8.0,
            max: 100_000.0,
            unidade: "",
            descricao: "Meios passos por volta do eixo de saída (64 × 64 = 4096 no 28BYJ-48).",
        },
        InfoPropriedade {
            nome: "freq_max_hz",
            padrao: 900.0,
            min: 1.0,
            max: 100_000.0,
            unidade: "Hz",
            descricao: "Passos por segundo acima disso são perdidos (o rotor não acompanha).",
        },
    ],
    criar: || Box::new(Motor28byj48::novo()),
};

/// Tempo que um padrão de bobinas precisa ficar parado para valer.
pub const ASSENTAR: Ns = 50 * US;

/// Padrão de bobinas (bit 0 = A … bit 3 = D) → posição de meio passo.
fn posicao_do_padrao(p: u8) -> Option<u8> {
    const SEQ: [u8; 8] = [
        0b0001, 0b0011, 0b0010, 0b0110, 0b0100, 0b1100, 0b1000, 0b1001,
    ];
    SEQ.iter().position(|x| *x == p).map(|i| i as u8)
}

pub struct Motor28byj48 {
    meios_volta: f64,
    freq_max: f64,
    entradas: u8,
    avaliar_em: Option<Ns>,
    posicao: Option<u8>,
    meios_passos: i64,
    perdidos: u64,
    ultimo_passo: Option<Ns>,
    ultimo_padrao: Option<u8>,
}

impl Motor28byj48 {
    pub fn novo() -> Self {
        Motor28byj48 {
            meios_volta: 4096.0,
            freq_max: 900.0,
            entradas: 0,
            avaliar_em: None,
            posicao: None,
            meios_passos: 0,
            perdidos: 0,
            ultimo_passo: None,
            ultimo_padrao: None,
        }
    }

    /// Meios passos dados desde o início (+ = horário).
    pub fn meios_passos(&self) -> i64 {
        self.meios_passos
    }

    pub fn perdidos(&self) -> u64 {
        self.perdidos
    }

    /// Ângulo acumulado do eixo de saída, em graus.
    pub fn angulo(&self) -> f64 {
        self.meios_passos as f64 * 360.0 / self.meios_volta
    }

    fn avaliar(&mut self, t: Ns) {
        let Some(nova) = posicao_do_padrao(self.entradas) else {
            return; // nenhuma bobina ou padrão inválido: o rotor fica onde está
        };
        let Some(atual) = self.posicao else {
            self.posicao = Some(nova);
            self.ultimo_padrao = Some(nova);
            return;
        };
        if self.ultimo_padrao == Some(nova) {
            return;
        }
        self.ultimo_padrao = Some(nova);
        // cada troca de padrão conta para o limite de frequência (passo completo = um passo)
        let rapido = self.ultimo_passo.is_some_and(|u| {
            let min = (1e9 / self.freq_max) as Ns;
            t - u < min
        });
        self.ultimo_passo = Some(t);
        let d = (i16::from(nova) - i16::from(atual)).rem_euclid(8);
        if d == 0 {
            return; // o rotor já está lá (tinha ficado para trás)
        }
        let delta = match d {
            1..=2 if !rapido => d,
            6..=7 if !rapido => d - 8,
            _ => {
                self.perdidos += 1;
                return;
            }
        };
        self.posicao = Some(nova);
        self.meios_passos += i64::from(delta);
    }
}

impl Peca for Motor28byj48 {
    fn info(&self) -> &'static InfoTipo {
        &INFO_28BYJ48
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "meios_passos_volta" => Some(self.meios_volta),
            "freq_max_hz" => Some(self.freq_max),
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
        let v = validar(&INFO_28BYJ48, nome, valor)?;
        if nome == "freq_max_hz" {
            self.freq_max = v;
        } else {
            self.meios_volta = v;
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino < 4 {
            let bit = 1 << pino;
            if nivel.alto() {
                self.entradas |= bit;
            } else {
                self.entradas &= !bit;
            }
            self.avaliar_em = Some(t + ASSENTAR);
        }
    }

    fn avancar(&mut self, ate: Ns, _s: &mut Vec<EventoPeca>) {
        if let Some(t) = self.avaliar_em {
            if t <= ate {
                self.avaliar_em = None;
                self.avaliar(t);
            }
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.avaliar_em
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo(self.angulo().rem_euclid(360.0))
    }
}

pub const INFO_A4988: InfoTipo = InfoTipo {
    id: "a4988",
    nome: "Driver de passo A4988 com motor bipolar",
    pinos: &[
        "EN", "MS1", "MS2", "MS3", "RST", "SLP", "STEP", "DIR", "VMOT", "VDD", "GND",
    ],
    propriedades: &[InfoPropriedade {
        nome: "passos_volta",
        padrao: 200.0,
        min: 4.0,
        max: 10_000.0,
        unidade: "",
        descricao: "Passos inteiros por volta do motor (NEMA 17: 200 = 1,8°).",
    }],
    criar: || Box::new(A4988::novo()),
};

pub const STEP_MIN_ALTO: Ns = US;
pub const STEP_MIN_BAIXO: Ns = US;
pub const SETUP: Ns = 200;
pub const ACORDAR: Ns = MS;

const P_EN: usize = 0;
const P_MS1: usize = 1;
const P_RST: usize = 4;
const P_SLP: usize = 5;
const P_STEP: usize = 6;
const P_DIR: usize = 7;

/// Nível de um pino com o anterior e a hora da troca (para o setup de 200 ns).
#[derive(Clone, Copy)]
struct Entrada {
    atual: bool,
    anterior: bool,
    desde: Ns,
}

impl Entrada {
    fn nova(v: bool) -> Self {
        Entrada {
            atual: v,
            anterior: v,
            desde: 0,
        }
    }
    fn mudar(&mut self, t: Ns, v: bool) {
        if v != self.atual {
            self.anterior = self.atual;
            self.atual = v;
            self.desde = t;
        }
    }
    /// Valor visto por uma borda em `t` (precisa estar estável `SETUP` antes).
    fn em(&self, t: Ns) -> bool {
        if t >= self.desde + SETUP || self.desde == 0 {
            self.atual
        } else {
            self.anterior
        }
    }
}

pub struct A4988 {
    passos_volta: f64,
    pinos: [Entrada; 8],
    subiu_em: Option<Ns>,
    desceu_em: Ns,
    /// Divisor e sentido amostrados na subida do STEP em curso.
    pendente: Option<(u8, bool)>,
    acordou_em: Ns,
    /// Posição em dezesseis avos de passo.
    posicao: i64,
    passos: u64,
    ignorados: u64,
}

impl A4988 {
    pub fn novo() -> Self {
        let mut pinos = [Entrada::nova(false); 8];
        pinos[P_RST] = Entrada::nova(true);
        pinos[P_SLP] = Entrada::nova(true);
        A4988 {
            passos_volta: 200.0,
            pinos,
            subiu_em: None,
            desceu_em: 0,
            pendente: None,
            acordou_em: 0,
            posicao: 0,
            passos: 0,
            ignorados: 0,
        }
    }

    /// Divisor de micropasso pelos pinos MS1..MS3 vistos em `t`.
    fn divisor(&self, t: Ns) -> u8 {
        let ms = |i: usize| self.pinos[P_MS1 + i].em(t);
        match (ms(0), ms(1), ms(2)) {
            (true, false, false) => 2,
            (false, true, false) => 4,
            (true, true, false) => 8,
            (true, true, true) => 16,
            _ => 1,
        }
    }

    /// Ângulo acumulado do eixo, em graus (+ = DIR alto).
    pub fn angulo(&self) -> f64 {
        self.posicao as f64 / 16.0 * 360.0 / self.passos_volta
    }

    /// Posição em dezesseis avos de passo.
    pub fn posicao_16(&self) -> i64 {
        self.posicao
    }

    /// Pulsos de STEP aceitos.
    pub fn passos(&self) -> u64 {
        self.passos
    }

    /// Pulsos recusados (curtos demais, dormindo, em reset ou desabilitado).
    pub fn ignorados(&self) -> u64 {
        self.ignorados
    }
}

impl Peca for A4988 {
    fn info(&self) -> &'static InfoTipo {
        &INFO_A4988
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == "passos_volta").then_some(self.passos_volta)
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        self.passos_volta = validar(&INFO_A4988, nome, valor)?;
        Ok(())
    }

    fn ao_mudar_pino(&mut self, t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if pino >= 8 {
            return;
        }
        let alto = nivel.alto();
        if pino == P_SLP && alto && !self.pinos[P_SLP].atual {
            self.acordou_em = t;
        }
        if pino != P_STEP {
            self.pinos[pino].mudar(t, alto);
            return;
        }
        if alto == self.pinos[P_STEP].atual {
            return;
        }
        self.pinos[P_STEP].mudar(t, alto);
        if alto {
            let baixo_ok = self.desceu_em == 0 || t - self.desceu_em >= STEP_MIN_BAIXO;
            let ativo = self.pinos[P_RST].atual
                && self.pinos[P_SLP].atual
                && t >= self.acordou_em + if self.acordou_em > 0 { ACORDAR } else { 0 };
            self.subiu_em = Some(t);
            self.pendente = (baixo_ok && ativo).then(|| (self.divisor(t), self.pinos[P_DIR].em(t)));
            if self.pendente.is_none() {
                self.ignorados += 1;
            }
        } else {
            self.desceu_em = t;
            let Some(subiu) = self.subiu_em.take() else {
                return;
            };
            let Some((div, dir)) = self.pendente.take() else {
                return;
            };
            if t - subiu < STEP_MIN_ALTO {
                self.ignorados += 1;
                return;
            }
            self.passos += 1;
            if self.pinos[P_EN].atual {
                // saídas desligadas: o tradutor anda, o eixo não
                self.ignorados += 1;
                return;
            }
            let d = i64::from(16 / div);
            self.posicao += if dir { d } else { -d };
        }
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo(self.angulo().rem_euclid(360.0))
    }
}
