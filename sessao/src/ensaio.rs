//! `Ensaio`: o laboratório e os chips andando num relógio emulado único, sem threads e sem
//! relógio do PC. Cada comando entra num instante emulado exato e tudo o que muda (pino, peça,
//! serial) é observado numa grade fixa (`passo_ns`). Tudo fica gravado numa [`Gravacao`].
//!
//! É o mesmo caminho de comandos da interface e do MCP (`{"acao": ...}`): os comandos do
//! laboratório vão para `laboratorio::aplicar`; os de execução, para a `Bancada` do crate
//! `execucao`.

use crate::gravacao::{Evento, Gravacao, PinoObservado, PASSO_PADRAO_NS};
use execucao::firmware::carregar;
use execucao::{criar_mcu_com_mac, ler_firmware, Bancada, McuLigado};
use laboratorio::catalogo::placa_de;
use laboratorio::{aplicar, Comando, Laboratorio};
use nucleo::{Estado, Instante};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Quem cria o chip (já com o firmware) quando chega um `firmware_carregar`.
///
/// Na gravação e na reprodução a fábrica tem de entregar o **mesmo** chip com o **mesmo**
/// firmware; senão a reprodução diverge (e o relatório diz onde).
pub trait Fabrica {
    fn criar(
        &mut self,
        lab: &Laboratorio,
        dispositivo: &str,
        comando: &Value,
    ) -> Result<Box<dyn McuLigado>, String>;
}

impl<T> Fabrica for T
where
    T: FnMut(&Laboratorio, &str, &Value) -> Result<Box<dyn McuLigado>, String>,
{
    fn criar(
        &mut self,
        lab: &Laboratorio,
        dispositivo: &str,
        comando: &Value,
    ) -> Result<Box<dyn McuLigado>, String> {
        self(lab, dispositivo, comando)
    }
}

/// Fábrica de verdade: lê o firmware do comando (`caminho`, `base64`, `bootloader`,
/// `particoes`, `nome`) como o servidor faz e cria o chip da placa do dispositivo, com o MAC
/// do Mapa (ESP32).
#[derive(Clone, Copy, Debug, Default)]
pub struct FabricaArquivos;

fn ler_mac(s: &str) -> Option<[u8; 6]> {
    let partes: Vec<u8> = s
        .split([':', '-'])
        .map(|p| u8::from_str_radix(p, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    partes.try_into().ok()
}

impl Fabrica for FabricaArquivos {
    fn criar(
        &mut self,
        lab: &Laboratorio,
        dispositivo: &str,
        comando: &Value,
    ) -> Result<Box<dyn McuLigado>, String> {
        let d = lab
            .dispositivo(dispositivo)
            .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
        let placa = placa_de(&d.tipo)
            .ok_or_else(|| format!("'{dispositivo}' ({}) não roda firmware", d.tipo))?;
        let campo = |k: &str| comando.get(k).and_then(Value::as_str);
        let fw = ler_firmware(
            placa.familia,
            campo("caminho"),
            campo("base64"),
            campo("bootloader"),
            campo("particoes"),
            campo("nome"),
        )?;
        let mac = d.rede.mac.as_deref().and_then(ler_mac);
        let mut mcu = criar_mcu_com_mac(placa, mac)?;
        carregar(mcu.as_mut(), &fw)?;
        Ok(mcu)
    }
}

/// O que um comando devolve no ensaio (mesmo formato do MCP: mensagem + dados).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Saida {
    pub mensagem: String,
    pub dados: Value,
}

fn saida(mensagem: impl Into<String>, dados: Value) -> Result<Saida, String> {
    Ok(Saida {
        mensagem: mensagem.into(),
        dados,
    })
}

struct Viva {
    b: Bancada,
    /// Instante global em que o chip nasceu (o relógio da bancada começa em zero).
    inicio_ns: u64,
    parado: bool,
}

/// Campos do estado de uma peça que contam como "mudou o que se vê" (sem correntes e
/// tensões, que mudam a cada passo do solver).
const CAMPOS_VISIVEIS: [&str; 8] = [
    "aceso",
    "ligado",
    "tocando",
    "angulo",
    "texto",
    "cores",
    "fechado",
    "frequencia",
];

fn visivel(estado: &Value) -> Value {
    let mut o = Map::new();
    if let Value::Object(m) = estado {
        for k in CAMPOS_VISIVEIS {
            if let Some(v) = m.get(k) {
                o.insert(k.to_string(), v.clone());
            }
        }
    }
    Value::Object(o)
}

fn nivel_de(v: &Value) -> Option<u8> {
    v.as_u64().map(|n| u8::from(n != 0))
}

/// Lê `nivel` do `pino_definir`: `Some(Some(b))` força, `Some(None)` solta.
fn ler_nivel(v: &Value) -> Result<Option<bool>, String> {
    match v {
        Value::Bool(b) => Ok(Some(*b)),
        Value::Number(n) => match n.as_f64() {
            Some(0.0) => Ok(Some(false)),
            Some(1.0) => Ok(Some(true)),
            _ => Err(format!("nivel {v} inválido: use 0 ou 1")),
        },
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "1" | "alto" | "high" | "true" => Ok(Some(true)),
            "0" | "baixo" | "low" | "false" => Ok(Some(false)),
            "solto" | "flutuante" | "z" | "null" => Ok(None),
            _ => Err(format!("nivel '{s}' inválido: use 1, 0 ou solto")),
        },
        Value::Null => Ok(None),
        _ => Err(format!("nivel {v} inválido: use 1, 0 ou solto")),
    }
}

/// Laboratório + chips num relógio emulado único, gravando tudo.
pub struct Ensaio<F: Fabrica> {
    lab: Laboratorio,
    historico: Vec<Laboratorio>,
    fabrica: F,
    vivas: BTreeMap<String, Viva>,
    agora: u64,
    grav: Gravacao,
    ultimo: BTreeMap<String, Value>,
    pendente_utf8: BTreeMap<String, Vec<u8>>,
    serial: BTreeMap<String, String>,
}

impl<F: Fabrica> Ensaio<F> {
    /// Ensaio com observação a cada 1 ms emulado.
    pub fn novo(lab: Laboratorio, fabrica: F) -> Self {
        Self::com_passo(lab, fabrica, PASSO_PADRAO_NS)
    }

    /// Ensaio com outro passo de observação (em ns emulados). Passo menor = eventos mais finos
    /// e mais custo.
    pub fn com_passo(lab: Laboratorio, fabrica: F, passo_ns: u64) -> Self {
        Ensaio {
            grav: Gravacao::nova(lab.clone(), passo_ns),
            lab,
            historico: vec![],
            fabrica,
            vivas: BTreeMap::new(),
            agora: 0,
            ultimo: BTreeMap::new(),
            pendente_utf8: BTreeMap::new(),
            serial: BTreeMap::new(),
        }
    }

    pub fn agora(&self) -> Instante {
        Instante(self.agora)
    }

    pub fn laboratorio(&self) -> &Laboratorio {
        &self.lab
    }

    pub fn gravacao(&self) -> &Gravacao {
        &self.grav
    }

    pub fn eventos(&self) -> &[Evento] {
        &self.grav.eventos
    }

    /// Serial completa de um dispositivo desde o começo do ensaio.
    pub fn serial(&self, dispositivo: &str) -> &str {
        self.serial.get(dispositivo).map_or("", String::as_str)
    }

    /// Observa um pino a cada passo mesmo sem fio na bancada (pinos com fio já são
    /// observados). Chame antes de começar; fica gravado para a reprodução.
    pub fn observar_pino(&mut self, dispositivo: &str, pino: &str) {
        let nome = self
            .lab
            .dispositivo(dispositivo)
            .and_then(|d| placa_de(&d.tipo))
            .and_then(|p| p.normalizar(pino))
            .map_or_else(|| pino.to_string(), str::to_string);
        let o = PinoObservado {
            dispositivo: dispositivo.to_string(),
            pino: nome,
        };
        if !self.grav.observar.contains(&o) {
            self.grav.observar.push(o);
        }
    }

    /// Anda o relógio emulado por `segundos`.
    pub fn avancar(&mut self, segundos: f64) {
        let alvo = self.agora + Instante::de_segundos(segundos.max(0.0)).ns();
        self.avancar_ate(Instante(alvo));
    }

    /// Anda o relógio emulado até `alvo`, observando a cada passo da grade.
    pub fn avancar_ate(&mut self, alvo: Instante) {
        let passo = self.grav.passo_ns;
        while self.agora < alvo.ns() {
            let grade = (self.agora / passo + 1) * passo;
            let fim = grade.min(alvo.ns());
            let mut paradas = vec![];
            for (id, v) in self.vivas.iter_mut() {
                if v.parado {
                    continue;
                }
                let local = Instante(fim.saturating_sub(v.inicio_ns));
                if let Estado::Parado(motivo) = v.b.avancar_ate(local) {
                    v.parado = true;
                    paradas.push((id.clone(), motivo));
                }
            }
            self.agora = fim;
            for (dispositivo, motivo) in paradas {
                self.grav.registrar_evento(Evento::Parou {
                    t_ns: fim,
                    dispositivo,
                    motivo,
                });
            }
            self.observar();
        }
    }

    /// Aplica um comando (JSON `{"acao": ...}`) no instante atual e grava a entrada e a
    /// resposta.
    pub fn comando(&mut self, comando: Value) -> Result<Saida, String> {
        let t = self.agora;
        self.grav.registrar_comando(t, comando.clone());
        let r = self.aplicar_comando(&comando);
        let acao = comando
            .get("acao")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let (ok, mensagem) = match &r {
            Ok(s) => (true, s.mensagem.clone()),
            Err(e) => (false, e.clone()),
        };
        self.grav.registrar_evento(Evento::Resposta {
            t_ns: self.agora,
            acao,
            ok,
            mensagem,
        });
        self.observar();
        r
    }

    /// Anda até `t` e aplica o comando lá.
    pub fn comando_em(&mut self, t: Instante, comando: Value) -> Result<Saida, String> {
        self.avancar_ate(t);
        self.comando(comando)
    }

    /// Estado no instante atual: laboratório, estado de cada bancada e serial completa.
    pub fn estado(&mut self) -> Value {
        let bancadas: Map<String, Value> = self
            .vivas
            .iter_mut()
            .map(|(id, v)| (id.clone(), v.b.estado()))
            .collect();
        json!({
            "t_ns": self.agora,
            "laboratorio": self.lab,
            "bancadas": bancadas,
            "serial": self.serial,
        })
    }

    /// Fecha o ensaio e devolve a gravação completa (com o estado final).
    pub fn terminar(mut self) -> Gravacao {
        let estado = self.estado();
        let mut g = self.grav;
        g.fim_ns = self.agora;
        g.laboratorio_final = Some(self.lab);
        g.estado_final = estado;
        g
    }

    // ------------------------------------------------------------------ observação

    fn mudou(&mut self, chave: String, valor: Value) -> bool {
        if self.ultimo.get(&chave) == Some(&valor) {
            return false;
        }
        self.ultimo.insert(chave, valor);
        true
    }

    fn observar(&mut self) {
        let t = self.agora;
        let ids: Vec<String> = self.vivas.keys().cloned().collect();
        for id in ids {
            let (bytes, estado, extras) = {
                let v = self.vivas.get_mut(&id).expect("bancada existe");
                let bytes = v.b.serial_novo();
                let estado = v.b.estado();
                let mut extras = vec![];
                for o in self.grav.observar.iter().filter(|o| o.dispositivo == id) {
                    if estado["pinos"].get(&o.pino).is_none() {
                        let nivel =
                            v.b.pino_ler(&o.pino)
                                .ok()
                                .and_then(|x| nivel_de(&x["nivel"]));
                        extras.push((o.pino.clone(), nivel));
                    }
                }
                (bytes, estado, extras)
            };
            self.observar_serial(&id, t, bytes);
            if let Some(pinos) = estado["pinos"].as_object() {
                for (pino, info) in pinos {
                    let nivel = nivel_de(&info["nivel"]);
                    self.anotar_pino(&id, pino, nivel, t);
                }
            }
            for (pino, nivel) in extras {
                self.anotar_pino(&id, &pino, nivel, t);
            }
            if let Some(pecas) = estado["pecas"].as_object() {
                for (peca, st) in pecas {
                    let vis = visivel(st);
                    if self.mudou(format!("peca\u{1f}{id}\u{1f}{peca}"), vis.clone()) {
                        self.grav.registrar_evento(Evento::Peca {
                            t_ns: t,
                            dispositivo: id.clone(),
                            peca: peca.clone(),
                            estado: vis,
                        });
                    }
                }
            }
        }
    }

    fn anotar_pino(&mut self, id: &str, pino: &str, nivel: Option<u8>, t: u64) {
        if self.mudou(format!("pino\u{1f}{id}\u{1f}{pino}"), json!(nivel)) {
            self.grav.registrar_evento(Evento::Pino {
                t_ns: t,
                dispositivo: id.to_string(),
                pino: pino.to_string(),
                nivel,
            });
        }
    }

    /// Junta os bytes da serial e só solta texto UTF-8 completo (um "á" pode chegar em dois
    /// passos).
    fn observar_serial(&mut self, id: &str, t: u64, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        let buf = self.pendente_utf8.entry(id.to_string()).or_default();
        buf.extend(bytes);
        let mut texto = String::new();
        loop {
            match std::str::from_utf8(buf) {
                Ok(s) => {
                    texto.push_str(s);
                    buf.clear();
                    break;
                }
                Err(e) => {
                    let ok = e.valid_up_to();
                    texto.push_str(std::str::from_utf8(&buf[..ok]).expect("prefixo válido"));
                    match e.error_len() {
                        // byte inválido: vira U+FFFD e segue
                        Some(n) => {
                            texto.push('\u{fffd}');
                            buf.drain(..ok + n);
                        }
                        // sequência incompleta no fim: espera o resto
                        None => {
                            buf.drain(..ok);
                            break;
                        }
                    }
                }
            }
        }
        if texto.is_empty() {
            return;
        }
        self.serial
            .entry(id.to_string())
            .or_default()
            .push_str(&texto);
        self.grav.registrar_evento(Evento::Serial {
            t_ns: t,
            dispositivo: id.to_string(),
            texto,
        });
    }

    // ------------------------------------------------------------------ comandos

    /// O dispositivo do laboratório que roda firmware: o pedido ou o único com bancada.
    fn dispositivo_do_lab(&self, pedido: Option<&str>) -> Result<String, String> {
        if let Some(d) = pedido {
            return Ok(d.to_string());
        }
        let com_placa: Vec<&str> = self
            .lab
            .dispositivos
            .iter()
            .filter(|d| placa_de(&d.tipo).is_some())
            .map(|d| d.id.as_str())
            .collect();
        match com_placa.as_slice() {
            [um] => Ok(um.to_string()),
            [] => Err("não há microcontrolador no laboratório".into()),
            varios => Err(format!(
                "há vários microcontroladores ({}): informe 'dispositivo'",
                varios.join(", ")
            )),
        }
    }

    fn viva(&mut self, pedido: Option<&str>) -> Result<(String, &mut Viva), String> {
        let id = match pedido {
            Some(d) => d.to_string(),
            None => match self.vivas.len() {
                1 => self.vivas.keys().next().expect("um item").clone(),
                0 => {
                    return Err("nenhum firmware carregado: use firmware_carregar".into());
                }
                _ => {
                    let ids: Vec<&str> = self.vivas.keys().map(String::as_str).collect();
                    return Err(format!(
                        "há vários dispositivos em execução ({}): informe 'dispositivo'",
                        ids.join(", ")
                    ));
                }
            },
        };
        match self.vivas.get_mut(&id) {
            Some(v) => Ok((id, v)),
            None => Err(format!(
                "'{id}' não tem firmware carregado: use firmware_carregar"
            )),
        }
    }

    fn dispositivo_da_peca(&self, peca: &str) -> Result<String, String> {
        self.lab
            .peca(peca)
            .map(|p| p.dispositivo.clone())
            .ok_or_else(|| format!("peça '{peca}' não existe"))
    }

    /// O laboratório mudou: some a bancada de quem saiu, as outras refazem a netlist.
    fn laboratorio_mudou(&mut self) {
        let lab = &self.lab;
        self.vivas.retain(|id, _| {
            lab.dispositivo(id)
                .is_some_and(|d| placa_de(&d.tipo).is_some())
        });
        for v in self.vivas.values_mut() {
            v.b.atualizar(&self.lab);
        }
    }

    fn aplicar_comando(&mut self, v: &Value) -> Result<Saida, String> {
        let cmd: Comando =
            serde_json::from_value(v.clone()).map_err(|e| format!("comando inválido: {e}"))?;
        let nome = cmd.nome();
        match cmd {
            Comando::Desfazer => {
                let antes = self.historico.pop().ok_or("nada para desfazer")?;
                self.lab = antes;
                self.laboratorio_mudou();
                saida("desfeito", Value::Null)
            }
            Comando::LaboratorioSalvar { .. }
            | Comando::LaboratorioAbrir { .. }
            | Comando::LaboratorioImportar { .. }
            | Comando::LaboratorioExportar { .. } => Err(format!(
                "'{nome}' mexe em arquivo e não entra na sessão gravada"
            )),
            Comando::Compilar { .. } => Err(
                "compilar não roda dentro da sessão gravada: grave o firmware_carregar com o \
                 binário já compilado"
                    .into(),
            ),
            Comando::FirmwareCarregar { dispositivo, .. } => {
                let d = self.dispositivo_do_lab(dispositivo.as_deref())?;
                let mcu = self.fabrica.criar(&self.lab, &d, v)?;
                let chip = mcu.info().chip;
                let b = Bancada::nova(mcu, &self.lab, &d)?;
                self.vivas.insert(
                    d.clone(),
                    Viva {
                        b,
                        inicio_ns: self.agora,
                        parado: false,
                    },
                );
                saida(
                    format!("firmware carregado em {d} ({chip})"),
                    json!({ "dispositivo": d, "chip": chip }),
                )
            }
            Comando::Executar { por_segundos, .. } => {
                if let Some(s) = por_segundos {
                    self.avancar(s);
                }
                saida("executando", json!({ "t_ns": self.agora }))
            }
            Comando::Pausar { .. } => saida("pausado", json!({ "t_ns": self.agora })),
            Comando::Reiniciar { dispositivo } => {
                let (id, viva) = self.viva(dispositivo.as_deref())?;
                viva.b.reiniciar();
                viva.parado = false;
                saida(format!("{id} reiniciado"), Value::Null)
            }
            Comando::SerialLer { dispositivo, .. } => {
                let (id, _) = self.viva(dispositivo.as_deref())?;
                let texto = self.serial(&id).to_string();
                saida(format!("{id}: serial"), json!({ "texto": texto }))
            }
            Comando::SerialEscrever {
                dispositivo,
                texto,
                porta,
            } => {
                let (id, viva) = self.viva(dispositivo.as_deref())?;
                viva.b
                    .serial_escrever(porta.unwrap_or(0), texto.as_bytes())?;
                saida(
                    format!("{id}: {} byte(s) na serial", texto.len()),
                    Value::Null,
                )
            }
            Comando::SerialEsperar {
                dispositivo,
                texto,
                timeout,
                ..
            } => {
                let (id, _) = self.viva(dispositivo.as_deref())?;
                let limite = self.agora + Instante::de_segundos(timeout.unwrap_or(10.0)).ns();
                loop {
                    if self.serial(&id).contains(&texto) {
                        return saida(format!("{id}: '{texto}' apareceu"), Value::Null);
                    }
                    if self.agora >= limite {
                        return Err(format!("{id}: '{texto}' não apareceu na serial a tempo"));
                    }
                    let passo = self.grav.passo_ns;
                    self.avancar_ate(Instante((self.agora + passo).min(limite)));
                }
            }
            Comando::PinoLer { dispositivo, pino } => {
                let (id, viva) = self.viva(dispositivo.as_deref())?;
                let dados = viva.b.pino_ler(&pino)?;
                saida(format!("{id}: {pino}"), dados)
            }
            Comando::PinoDefinir {
                dispositivo,
                pino,
                nivel,
                milivolts,
            } => {
                let nivel = nivel.as_ref().map(ler_nivel).transpose()?;
                let (id, viva) = self.viva(dispositivo.as_deref())?;
                let m = viva.b.pino_definir(&pino, nivel, milivolts)?;
                saida(format!("{id}: {m}"), Value::Null)
            }
            Comando::PecaAjustar {
                peca,
                propriedade,
                valor,
            } => {
                let d = self.dispositivo_da_peca(&peca)?;
                let (_, viva) = self.viva(Some(&d))?;
                let m = viva.b.peca_ajustar(&peca, &propriedade, &valor)?;
                saida(m, Value::Null)
            }
            Comando::TelaCapturar {
                peca,
                dispositivo,
                formato,
            } => {
                let d = match (&peca, dispositivo) {
                    (Some(p), _) => Some(self.dispositivo_da_peca(p)?),
                    (None, d) => d,
                };
                let (id, viva) = self.viva(d.as_deref())?;
                let dados = viva
                    .b
                    .tela(peca.as_deref(), formato.as_deref().unwrap_or("texto"))?;
                saida(format!("{id}: tela"), dados)
            }
            Comando::ExecucaoEstado { dispositivo } => {
                let (id, viva) = self.viva(dispositivo.as_deref())?;
                let dados = viva.b.estado();
                saida(format!("{id}: estado"), dados)
            }
            outro => {
                let antes = self.lab.clone();
                let r = aplicar(&mut self.lab, outro)?;
                if r.mudou {
                    self.historico.push(antes);
                    self.laboratorio_mudou();
                }
                saida(r.mensagem, r.dados)
            }
        }
    }
}
