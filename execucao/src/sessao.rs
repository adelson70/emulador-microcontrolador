//! Uma sessão de execução: um microcontrolador do laboratório numa thread própria, com o relógio
//! emulado andando no ritmo pedido (tempo real, mais devagar ou o mais rápido possível).
//!
//! Quem usa (o servidor) fala com a thread por comandos e lê o estado publicado: nada aqui bloqueia
//! a interface. O chip é criado dentro da thread (nem todo chip emulado é `Send`).

use crate::bancada::Bancada;
use crate::firmware::{carregar, criar_mcu_com_mac, FirmwareLido};
use crate::mcu::McuLigado;
use crate::rede_lab::{ler_mac, RedeLaboratorio};
use laboratorio::catalogo::TipoPlaca;
use laboratorio::Laboratorio;
use nucleo::{Estado, Instante};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Quanto tempo emulado a thread anda por vez antes de olhar os comandos.
const PASSO_NS: u64 = 10_000_000;
/// De quanto em quanto tempo real o estado é publicado enquanto roda.
const PUBLICAR_A_CADA: Duration = Duration::from_millis(30);
/// Quanto da saída serial fica guardado (o resto é descartado, do começo).
const LIMITE_SERIAL: usize = 1 << 20;
/// Passo de quem está na rede: a cada 1 ms emulado os quadros vão e voltam.
const PASSO_REDE_NS: u64 = 1_000_000;
/// Quanto esperar a thread responder um comando.
const ESPERA_COMANDO: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoSessao {
    Pausado,
    Rodando,
    Parado(String),
}

impl EstadoSessao {
    pub fn texto(&self) -> &'static str {
        match self {
            EstadoSessao::Pausado => "pausado",
            EstadoSessao::Rodando => "rodando",
            EstadoSessao::Parado(_) => "parado",
        }
    }
}

struct Publico {
    estado: EstadoSessao,
    tempo_ns: u64,
    velocidade: f64,
    detalhes: Value,
    versao: u64,
}

struct LogSerial {
    /// Posição absoluta do primeiro byte guardado.
    base: u64,
    buf: Vec<u8>,
}

struct Compartilhado {
    publico: Mutex<Publico>,
    serial: Mutex<LogSerial>,
}

type Resposta = Sender<Result<Value, String>>;

enum Op {
    Executar {
        velocidade: Option<f64>,
        por_segundos: Option<f64>,
    },
    Pausar,
    Reiniciar,
    SerialEscrever(u8, Vec<u8>),
    UartLer {
        porta: u8,
        tudo: bool,
        desde: Option<u64>,
    },
    PinoLer(String),
    PinoDefinir {
        pino: String,
        nivel: Option<Option<bool>>,
        milivolts: Option<f64>,
    },
    PecaAjustar {
        peca: String,
        propriedade: String,
        valor: Value,
    },
    Tela {
        peca: Option<String>,
        formato: String,
    },
    Laboratorio(Box<Laboratorio>),
    Encerrar,
}

struct Comando {
    op: Op,
    resp: Resposta,
}

/// Descrição fixa da sessão.
#[derive(Clone, Debug)]
pub struct InfoSessao {
    pub dispositivo: String,
    pub familia: String,
    pub chip: String,
    pub firmware: String,
    pub firmware_bytes: usize,
    pub formato: String,
}

pub struct Sessao {
    pub info: InfoSessao,
    tx: Sender<Comando>,
    comp: Arc<Compartilhado>,
    /// Até onde o MCP já leu a serial (posição absoluta).
    cursor: Mutex<u64>,
    fio: Mutex<Option<JoinHandle<()>>>,
}

impl Sessao {
    /// Cria o chip, grava o firmware, liga a bancada do laboratório e deixa **pausado**.
    pub fn criar(
        placa: &'static TipoPlaca,
        firmware: FirmwareLido,
        lab: &Laboratorio,
        dispositivo: &str,
    ) -> Result<Sessao, String> {
        Self::criar_com_rede(placa, firmware, lab, dispositivo, None)
    }

    /// Como `criar`, ligando o Wi-Fi do chip (só ESP32) à rede do laboratório, se o dispositivo
    /// estiver ligado a um roteador no Mapa.
    pub fn criar_com_rede(
        placa: &'static TipoPlaca,
        firmware: FirmwareLido,
        lab: &Laboratorio,
        dispositivo: &str,
        rede: Option<Arc<RedeLaboratorio>>,
    ) -> Result<Sessao, String> {
        let comp = Arc::new(Compartilhado {
            publico: Mutex::new(Publico {
                estado: EstadoSessao::Pausado,
                tempo_ns: 0,
                velocidade: 1.0,
                detalhes: json!({}),
                versao: 0,
            }),
            serial: Mutex::new(LogSerial {
                base: 0,
                buf: vec![],
            }),
        });
        let (tx, rx) = channel::<Comando>();
        let (pronto_tx, pronto_rx) = channel::<Result<(String, String), String>>();
        let comp_fio = comp.clone();
        let lab = lab.clone();
        let disp = dispositivo.to_string();
        let fw = firmware.clone();
        let fio = std::thread::Builder::new()
            .name(format!("execucao-{dispositivo}"))
            .spawn(move || {
                let mac = lab
                    .dispositivo(&disp)
                    .and_then(|d| d.rede.mac.as_deref())
                    .and_then(ler_mac);
                let montar = || -> Result<(Bancada, String, String), String> {
                    let mut mcu = criar_mcu_com_mac(placa, mac)?;
                    let info = mcu.info();
                    let formato = carregar(mcu.as_mut(), &fw)?;
                    let b = Bancada::nova(mcu, &lab, &disp)?;
                    Ok((b, info.chip.to_string(), format!("{formato:?}")))
                };
                match montar() {
                    Ok((mut b, chip, formato)) => {
                        let lig = rede.and_then(|r| {
                            b.mcu().tem_wifi().then(|| LigacaoRede {
                                rede: r,
                                disp: disp.clone(),
                                ligada: false,
                            })
                        });
                        let mut lig = lig;
                        if let Some(l) = lig.as_mut() {
                            l.tentar(b.mcu(), false);
                        }
                        let _ = pronto_tx.send(Ok((chip, formato)));
                        laco(b, rx, comp_fio, lig);
                    }
                    Err(e) => {
                        let _ = pronto_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| format!("não consegui criar a thread de execução: {e}"))?;
        let (chip, formato) = pronto_rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| "a execução não ficou pronta a tempo".to_string())??;
        Ok(Sessao {
            info: InfoSessao {
                dispositivo: dispositivo.to_string(),
                familia: placa.familia.to_string(),
                chip,
                firmware: firmware.nome,
                firmware_bytes: firmware.bytes,
                formato,
            },
            tx,
            comp,
            cursor: Mutex::new(0),
            fio: Mutex::new(Some(fio)),
        })
    }

    fn enviar(&self, op: Op) -> Result<Value, String> {
        let (resp, rx) = channel();
        self.tx
            .send(Comando { op, resp })
            .map_err(|_| "a execução terminou".to_string())?;
        rx.recv_timeout(ESPERA_COMANDO)
            .map_err(|_| "a execução não respondeu a tempo".to_string())?
    }

    pub fn executar(
        &self,
        velocidade: Option<f64>,
        por_segundos: Option<f64>,
    ) -> Result<Value, String> {
        self.enviar(Op::Executar {
            velocidade,
            por_segundos,
        })
    }

    pub fn pausar(&self) -> Result<Value, String> {
        self.enviar(Op::Pausar)
    }

    pub fn reiniciar(&self) -> Result<Value, String> {
        self.enviar(Op::Reiniciar)
    }

    pub fn serial_escrever(&self, porta: u8, dados: Vec<u8>) -> Result<Value, String> {
        self.enviar(Op::SerialEscrever(porta, dados))
    }

    /// Texto da UART 1 a 3 (ver `Bancada::uart_extra`): `{texto, fim}`.
    pub fn uart_ler(&self, porta: u8, tudo: bool, desde: Option<u64>) -> Result<Value, String> {
        self.enviar(Op::UartLer { porta, tudo, desde })
    }

    pub fn pino_ler(&self, pino: &str) -> Result<Value, String> {
        self.enviar(Op::PinoLer(pino.to_string()))
    }

    pub fn pino_definir(
        &self,
        pino: &str,
        nivel: Option<Option<bool>>,
        milivolts: Option<f64>,
    ) -> Result<Value, String> {
        self.enviar(Op::PinoDefinir {
            pino: pino.to_string(),
            nivel,
            milivolts,
        })
    }

    pub fn peca_ajustar(
        &self,
        peca: &str,
        propriedade: &str,
        valor: Value,
    ) -> Result<Value, String> {
        self.enviar(Op::PecaAjustar {
            peca: peca.to_string(),
            propriedade: propriedade.to_string(),
            valor,
        })
    }

    pub fn tela(&self, peca: Option<&str>, formato: &str) -> Result<Value, String> {
        self.enviar(Op::Tela {
            peca: peca.map(str::to_string),
            formato: formato.to_string(),
        })
    }

    /// O laboratório mudou (peça, fio…): refaz a netlist da bancada.
    pub fn atualizar_laboratorio(&self, lab: &Laboratorio) -> Result<Value, String> {
        self.enviar(Op::Laboratorio(Box::new(lab.clone())))
    }

    pub fn estado(&self) -> EstadoSessao {
        self.comp.publico.lock().unwrap().estado.clone()
    }

    /// Número que cresce a cada vez que o estado publicado muda.
    pub fn versao(&self) -> u64 {
        self.comp.publico.lock().unwrap().versao
    }

    /// Estado completo em JSON (para o MCP e para a interface).
    pub fn estado_json(&self) -> Value {
        let p = self.comp.publico.lock().unwrap();
        let total = {
            let s = self.comp.serial.lock().unwrap();
            s.base + s.buf.len() as u64
        };
        let mut v = match p.detalhes.clone() {
            Value::Object(o) => o,
            _ => Default::default(),
        };
        v.insert("dispositivo".into(), json!(self.info.dispositivo));
        v.insert("estado".into(), json!(p.estado.texto()));
        if let EstadoSessao::Parado(m) = &p.estado {
            v.insert("parada".into(), json!(m));
        }
        v.insert("tempo_s".into(), json!(p.tempo_ns as f64 / 1e9));
        v.insert("velocidade".into(), json!(p.velocidade));
        v.insert("familia".into(), json!(self.info.familia));
        v.insert("chip".into(), json!(self.info.chip));
        v.insert(
            "firmware".into(),
            json!({ "nome": self.info.firmware, "bytes": self.info.firmware_bytes,
                    "formato": self.info.formato }),
        );
        v.insert("serial_bytes".into(), json!(total));
        Value::Object(v)
    }

    /// Posição absoluta do fim da saída serial.
    pub fn serial_total(&self) -> u64 {
        let s = self.comp.serial.lock().unwrap();
        s.base + s.buf.len() as u64
    }

    /// Bytes da serial a partir de `desde` (posição absoluta), com a posição de onde começam e
    /// a do fim.
    fn serial_bytes(&self, desde: u64) -> (Vec<u8>, u64, u64) {
        let s = self.comp.serial.lock().unwrap();
        let ini = desde.max(s.base);
        let fim = s.base + s.buf.len() as u64;
        (s.buf[(ini - s.base) as usize..].to_vec(), ini, fim)
    }

    /// Texto da serial a partir de `desde` (posição absoluta) e a nova posição.
    pub fn serial_desde(&self, desde: u64) -> (String, u64) {
        let (dados, _, fim) = self.serial_bytes(desde);
        (String::from_utf8_lossy(&dados).into_owned(), fim)
    }

    /// O que a serial escreveu desde a última leitura do MCP (ou tudo, com `tudo`).
    pub fn serial_ler(&self, tudo: bool) -> String {
        let mut c = self.cursor.lock().unwrap();
        let (texto, fim) = self.serial_desde(if tudo { 0 } else { *c });
        *c = fim;
        texto
    }

    /// Espera `texto` aparecer na serial (a partir da última leitura). Devolve o que foi lido
    /// até o fim do texto achado. Bloqueia a thread que chama.
    pub fn serial_esperar(&self, texto: &str, timeout: Duration) -> Result<String, String> {
        let limite = Instant::now() + timeout;
        loop {
            {
                let mut c = self.cursor.lock().unwrap();
                let (dados, ini, _) = self.serial_bytes(*c);
                let agulha = texto.as_bytes();
                if let Some(pos) = dados.windows(agulha.len().max(1)).position(|w| w == agulha) {
                    let ate = pos + agulha.len();
                    *c = ini + ate as u64;
                    return Ok(String::from_utf8_lossy(&dados[..ate]).into_owned());
                }
            }
            match self.estado() {
                EstadoSessao::Rodando => {}
                EstadoSessao::Pausado => {
                    return Err(format!(
                        "'{texto}' não apareceu e o dispositivo está pausado: use executar"
                    ))
                }
                EstadoSessao::Parado(m) => {
                    return Err(format!("'{texto}' não apareceu: o chip parou ({m})"))
                }
            }
            if Instant::now() >= limite {
                let (visto, _) = self.serial_desde(*self.cursor.lock().unwrap());
                let fim: String = visto
                    .chars()
                    .rev()
                    .take(300)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                return Err(format!(
                    "'{texto}' não apareceu em {:.1} s. Serial recente: {fim:?}",
                    timeout.as_secs_f64()
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Espera a execução sair de `Rodando` (fim do `por_segundos`, parada ou pausa).
    pub fn esperar_fim(&self, timeout: Duration) -> Result<EstadoSessao, String> {
        let limite = Instant::now() + timeout;
        loop {
            let e = self.estado();
            if e != EstadoSessao::Rodando {
                return Ok(e);
            }
            if Instant::now() >= limite {
                return Err(format!(
                    "a execução ainda não terminou depois de {:.0} s",
                    timeout.as_secs_f64()
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let (resp, _rx) = channel();
        let _ = self.tx.send(Comando {
            op: Op::Encerrar,
            resp,
        });
        if let Some(h) = self.fio.lock().unwrap().take() {
            let _ = h.join();
        }
    }
}

fn publicar(comp: &Compartilhado, b: &mut Bancada, estado: &EstadoSessao, velocidade: f64) {
    let detalhes = b.estado();
    let mut p = comp.publico.lock().unwrap();
    p.estado = estado.clone();
    p.tempo_ns = b.agora().ns();
    p.velocidade = velocidade;
    p.detalhes = detalhes;
    p.versao += 1;
}

fn guardar_serial(comp: &Compartilhado, b: &mut Bancada) {
    let novo = b.serial_novo();
    if novo.is_empty() {
        return;
    }
    let mut s = comp.serial.lock().unwrap();
    s.buf.extend(novo);
    if s.buf.len() > LIMITE_SERIAL {
        let sobra = s.buf.len() - LIMITE_SERIAL;
        s.buf.drain(..sobra);
        s.base += sobra as u64;
    }
}

/// O Wi-Fi do chip ligado à rede do laboratório.
struct LigacaoRede {
    rede: Arc<RedeLaboratorio>,
    disp: String,
    /// O AP virtual do chip já está em modo relé.
    ligada: bool,
}

impl LigacaoRede {
    /// Liga o AP virtual do chip se o dispositivo está num roteador (`forcar` refaz, depois do
    /// reset).
    fn tentar(&mut self, mcu: &mut dyn McuLigado, forcar: bool) {
        if self.ligada && !forcar {
            return;
        }
        if let Some(cfg) = self.rede.config_wifi(&self.disp) {
            self.ligada = mcu.rede_ligar(&cfg).is_ok();
        }
    }

    fn trocar(&self, b: &mut Bancada) {
        if self.ligada {
            let us = b.agora().ns() / 1000;
            self.rede.trocar(&self.disp, b.mcu(), us);
        }
    }
}

fn laco(
    mut b: Bancada,
    rx: Receiver<Comando>,
    comp: Arc<Compartilhado>,
    mut lig: Option<LigacaoRede>,
) {
    let mut estado = EstadoSessao::Pausado;
    let mut velocidade = 1.0f64;
    let mut fim_pedido: Option<Instante> = None;
    let mut ultimo_publicar = Instant::now();
    let mut pendente: Option<Comando> = None;
    publicar(&comp, &mut b, &estado, velocidade);
    loop {
        // espera comando (parado) ou só olha (rodando)
        let cmd = if pendente.is_some() {
            pendente.take()
        } else if estado == EstadoSessao::Rodando {
            rx.try_recv().ok()
        } else {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        if let Some(c) = cmd {
            let resultado: Result<Value, String> = match c.op {
                Op::Encerrar => return,
                Op::Executar {
                    velocidade: v,
                    por_segundos,
                } => {
                    if let Some(v) = v {
                        if !(v.is_finite() && v >= 0.0) {
                            let _ = c
                                .resp
                                .send(Err("velocidade precisa ser 0 (máximo) ou maior".into()));
                            continue;
                        }
                        velocidade = v;
                    }
                    if let EstadoSessao::Parado(m) = &estado {
                        Err(format!("o chip parou ({m}); use reiniciar"))
                    } else {
                        fim_pedido = por_segundos
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .map(|s| Instante(b.agora().ns() + (s * 1e9) as u64));
                        estado = EstadoSessao::Rodando;
                        Ok(json!({ "estado": "rodando", "velocidade": velocidade }))
                    }
                }
                Op::Pausar => {
                    if estado == EstadoSessao::Rodando {
                        estado = EstadoSessao::Pausado;
                    }
                    fim_pedido = None;
                    Ok(json!({ "estado": estado.texto(), "tempo_s": b.agora().segundos() }))
                }
                Op::Reiniciar => {
                    b.reiniciar();
                    if let Some(l) = lig.as_mut() {
                        l.tentar(b.mcu(), true);
                    }
                    estado = EstadoSessao::Pausado;
                    fim_pedido = None;
                    Ok(json!({ "estado": "pausado", "tempo_s": b.agora().segundos() }))
                }
                Op::SerialEscrever(porta, dados) => b
                    .serial_escrever(porta, &dados)
                    .map(|_| json!({ "bytes": dados.len() })),
                Op::UartLer { porta, tudo, desde } => b
                    .uart_extra(porta, tudo, desde)
                    .map(|(texto, fim)| json!({ "texto": texto, "fim": fim })),
                Op::PinoLer(p) => b.pino_ler(&p),
                Op::PinoDefinir {
                    pino,
                    nivel,
                    milivolts,
                } => b
                    .pino_definir(&pino, nivel, milivolts)
                    .map(|m| json!({ "mensagem": m })),
                Op::PecaAjustar {
                    peca,
                    propriedade,
                    valor,
                } => b
                    .peca_ajustar(&peca, &propriedade, &valor)
                    .map(|m| json!({ "mensagem": m })),
                Op::Tela { peca, formato } => b.tela(peca.as_deref(), &formato),
                Op::Laboratorio(lab) => {
                    b.atualizar(&lab);
                    if let Some(l) = lig.as_mut() {
                        l.tentar(b.mcu(), false);
                    }
                    Ok(json!({}))
                }
            };
            publicar(&comp, &mut b, &estado, velocidade);
            ultimo_publicar = Instant::now();
            let _ = c.resp.send(resultado);
            continue;
        }
        if estado != EstadoSessao::Rodando {
            continue;
        }
        // anda um passo
        let inicio = Instant::now();
        let agora = b.agora();
        let em_rede = lig.as_ref().is_some_and(|l| l.ligada);
        let passo = if em_rede { PASSO_REDE_NS } else { PASSO_NS };
        let mut alvo = Instante(agora.ns() + passo);
        if let Some(f) = fim_pedido {
            alvo = alvo.min(f);
        }
        let r = b.avancar_ate(alvo);
        if let Some(l) = lig.as_ref() {
            l.trocar(&mut b);
        }
        guardar_serial(&comp, &mut b);
        let passo_ns = b.agora().ns().saturating_sub(agora.ns());
        let mut mudou = false;
        if let Estado::Parado(m) = r {
            estado = EstadoSessao::Parado(m);
            mudou = true;
        } else if fim_pedido.is_some_and(|f| b.agora() >= f) {
            estado = EstadoSessao::Pausado;
            fim_pedido = None;
            mudou = true;
        }
        if mudou || ultimo_publicar.elapsed() >= PUBLICAR_A_CADA {
            publicar(&comp, &mut b, &estado, velocidade);
            ultimo_publicar = Instant::now();
        }
        // ritmo: no tempo real, o passo emulado dura o mesmo tanto no relógio da parede
        if velocidade > 0.0 && estado == EstadoSessao::Rodando {
            let desejado = Duration::from_secs_f64(passo_ns as f64 / 1e9 / velocidade);
            if let Some(resta) = desejado.checked_sub(inicio.elapsed()) {
                // a espera atende comando que chegar no meio
                match rx.recv_timeout(resta) {
                    Ok(c) => pendente = Some(c),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }
}
