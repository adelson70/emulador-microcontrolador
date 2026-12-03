//! O circuito: netlist, edição, cálculo (`resolver`) e leitura dos resultados.

use crate::aviso::Aviso;
use crate::botao::{Botao, Rebote};
use crate::elementos::{
    Cor, Elemento, EstadoTransistor, Id, ModoPino, Nivel, No, Pino, TipoResistor,
};
use crate::sensores::{ldr_ohms, ntc_ohms};
use crate::solver::{Ref, Sistema};

/// Resistência do contato fechado do botão.
const R_CONTATO: f64 = 0.1;
/// Resistência dinâmica do LED conduzindo.
const R_LED: f64 = 5.0;
/// Corrente em que o LED chega ao brilho máximo na interface.
const LED_NOMINAL_A: f64 = 0.010;
/// Abaixo disto (0,2 mA) o LED é considerado apagado.
const LED_MINIMA_A: f64 = 0.0002;
/// Transistor NPN: Vbe conduzindo, Vce saturado e resistências internas.
const VBE_ON: f64 = 0.7;
const VCE_SAT: f64 = 0.2;
const R_BASE: f64 = 10.0;
const R_CE_SAT: f64 = 1.0;
/// Máximo de passadas do ajuste de estados (LED/transistor/MOSFET).
const MAX_ITERACOES: usize = 60;

/// Limites que disparam avisos de sobrecorrente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limites {
    pub pino_a: f64,
    pub led_a: f64,
    pub fonte_a: f64,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            pino_a: 0.040,
            led_a: 0.030,
            fonte_a: 1.0,
        }
    }
}

/// Netlist + resultado do último cálculo.
pub struct Circuito {
    elementos: Vec<Elemento>,
    n_nos: usize,
    limites: Limites,
    /// Algo mudou desde o último `resolver`.
    sujo: bool,
    /// Fios/fontes mudaram: refazer a união de nós.
    topologia_suja: bool,
    tempo_us: u64,
    // topologia
    rep: Vec<usize>,
    curtos: Vec<Aviso>,
    sis: Sistema,
    // resultados
    v_no: Vec<f64>,
    i_el: Vec<f64>,
    flut: Vec<bool>,
    avisos: Vec<Aviso>,
    iteracoes: usize,
    // rascunhos reutilizados
    fluxo: Vec<f64>,
    uf: Vec<usize>,
}

impl Default for Circuito {
    fn default() -> Self {
        Self::novo()
    }
}

fn achar(pai: &mut [usize], mut x: usize) -> usize {
    while pai[x] != x {
        pai[x] = pai[pai[x]];
        x = pai[x];
    }
    x
}

fn unir(pai: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (achar(pai, a), achar(pai, b));
    if ra != rb {
        pai[ra] = rb;
    }
}

fn nivel_de(tensao: f64, vdd: f64) -> Nivel {
    if tensao >= 0.75 * vdd {
        Nivel::Alto
    } else if tensao <= 0.25 * vdd {
        Nivel::Baixo
    } else {
        Nivel::Indefinido
    }
}

impl Circuito {
    /// Circuito vazio, só com o nó GND.
    pub fn novo() -> Self {
        Circuito {
            elementos: Vec::new(),
            n_nos: 1,
            limites: Limites::default(),
            sujo: true,
            topologia_suja: true,
            tempo_us: 0,
            rep: Vec::new(),
            curtos: Vec::new(),
            sis: Sistema::default(),
            v_no: Vec::new(),
            i_el: Vec::new(),
            flut: Vec::new(),
            avisos: Vec::new(),
            iteracoes: 0,
            fluxo: Vec::new(),
            uf: Vec::new(),
        }
    }

    pub fn limites(&self) -> Limites {
        self.limites
    }

    pub fn definir_limites(&mut self, limites: Limites) {
        if self.limites != limites {
            self.limites = limites;
            self.sujo = true;
        }
    }

    // ---------------------------------------------------------------- montagem

    /// Novo nó elétrico.
    pub fn no(&mut self) -> No {
        self.n_nos += 1;
        self.sujo = true;
        self.topologia_suja = true;
        No(self.n_nos - 1)
    }

    fn novo_elemento(&mut self, e: Elemento) -> Id {
        self.elementos.push(e);
        self.sujo = true;
        Id(self.elementos.len() - 1)
    }

    /// Retira um elemento (os `Id` dos outros continuam valendo).
    pub fn remover(&mut self, id: Id) {
        if let Some(e) = self.elementos.get_mut(id.0) {
            if !matches!(e, Elemento::Removido) {
                if matches!(e, Elemento::Fio { .. } | Elemento::Fonte { .. }) {
                    self.topologia_suja = true;
                }
                *e = Elemento::Removido;
                self.sujo = true;
            }
        }
    }

    /// Fonte ideal de tensão entre o nó e GND (3V3, 5V…). Em GND com 0 V é inofensiva.
    pub fn fonte(&mut self, no: No, volts: f64) -> Id {
        self.topologia_suja = true;
        self.novo_elemento(Elemento::Fonte { no: no.0, volts })
    }

    /// Fio (0 Ω) entre dois nós.
    pub fn fio(&mut self, a: No, b: No) -> Id {
        self.topologia_suja = true;
        self.novo_elemento(Elemento::Fio { a: a.0, b: b.0 })
    }

    pub fn resistor(&mut self, a: No, b: No, ohms: f64) -> Id {
        self.novo_elemento(Elemento::Resistor {
            a: a.0,
            b: b.0,
            ohms: ohms.max(1e-3),
            tipo: TipoResistor::Fixo,
        })
    }

    /// LDR (10 kΩ a 10 lux); ajuste a luz com [`Circuito::definir_lux`].
    pub fn ldr(&mut self, a: No, b: No, lux: f64) -> Id {
        self.novo_elemento(Elemento::Resistor {
            a: a.0,
            b: b.0,
            ohms: ldr_ohms(lux),
            tipo: TipoResistor::Ldr,
        })
    }

    /// NTC de 10 kΩ (β 3950); ajuste a temperatura com [`Circuito::definir_temperatura`].
    pub fn ntc(&mut self, a: No, b: No, temp_c: f64) -> Id {
        self.novo_elemento(Elemento::Resistor {
            a: a.0,
            b: b.0,
            ohms: ntc_ohms(temp_c),
            tipo: TipoResistor::Ntc,
        })
    }

    /// Pino de microcontrolador com tensão de operação `vdd`, em alta impedância.
    /// Saída: 25 Ω; pull-up/down interno: 45 kΩ (valores típicos do ESP32).
    pub fn pino(&mut self, no: No, vdd: f64) -> Id {
        self.novo_elemento(Elemento::Pino(Pino {
            no: no.0,
            vdd,
            rsaida: 25.0,
            rpull: 45_000.0,
            modo: ModoPino::AltaImpedancia,
            ultimo: Nivel::Flutuante,
        }))
    }

    pub fn led(&mut self, anodo: No, catodo: No, cor: Cor) -> Id {
        self.novo_elemento(Elemento::Led {
            anodo: anodo.0,
            catodo: catodo.0,
            vf: cor.queda_v(),
            rs: R_LED,
            ligado: false,
        })
    }

    /// Botão entre `a` e `b`; começa solto.
    pub fn botao(&mut self, a: No, b: No, rebote: Rebote) -> Id {
        self.novo_elemento(Elemento::Botao(Botao::novo(a.0, b.0, rebote)))
    }

    /// Potenciômetro de `ohms` totais entre `a` e `b`; `cursor` na posição `pos` (0 = em `a`).
    pub fn potenciometro(&mut self, a: No, cursor: No, b: No, ohms: f64, pos: f64) -> Id {
        self.novo_elemento(Elemento::Pot {
            a: a.0,
            cursor: cursor.0,
            b: b.0,
            ohms: ohms.max(1e-3),
            pos: pos.clamp(0.0, 1.0),
        })
    }

    /// Transistor NPN como chave (β 100, Vbe 0,7 V, Vce(sat) 0,2 V).
    pub fn npn(&mut self, coletor: No, base: No, emissor: No) -> Id {
        self.novo_elemento(Elemento::Npn {
            c: coletor.0,
            b: base.0,
            e: emissor.0,
            beta: 100.0,
            estado: EstadoTransistor::Corte,
            ib: 0.0,
        })
    }

    /// MOSFET canal N como chave: conduz com Vgs ≥ `vth` (Rds(on) `rds_on`). Não modela o
    /// diodo do corpo.
    pub fn nmos(&mut self, dreno: No, porta: No, fonte: No, vth: f64, rds_on: f64) -> Id {
        self.novo_elemento(Elemento::Nmos {
            d: dreno.0,
            g: porta.0,
            s: fonte.0,
            vth,
            rds_on: rds_on.max(1e-3),
            ligado: false,
        })
    }

    // ------------------------------------------------------------ eventos

    /// Muda o modo do pino. Devolve `true` se mudou (e portanto vai recalcular).
    pub fn definir_modo(&mut self, id: Id, modo: ModoPino) -> bool {
        if let Some(Elemento::Pino(p)) = self.elementos.get_mut(id.0) {
            if p.modo != modo {
                p.modo = modo;
                self.sujo = true;
                return true;
            }
        }
        false
    }

    pub fn definir_resistencia(&mut self, id: Id, ohms: f64) -> bool {
        let ohms = ohms.max(1e-3);
        if let Some(Elemento::Resistor { ohms: o, .. }) = self.elementos.get_mut(id.0) {
            if (*o - ohms).abs() > f64::EPSILON * ohms {
                *o = ohms;
                self.sujo = true;
                return true;
            }
        }
        false
    }

    pub fn definir_lux(&mut self, id: Id, lux: f64) -> bool {
        match self.elementos.get(id.0) {
            Some(Elemento::Resistor {
                tipo: TipoResistor::Ldr,
                ..
            }) => self.definir_resistencia(id, ldr_ohms(lux)),
            _ => false,
        }
    }

    pub fn definir_temperatura(&mut self, id: Id, temp_c: f64) -> bool {
        match self.elementos.get(id.0) {
            Some(Elemento::Resistor {
                tipo: TipoResistor::Ntc,
                ..
            }) => self.definir_resistencia(id, ntc_ohms(temp_c)),
            _ => false,
        }
    }

    /// Posição do cursor do potenciômetro (0..1).
    pub fn definir_posicao(&mut self, id: Id, pos: f64) -> bool {
        let pos = pos.clamp(0.0, 1.0);
        if let Some(Elemento::Pot { pos: p, .. }) = self.elementos.get_mut(id.0) {
            if (*p - pos).abs() > 1e-12 {
                *p = pos;
                self.sujo = true;
                return true;
            }
        }
        false
    }

    /// Aperta o botão no instante `t_us` (com rebote, o contato só assenta depois).
    pub fn botao_pressionar(&mut self, id: Id, t_us: u64) {
        self.mover_botao(id, true, t_us);
    }

    pub fn botao_soltar(&mut self, id: Id, t_us: u64) {
        self.mover_botao(id, false, t_us);
    }

    fn mover_botao(&mut self, id: Id, alvo: bool, t_us: u64) {
        let semente = id.0 as u64 + 1;
        if let Some(Elemento::Botao(b)) = self.elementos.get_mut(id.0) {
            if b.mover(alvo, t_us, semente) {
                self.sujo = true;
            }
        }
    }

    /// Avança o relógio: aplica as oscilações de rebote vencidas. Devolve se algum contato mudou.
    pub fn avancar_ate(&mut self, t_us: u64) -> bool {
        self.tempo_us = self.tempo_us.max(t_us);
        let t = self.tempo_us;
        let mut mudou = false;
        for e in &mut self.elementos {
            if let Elemento::Botao(b) = e {
                mudou |= b.avancar(t);
            }
        }
        self.sujo |= mudou;
        mudou
    }

    /// Instante da próxima troca de contato pendente (para o agendador acordar a tempo).
    pub fn proximo_evento_us(&self) -> Option<u64> {
        self.elementos
            .iter()
            .filter_map(|e| match e {
                Elemento::Botao(b) => b.proxima_troca(),
                _ => None,
            })
            .min()
    }

    /// Há algo a recalcular.
    pub fn sujo(&self) -> bool {
        self.sujo
    }

    // ------------------------------------------------------------ cálculo

    /// Recalcula se algo mudou. Devolve `true` se recalculou.
    pub fn resolver(&mut self) -> bool {
        self.resolver_com(|_, _| {})
    }

    /// Como [`Circuito::resolver`], chamando `ao_mudar(pino, nivel)` para cada pino cujo nível
    /// lido mudou (sem alocar).
    pub fn resolver_com(&mut self, mut ao_mudar: impl FnMut(Id, Nivel)) -> bool {
        if !self.sujo {
            return false;
        }
        if self.topologia_suja {
            self.montar_topologia();
        }
        self.iterar();
        self.resultados();
        for (k, e) in self.elementos.iter_mut().enumerate() {
            if let Elemento::Pino(p) = e {
                let nivel = if self.flut[p.no] {
                    Nivel::Flutuante
                } else {
                    nivel_de(self.v_no[p.no], p.vdd)
                };
                if nivel != p.ultimo {
                    p.ultimo = nivel;
                    ao_mudar(Id(k), nivel);
                }
            }
        }
        self.sujo = false;
        true
    }

    fn montar_topologia(&mut self) {
        let n = self.n_nos;
        let mut pai: Vec<usize> = (0..n).collect();
        for e in &self.elementos {
            if let Elemento::Fio { a, b } = e {
                unir(&mut pai, *a, *b);
            }
        }
        let mut fixo: Vec<Option<f64>> = vec![None; n];
        let r0 = achar(&mut pai, 0);
        fixo[r0] = Some(0.0);
        self.curtos.clear();
        for e in &self.elementos {
            if let Elemento::Fonte { no, volts } = e {
                let r = achar(&mut pai, *no);
                match fixo[r] {
                    None => fixo[r] = Some(*volts),
                    Some(v0) if (v0 - volts).abs() > 1e-9 => self.curtos.push(Aviso::Curto {
                        no: No(r),
                        tensao_a: v0,
                        tensao_b: *volts,
                    }),
                    Some(_) => {}
                }
            }
        }
        let mut idx = vec![usize::MAX; n];
        let mut m = 0;
        for i in 0..n {
            if achar(&mut pai, i) == i && fixo[i].is_none() {
                idx[i] = m;
                m += 1;
            }
        }
        self.rep = (0..n).map(|i| achar(&mut pai, i)).collect();
        self.sis.refs = (0..n)
            .map(|i| {
                let r = self.rep[i];
                match fixo[r] {
                    Some(v) => Ref::Fixo(v),
                    None => Ref::Inc(idx[r]),
                }
            })
            .collect();
        self.sis.m = m;
        self.topologia_suja = false;
    }

    /// Monta e resolve até os estados das peças não lineares estabilizarem.
    fn iterar(&mut self) {
        self.iteracoes = 0;
        while self.iteracoes < MAX_ITERACOES {
            self.iteracoes += 1;
            self.sis.zerar();
            self.estampar();
            self.sis.resolver();
            if !self.atualizar_estados() {
                return;
            }
        }
        // Não estabilizou: `resultados` registra o aviso.
        self.iteracoes = MAX_ITERACOES + 1;
    }

    fn estampar(&mut self) {
        let sis = &mut self.sis;
        for e in &self.elementos {
            match e {
                Elemento::Removido | Elemento::Fio { .. } | Elemento::Fonte { .. } => {}
                Elemento::Resistor { a, b, ohms, .. } => sis.cond(*a, *b, 1.0 / ohms),
                Elemento::Pino(p) => match p.modo {
                    ModoPino::Saida(true) => sis.cond_fixo(p.no, p.vdd, 1.0 / p.rsaida),
                    ModoPino::Saida(false) | ModoPino::SaidaDrenoAberto(false) => {
                        sis.cond_fixo(p.no, 0.0, 1.0 / p.rsaida)
                    }
                    ModoPino::EntradaPullUp => sis.cond_fixo(p.no, p.vdd, 1.0 / p.rpull),
                    ModoPino::EntradaPullDown => sis.cond_fixo(p.no, 0.0, 1.0 / p.rpull),
                    ModoPino::AltaImpedancia
                    | ModoPino::Entrada
                    | ModoPino::SaidaDrenoAberto(true) => {}
                },
                Elemento::Led {
                    anodo,
                    catodo,
                    vf,
                    rs,
                    ligado,
                } => {
                    if *ligado {
                        sis.serie(*anodo, *catodo, *vf, 1.0 / rs);
                    }
                }
                Elemento::Botao(b) => {
                    if b.contato {
                        sis.cond(b.a, b.b, 1.0 / R_CONTATO);
                    }
                }
                Elemento::Pot {
                    a,
                    cursor,
                    b,
                    ohms,
                    pos,
                } => {
                    sis.cond(*a, *cursor, 1.0 / (ohms * pos).max(1e-3));
                    sis.cond(*cursor, *b, 1.0 / (ohms * (1.0 - pos)).max(1e-3));
                }
                Elemento::Npn {
                    c,
                    b,
                    e,
                    beta,
                    estado,
                    ib,
                } => match estado {
                    EstadoTransistor::Corte => {}
                    EstadoTransistor::Saturado => {
                        sis.serie(*b, *e, VBE_ON, 1.0 / R_BASE);
                        sis.serie(*c, *e, VCE_SAT, 1.0 / R_CE_SAT);
                    }
                    EstadoTransistor::Ativo => {
                        sis.serie(*b, *e, VBE_ON, 1.0 / R_BASE);
                        let ic = beta * ib;
                        sis.injetar(*c, -ic);
                        sis.injetar(*e, ic);
                    }
                },
                Elemento::Nmos {
                    d,
                    s,
                    rds_on,
                    ligado,
                    ..
                } => {
                    if *ligado {
                        sis.cond(*d, *s, 1.0 / rds_on);
                    }
                }
            }
        }
    }

    /// Reavalia o estado das peças não lineares com as tensões calculadas.
    /// Devolve `true` se algo mudou (precisa de nova passada).
    fn atualizar_estados(&mut self) -> bool {
        let sis = &self.sis;
        let mut mudou = false;
        for e in &mut self.elementos {
            match e {
                Elemento::Led {
                    anodo,
                    catodo,
                    vf,
                    ligado,
                    ..
                } => {
                    let novo = sis.tensao(*anodo) - sis.tensao(*catodo) > *vf;
                    mudou |= novo != *ligado;
                    *ligado = novo;
                }
                Elemento::Npn {
                    c,
                    b,
                    e: em,
                    beta,
                    estado,
                    ib,
                } => {
                    let vbe = sis.tensao(*b) - sis.tensao(*em);
                    let vce = sis.tensao(*c) - sis.tensao(*em);
                    let ib_calc = (vbe - VBE_ON) / R_BASE;
                    let novo = match *estado {
                        EstadoTransistor::Corte => {
                            if vbe > VBE_ON {
                                EstadoTransistor::Saturado
                            } else {
                                EstadoTransistor::Corte
                            }
                        }
                        EstadoTransistor::Saturado => {
                            let ic = (vce - VCE_SAT) / R_CE_SAT;
                            if ib_calc <= 0.0 {
                                EstadoTransistor::Corte
                            } else if ic > *beta * ib_calc {
                                EstadoTransistor::Ativo
                            } else {
                                EstadoTransistor::Saturado
                            }
                        }
                        EstadoTransistor::Ativo => {
                            if ib_calc <= 0.0 {
                                EstadoTransistor::Corte
                            } else if vce < VCE_SAT {
                                EstadoTransistor::Saturado
                            } else {
                                EstadoTransistor::Ativo
                            }
                        }
                    };
                    mudou |= novo != *estado;
                    *estado = novo;
                    if novo == EstadoTransistor::Ativo {
                        // Ponto fixo: Ic = β·Ib depende do Ib da passada anterior.
                        if (ib_calc - *ib).abs() > 1e-9 + 1e-6 * ib_calc.abs() {
                            mudou = true;
                        }
                        *ib = ib_calc;
                    }
                }
                Elemento::Nmos {
                    g, s, vth, ligado, ..
                } => {
                    let vgs = sis.tensao(*g) - sis.tensao(*s);
                    // Histerese de 50 mV evita oscilar quando o próprio Vgs depende da carga.
                    let novo = if *ligado {
                        vgs >= *vth - 0.05
                    } else {
                        vgs >= *vth
                    };
                    mudou |= novo != *ligado;
                    *ligado = novo;
                }
                _ => {}
            }
        }
        mudou
    }

    /// Copia tensões, calcula correntes, nós flutuantes e avisos.
    fn resultados(&mut self) {
        let Circuito {
            elementos,
            n_nos,
            limites,
            rep,
            curtos,
            sis,
            v_no,
            i_el,
            flut,
            avisos,
            iteracoes,
            fluxo,
            uf,
            ..
        } = self;
        let n = *n_nos;
        v_no.clear();
        v_no.extend((0..n).map(|i| sis.tensao(i)));
        i_el.clear();
        i_el.resize(elementos.len(), 0.0);
        fluxo.clear();
        fluxo.resize(n, 0.0);
        uf.clear();
        uf.extend(0..n);
        // Nós unidos por fio são o mesmo nó; tudo que é fonte (tensão conhecida) está ligado
        // à referência.
        for (i, (&r, ref_no)) in rep.iter().zip(&sis.refs).enumerate() {
            unir(uf, i, r);
            if matches!(ref_no, Ref::Fixo(_)) {
                unir(uf, i, 0);
            }
        }
        avisos.clear();
        avisos.extend(curtos.iter().cloned());
        if *iteracoes > MAX_ITERACOES {
            avisos.push(Aviso::NaoConvergiu);
        }
        let v = |k: usize| v_no[k];
        // Corrente de `a` para `b` através do elemento.
        let passa = |fluxo: &mut Vec<f64>, a: usize, b: usize, i: f64| {
            fluxo[rep[a]] += i;
            fluxo[rep[b]] -= i;
        };
        for (k, e) in elementos.iter().enumerate() {
            match e {
                Elemento::Removido | Elemento::Fio { .. } | Elemento::Fonte { .. } => {}
                Elemento::Resistor { a, b, ohms, .. } => {
                    let i = (v(*a) - v(*b)) / ohms;
                    i_el[k] = i;
                    passa(fluxo, *a, *b, i);
                    unir(uf, *a, *b);
                }
                Elemento::Pino(p) => {
                    let (alvo, g) = match p.modo {
                        ModoPino::Saida(true) => (Some(p.vdd), 1.0 / p.rsaida),
                        ModoPino::Saida(false) | ModoPino::SaidaDrenoAberto(false) => {
                            (Some(0.0), 1.0 / p.rsaida)
                        }
                        ModoPino::EntradaPullUp => (Some(p.vdd), 1.0 / p.rpull),
                        ModoPino::EntradaPullDown => (Some(0.0), 1.0 / p.rpull),
                        _ => (None, 0.0),
                    };
                    if let Some(vf) = alvo {
                        let i = g * (vf - v(p.no)); // corrente que o pino injeta no nó
                        i_el[k] = i;
                        fluxo[rep[p.no]] -= i;
                        unir(uf, p.no, 0);
                    }
                }
                Elemento::Led {
                    anodo,
                    catodo,
                    vf,
                    rs,
                    ligado,
                } => {
                    if *ligado {
                        let i = ((v(*anodo) - v(*catodo) - vf) / rs).max(0.0);
                        i_el[k] = i;
                        passa(fluxo, *anodo, *catodo, i);
                        unir(uf, *anodo, *catodo);
                    }
                }
                Elemento::Botao(b) => {
                    if b.contato {
                        let i = (v(b.a) - v(b.b)) / R_CONTATO;
                        i_el[k] = i;
                        passa(fluxo, b.a, b.b, i);
                        unir(uf, b.a, b.b);
                    }
                }
                Elemento::Pot {
                    a,
                    cursor,
                    b,
                    ohms,
                    pos,
                } => {
                    let r1 = (ohms * pos).max(1e-3);
                    let r2 = (ohms * (1.0 - pos)).max(1e-3);
                    let i1 = (v(*a) - v(*cursor)) / r1;
                    let i2 = (v(*cursor) - v(*b)) / r2;
                    i_el[k] = i1;
                    passa(fluxo, *a, *cursor, i1);
                    passa(fluxo, *cursor, *b, i2);
                    unir(uf, *a, *cursor);
                    unir(uf, *cursor, *b);
                }
                Elemento::Npn {
                    c,
                    b,
                    e,
                    beta,
                    estado,
                    ib,
                } => match estado {
                    EstadoTransistor::Corte => {}
                    EstadoTransistor::Saturado | EstadoTransistor::Ativo => {
                        let ib_real = ((v(*b) - v(*e) - VBE_ON) / R_BASE).max(0.0);
                        let ic = if *estado == EstadoTransistor::Saturado {
                            (v(*c) - v(*e) - VCE_SAT) / R_CE_SAT
                        } else {
                            beta * ib
                        };
                        i_el[k] = ic;
                        passa(fluxo, *b, *e, ib_real);
                        passa(fluxo, *c, *e, ic);
                        unir(uf, *b, *e);
                        unir(uf, *c, *e);
                    }
                },
                Elemento::Nmos {
                    d,
                    s,
                    rds_on,
                    ligado,
                    ..
                } => {
                    if *ligado {
                        let i = (v(*d) - v(*s)) / rds_on;
                        i_el[k] = i;
                        passa(fluxo, *d, *s, i);
                        unir(uf, *d, *s);
                    }
                }
            }
        }
        // Corrente de cada fonte = o que sai do grupo de nós que ela fixa (1ª fonte do grupo).
        let mut atribuido = vec![false; n];
        for (k, e) in elementos.iter().enumerate() {
            if let Elemento::Fonte { no, .. } = e {
                let r = rep[*no];
                if !atribuido[r] {
                    atribuido[r] = true;
                    i_el[k] = fluxo[r];
                }
            }
        }
        flut.clear();
        let raiz0 = achar(uf, 0);
        for i in 0..n {
            let f = achar(uf, i) != raiz0;
            flut.push(f);
        }
        for (k, e) in elementos.iter().enumerate() {
            match e {
                Elemento::Pino(p) => {
                    if i_el[k].abs() > limites.pino_a {
                        avisos.push(Aviso::SobrecorrentePino {
                            pino: Id(k),
                            corrente_a: i_el[k],
                        });
                    }
                    match p.modo {
                        ModoPino::Entrada | ModoPino::EntradaPullUp | ModoPino::EntradaPullDown => {
                            let t = v_no[p.no];
                            if t > p.vdd + 0.3 || t < -0.3 {
                                avisos.push(Aviso::TensaoExcessiva {
                                    pino: Id(k),
                                    tensao: t,
                                });
                            }
                            if p.modo == ModoPino::Entrada && flut[p.no] {
                                avisos.push(Aviso::EntradaFlutuante { pino: Id(k) });
                            }
                        }
                        _ => {}
                    }
                }
                Elemento::Led { .. } if i_el[k] > limites.led_a => {
                    avisos.push(Aviso::SobrecorrenteLed {
                        led: Id(k),
                        corrente_a: i_el[k],
                    });
                }
                Elemento::Fonte { .. } if i_el[k].abs() > limites.fonte_a => {
                    avisos.push(Aviso::SobrecorrenteFonte {
                        fonte: Id(k),
                        corrente_a: i_el[k],
                    });
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ leitura
    // Valem para o resultado do último `resolver` (chame-o antes quando `sujo()` for verdadeiro).

    /// Tensão do nó, em volts (nó flutuante lê 0 V; veja [`Circuito::flutuante`]).
    pub fn tensao(&self, no: No) -> f64 {
        debug_assert!(!self.sujo, "chame resolver() antes de ler");
        self.v_no.get(no.0).copied().unwrap_or(0.0)
    }

    /// Nenhuma fonte alcança o nó.
    pub fn flutuante(&self, no: No) -> bool {
        self.flut.get(no.0).copied().unwrap_or(false)
    }

    /// Corrente do elemento, em ampères: resistor/botão/LED de `a` para `b`; pino = o que ele
    /// injeta no nó (negativo = drena); fonte = o que fornece; NPN = Ic; MOSFET = Id;
    /// potenciômetro = trecho `a`→cursor.
    pub fn corrente(&self, id: Id) -> f64 {
        debug_assert!(!self.sujo, "chame resolver() antes de ler");
        self.i_el.get(id.0).copied().unwrap_or(0.0)
    }

    /// Brilho do LED de 0 a 1 (1 = 10 mA ou mais). 0 se `id` não for LED.
    pub fn brilho_led(&self, id: Id) -> f64 {
        match self.elementos.get(id.0) {
            Some(Elemento::Led { .. }) => (self.corrente(id) / LED_NOMINAL_A).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// LED conduzindo o bastante para ser visto (≥ 0,2 mA).
    pub fn led_aceso(&self, id: Id) -> bool {
        matches!(self.elementos.get(id.0), Some(Elemento::Led { .. }))
            && self.corrente(id) >= LED_MINIMA_A
    }

    /// Nível lido pelo pino (limiares 25%/75% de Vdd). Qualquer modo lê o pad.
    pub fn nivel_pino(&self, id: Id) -> Nivel {
        debug_assert!(!self.sujo, "chame resolver() antes de ler");
        match self.elementos.get(id.0) {
            Some(Elemento::Pino(p)) => {
                if self.flutuante(No(p.no)) {
                    Nivel::Flutuante
                } else {
                    nivel_de(self.tensao(No(p.no)), p.vdd)
                }
            }
            _ => Nivel::Flutuante,
        }
    }

    /// Nível lógico de um nó qualquer para um Vdd dado.
    pub fn nivel_no(&self, no: No, vdd: f64) -> Nivel {
        if self.flutuante(no) {
            Nivel::Flutuante
        } else {
            nivel_de(self.tensao(no), vdd)
        }
    }

    /// Leitura de ADC ideal: tensão do nó convertida em contagens de `bits` bits com `vref`.
    /// (Não modela a não linearidade do ADC do ESP32.)
    pub fn adc(&self, no: No, bits: u32, vref: f64) -> u32 {
        let max = ((1u64 << bits) - 1) as f64;
        (self.tensao(no) / vref * max).round().clamp(0.0, max) as u32
    }

    /// Região de operação do NPN (`Corte` se `id` não for NPN).
    pub fn estado_transistor(&self, id: Id) -> EstadoTransistor {
        match self.elementos.get(id.0) {
            Some(Elemento::Npn { estado, .. }) => *estado,
            _ => EstadoTransistor::Corte,
        }
    }

    pub fn mosfet_ligado(&self, id: Id) -> bool {
        matches!(
            self.elementos.get(id.0),
            Some(Elemento::Nmos { ligado: true, .. })
        )
    }

    /// Contato do botão fechado agora.
    pub fn botao_fechado(&self, id: Id) -> bool {
        matches!(self.elementos.get(id.0), Some(Elemento::Botao(b)) if b.contato)
    }

    pub fn avisos(&self) -> &[Aviso] {
        debug_assert!(!self.sujo, "chame resolver() antes de ler");
        &self.avisos
    }

    /// Passadas de ajuste de estados do último cálculo (1 = circuito sem peças não lineares
    /// que mudaram).
    pub fn iteracoes(&self) -> usize {
        self.iteracoes
    }
}
