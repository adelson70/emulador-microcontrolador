//! O "ar" compartilhado: quem transmite, quem escuta, quem ouve o quê.
//!
//! Cada rádio tem uma posição no Mapa (as mesmas coordenadas de `laboratorio::Dispositivo`) e
//! avisa o ar do que faz (`EventoAr`): começar a escutar um canal, parar, transmitir um quadro.
//! No fim de cada transmissão o ar decide, para cada rádio que escutava aquele canal o tempo
//! todo, se o quadro chega:
//!
//! 1. **Alcance:** RSSI = potência − perda de percurso (log-distância); abaixo da sensibilidade
//!    do canal, não chega.
//! 2. **Colisão:** outra transmissão que interfere (mesma frequência e modulação compatível),
//!    sobreposta no tempo e audível no receptor derruba o quadro. Com `captura_db`, o quadro
//!    sobrevive se for pelo menos tantos dB mais forte que cada interferente.
//! 3. **Perda:** sorteio com a probabilidade configurada (global ou por enlace), com semente fixa
//!    para o Modo Simulação ser repetível.
//!
//! Contrato com quem integra: registre os eventos em ordem de tempo e chame `avancar(t)` antes
//! de entregar a qualquer rádio algo que aconteça depois de `t`. `proximo_evento()` diz quando
//! termina a próxima transmissão.

use crate::canal::Canal;
use crate::propagacao::{perda_percurso_db, ruido_dbm};
use crate::Ns;
use std::collections::{HashMap, VecDeque};

/// Identificador de um rádio no ar (índice; não é reaproveitado).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdRadio(pub u32);

/// O que um rádio faz no ar.
#[derive(Clone, Debug, PartialEq)]
pub enum EventoAr {
    /// Começa a transmitir `dados` em `t`; a transmissão dura `duracao` ns.
    Transmitir {
        t: Ns,
        canal: Canal,
        potencia_dbm: f64,
        duracao: Ns,
        dados: Vec<u8>,
    },
    /// A partir de `t`, escuta `canal` (`None` = surdo: dormindo, em espera ou transmitindo).
    Escutar { t: Ns, canal: Option<Canal> },
}

impl EventoAr {
    pub fn t(&self) -> Ns {
        match self {
            EventoAr::Transmitir { t, .. } | EventoAr::Escutar { t, .. } => *t,
        }
    }
}

/// Configuração do ar.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigAr {
    /// Metros por unidade de coordenada do Mapa. Padrão 0,1 (10 px = 1 m): dois cartões vizinhos
    /// no Mapa (~210 px) ficam a ~21 m.
    pub metros_por_unidade: f64,
    /// Expoente da perda de percurso (2 = espaço livre; padrão 3 = dentro de casa).
    pub expoente_perda: f64,
    /// Probabilidade (0 a 1) de perder cada quadro que chegaria. Padrão 0.
    pub perda: f64,
    /// Semente do sorteio de perdas (mesma semente = mesmas perdas).
    pub semente: u64,
    /// Efeito captura: o quadro sobrevive a uma colisão se for ao menos tantos dB mais forte que
    /// cada interferente. `None` (padrão) = toda colisão derruba os dois.
    pub captura_db: Option<f64>,
}

impl Default for ConfigAr {
    fn default() -> Self {
        ConfigAr {
            metros_por_unidade: 0.1,
            expoente_perda: 3.0,
            perda: 0.0,
            semente: 0x5EED_0000_0A12_0001,
            captura_db: None,
        }
    }
}

/// Um quadro que chegou a um receptor.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrega {
    /// Fim da transmissão (é quando o receptor tem o quadro inteiro).
    pub t: Ns,
    pub receptor: IdRadio,
    pub emissor: IdRadio,
    pub canal: Canal,
    pub dados: Vec<u8>,
    pub rssi_dbm: f64,
    pub snr_db: f64,
}

/// Por que um quadro não chegou a um rádio que escutava o canal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motivo {
    ForaDeAlcance,
    Colisao,
    Perda,
}

/// Registro de um quadro que não chegou (para a interface e os testes).
#[derive(Clone, Debug, PartialEq)]
pub struct Descarte {
    pub t: Ns,
    pub emissor: IdRadio,
    pub receptor: IdRadio,
    pub motivo: Motivo,
}

/// Contadores desde a criação do ar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estatistica {
    pub transmissoes: u64,
    pub entregas: u64,
    pub fora_de_alcance: u64,
    pub colisoes: u64,
    pub perdas: u64,
}

struct Radio {
    nome: String,
    x: f64,
    y: f64,
    ativo: bool,
    /// Mudanças de escuta `(t, canal)`, em ordem; a primeira vale desde então.
    escuta: Vec<(Ns, Option<Canal>)>,
}

#[derive(Clone)]
struct Transmissao {
    seq: u64,
    emissor: IdRadio,
    canal: Canal,
    inicio: Ns,
    fim: Ns,
    potencia_dbm: f64,
    dados: Vec<u8>,
}

const MAX_DESCARTES: usize = 1024;

pub struct Ar {
    config: ConfigAr,
    radios: Vec<Radio>,
    pendentes: Vec<Transmissao>,
    resolvidas: Vec<Transmissao>,
    entregas: Vec<Entrega>,
    descartes: VecDeque<Descarte>,
    perda_enlace: HashMap<(IdRadio, IdRadio), f64>,
    estatistica: Estatistica,
    sorteio: u64,
    seq: u64,
    agora: Ns,
}

impl Default for Ar {
    fn default() -> Self {
        Ar::novo(ConfigAr::default())
    }
}

impl Ar {
    pub fn novo(config: ConfigAr) -> Self {
        let sorteio = config.semente;
        Ar {
            config,
            radios: vec![],
            pendentes: vec![],
            resolvidas: vec![],
            entregas: vec![],
            descartes: VecDeque::new(),
            perda_enlace: HashMap::new(),
            estatistica: Estatistica::default(),
            sorteio,
            seq: 0,
            agora: 0,
        }
    }

    pub fn config(&self) -> &ConfigAr {
        &self.config
    }

    /// Troca a configuração. A semente só recomeça o sorteio se mudar.
    pub fn configurar(&mut self, config: ConfigAr) {
        if config.semente != self.config.semente {
            self.sorteio = config.semente;
        }
        self.config = config;
    }

    /// Hora até onde o ar já decidiu.
    pub fn agora(&self) -> Ns {
        self.agora
    }

    /// Coloca um rádio no ar, na posição `(x, y)` do Mapa. Começa surdo.
    pub fn adicionar(&mut self, nome: impl Into<String>, x: f64, y: f64) -> IdRadio {
        self.radios.push(Radio {
            nome: nome.into(),
            x,
            y,
            ativo: true,
            escuta: vec![(0, None)],
        });
        IdRadio(self.radios.len() as u32 - 1)
    }

    /// Tira o rádio do ar (o id não é reaproveitado). O que ele já transmitiu segue no ar.
    pub fn remover(&mut self, id: IdRadio) {
        let t = self.agora;
        if let Some(r) = self.radios.get_mut(id.0 as usize) {
            r.ativo = false;
            r.escuta.push((t, None));
        }
    }

    pub fn nome(&self, id: IdRadio) -> Option<&str> {
        self.radios.get(id.0 as usize).map(|r| r.nome.as_str())
    }

    pub fn ids(&self) -> impl Iterator<Item = IdRadio> + '_ {
        self.radios
            .iter()
            .enumerate()
            .filter(|(_, r)| r.ativo)
            .map(|(i, _)| IdRadio(i as u32))
    }

    /// Move o rádio no Mapa (vale para os quadros que terminarem daqui em diante).
    pub fn mover(&mut self, id: IdRadio, x: f64, y: f64) {
        if let Some(r) = self.radios.get_mut(id.0 as usize) {
            r.x = x;
            r.y = y;
        }
    }

    pub fn posicao(&self, id: IdRadio) -> Option<(f64, f64)> {
        self.radios.get(id.0 as usize).map(|r| (r.x, r.y))
    }

    /// Distância em metros entre dois rádios.
    pub fn distancia_m(&self, a: IdRadio, b: IdRadio) -> f64 {
        match (self.radios.get(a.0 as usize), self.radios.get(b.0 as usize)) {
            (Some(a), Some(b)) => {
                ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt() * self.config.metros_por_unidade
            }
            _ => f64::INFINITY,
        }
    }

    /// RSSI (dBm) com que `receptor` ouve `emissor` transmitindo com `potencia_dbm` em `canal`.
    pub fn rssi_dbm(
        &self,
        emissor: IdRadio,
        receptor: IdRadio,
        canal: &Canal,
        potencia_dbm: f64,
    ) -> f64 {
        let d = self.distancia_m(emissor, receptor);
        potencia_dbm - perda_percurso_db(d, canal.frequencia_hz, self.config.expoente_perda)
    }

    /// Perda própria do enlace a–b (vale nos dois sentidos); `None` volta à perda global.
    pub fn definir_perda_enlace(&mut self, a: IdRadio, b: IdRadio, perda: Option<f64>) {
        let chave = if a <= b { (a, b) } else { (b, a) };
        match perda {
            Some(p) => {
                self.perda_enlace.insert(chave, p.clamp(0.0, 1.0));
            }
            None => {
                self.perda_enlace.remove(&chave);
            }
        }
    }

    fn perda_de(&self, a: IdRadio, b: IdRadio) -> f64 {
        let chave = if a <= b { (a, b) } else { (b, a) };
        self.perda_enlace
            .get(&chave)
            .copied()
            .unwrap_or(self.config.perda)
            .clamp(0.0, 1.0)
    }

    /// Registra o que o rádio `id` fez. Eventos anteriores a `agora()` são tratados como `agora()`.
    pub fn registrar(&mut self, id: IdRadio, evento: EventoAr) {
        let Some(r) = self.radios.get_mut(id.0 as usize) else {
            return;
        };
        if !r.ativo {
            return;
        }
        let t = evento.t().max(self.agora);
        match evento {
            EventoAr::Escutar { canal, .. } => {
                let ultimo = r.escuta.last().map(|e| e.0).unwrap_or(0);
                r.escuta.push((t.max(ultimo), canal));
            }
            EventoAr::Transmitir {
                canal,
                potencia_dbm,
                duracao,
                dados,
                ..
            } => {
                // quem transmite não escuta (meio duplex)
                let ultimo = r.escuta.last().map(|e| e.0).unwrap_or(0);
                if r.escuta.last().is_some_and(|e| e.1.is_some()) {
                    r.escuta.push((t.max(ultimo), None));
                }
                self.seq += 1;
                self.estatistica.transmissoes += 1;
                self.pendentes.push(Transmissao {
                    seq: self.seq,
                    emissor: id,
                    canal,
                    inicio: t,
                    fim: t + duracao.max(1),
                    potencia_dbm,
                    dados,
                });
            }
        }
    }

    /// Fim da próxima transmissão ainda no ar.
    pub fn proximo_evento(&self) -> Option<Ns> {
        self.pendentes.iter().map(|tx| tx.fim).min()
    }

    /// Há algum sinal audível em `canal` para o rádio `id` em `t`? Devolve o RSSI mais forte.
    /// Serve para detecção de portadora (RPD do nRF24, CAD do LoRa).
    pub fn sinal_no_canal(&self, id: IdRadio, canal: &Canal, t: Ns) -> Option<f64> {
        self.pendentes
            .iter()
            .chain(self.resolvidas.iter())
            .filter(|tx| tx.emissor != id && tx.inicio <= t && t < tx.fim)
            .filter(|tx| tx.canal.interfere(canal))
            .map(|tx| self.rssi_dbm(tx.emissor, id, &tx.canal, tx.potencia_dbm))
            .filter(|rssi| *rssi >= canal.sensibilidade_dbm())
            .reduce(f64::max)
    }

    /// Decide todas as transmissões que terminam até `ate` (inclusive).
    pub fn avancar(&mut self, ate: Ns) {
        loop {
            let prox = self
                .pendentes
                .iter()
                .enumerate()
                .filter(|(_, tx)| tx.fim <= ate)
                .min_by_key(|(_, tx)| (tx.fim, tx.seq))
                .map(|(i, _)| i);
            let Some(i) = prox else { break };
            let tx = self.pendentes.swap_remove(i);
            self.resolver(&tx);
            self.resolvidas.push(tx);
        }
        self.agora = self.agora.max(ate);
        self.podar();
    }

    /// Quadros entregues desde a última chamada, em ordem de tempo e de receptor.
    pub fn tirar_entregas(&mut self) -> Vec<Entrega> {
        let mut v = std::mem::take(&mut self.entregas);
        v.sort_by_key(|e| (e.t, e.receptor));
        v
    }

    /// Quadros descartados desde a última chamada (guarda no máximo os 1024 mais recentes).
    pub fn tirar_descartes(&mut self) -> Vec<Descarte> {
        self.descartes.drain(..).collect()
    }

    pub fn estatistica(&self) -> Estatistica {
        self.estatistica
    }

    fn descartar(&mut self, t: Ns, emissor: IdRadio, receptor: IdRadio, motivo: Motivo) {
        match motivo {
            Motivo::ForaDeAlcance => self.estatistica.fora_de_alcance += 1,
            Motivo::Colisao => self.estatistica.colisoes += 1,
            Motivo::Perda => self.estatistica.perdas += 1,
        }
        if self.descartes.len() == MAX_DESCARTES {
            self.descartes.pop_front();
        }
        self.descartes.push_back(Descarte {
            t,
            emissor,
            receptor,
            motivo,
        });
    }

    /// O rádio escutou `canal` sem parar de `inicio` até `fim`?
    fn escutou(&self, id: IdRadio, canal: &Canal, inicio: Ns, fim: Ns) -> bool {
        let esc = &self.radios[id.0 as usize].escuta;
        let i = esc.partition_point(|e| e.0 <= inicio);
        if i == 0 || esc[i - 1].1.as_ref() != Some(canal) {
            return false;
        }
        esc[i..]
            .iter()
            .take_while(|e| e.0 < fim)
            .all(|e| e.1.as_ref() == Some(canal))
    }

    fn transmitiu_entre(&self, id: IdRadio, inicio: Ns, fim: Ns, exceto: u64) -> bool {
        self.pendentes
            .iter()
            .chain(self.resolvidas.iter())
            .any(|u| u.seq != exceto && u.emissor == id && u.inicio < fim && u.fim > inicio)
    }

    fn sortear(&mut self) -> f64 {
        // splitmix64
        self.sorteio = self.sorteio.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.sorteio;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Sorteia a perda do enlace a→b: `true` = o quadro passa.
    pub(crate) fn sorteio_passa(&mut self, a: IdRadio, b: IdRadio) -> bool {
        let p = self.perda_de(a, b);
        !(p >= 1.0 || (p > 0.0 && self.sortear() < p))
    }

    fn resolver(&mut self, tx: &Transmissao) {
        let sens = tx.canal.sensibilidade_dbm();
        let ruido = ruido_dbm(tx.canal.largura_hz());
        for i in 0..self.radios.len() {
            let rx = IdRadio(i as u32);
            if rx == tx.emissor || !self.radios[i].ativo {
                continue;
            }
            if !self.escutou(rx, &tx.canal, tx.inicio, tx.fim)
                || self.transmitiu_entre(rx, tx.inicio, tx.fim, tx.seq)
            {
                continue;
            }
            let rssi = self.rssi_dbm(tx.emissor, rx, &tx.canal, tx.potencia_dbm);
            if rssi < sens {
                self.descartar(tx.fim, tx.emissor, rx, Motivo::ForaDeAlcance);
                continue;
            }
            let colidiu = self
                .pendentes
                .iter()
                .chain(self.resolvidas.iter())
                .filter(|u| u.seq != tx.seq && u.emissor != rx)
                .filter(|u| u.canal.interfere(&tx.canal) && u.inicio < tx.fim && u.fim > tx.inicio)
                .map(|u| self.rssi_dbm(u.emissor, rx, &u.canal, u.potencia_dbm))
                .filter(|r| *r >= sens)
                .any(|r| match self.config.captura_db {
                    Some(c) => rssi - r < c,
                    None => true,
                });
            if colidiu {
                self.descartar(tx.fim, tx.emissor, rx, Motivo::Colisao);
                continue;
            }
            if !self.sorteio_passa(tx.emissor, rx) {
                self.descartar(tx.fim, tx.emissor, rx, Motivo::Perda);
                continue;
            }
            self.estatistica.entregas += 1;
            self.entregas.push(Entrega {
                t: tx.fim,
                receptor: rx,
                emissor: tx.emissor,
                canal: tx.canal,
                dados: tx.dados.clone(),
                rssi_dbm: rssi,
                snr_db: rssi - ruido,
            });
        }
    }

    /// Esquece transmissões e escutas que não podem mais influir em nada.
    fn podar(&mut self) {
        let limite = self
            .pendentes
            .iter()
            .map(|tx| tx.inicio)
            .min()
            .unwrap_or(self.agora)
            .min(self.agora);
        self.resolvidas.retain(|tx| tx.fim > limite);
        for r in &mut self.radios {
            let i = r.escuta.partition_point(|e| e.0 <= limite);
            if i > 1 {
                r.escuta.drain(..i - 1);
            }
        }
    }
}
