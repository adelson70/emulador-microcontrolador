//! A rede do laboratório ligada à execução: uma `rede::Rede` por roteador do Mapa, com os
//! dispositivos que pegaram IP dele (ESP32 emulados, broker MQTT, servidor HTTP, PC virtual,
//! celular), o modo Simulação e o registro de eventos com o nome de cada dispositivo.
//!
//! Cada sessão de execução de um ESP32 chama [`RedeLaboratorio::trocar`] depois de cada fatia de
//! tempo emulado: os quadros Ethernet do firmware entram na rede, a rede anda até o instante do
//! chip e os quadros para ele voltam. Sem sessão rodando, [`RedeLaboratorio::tique`] (chamado pelo
//! servidor) faz a rede andar no relógio do PC, para os dispositivos virtuais e as portas
//! publicadas continuarem respondendo.
//!
//! Limites (docs/12): uma rede por roteador, sem rota entre roteadores; o tempo da rede é o maior
//! instante já visto (dispositivos em ritmos diferentes não esperam uns pelos outros).

use crate::mcu::McuLigado;
use laboratorio::catalogo::{placa_de, tipo_dispositivo};
use laboratorio::modelo::ModoRede;
use laboratorio::Laboratorio;
use rede::http::ServidorHttp;
use rede::quadro::{mac_texto, Mac};
use rede::{
    Alcance, ConfigRede, EventoPacote, EventoSimulacao, IdPublicacao, Modo, Porta, Protocolo, Rede,
    TipoPorta,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Instant;

/// Quantos eventos o registro do laboratório guarda.
const LIMITE_EVENTOS: usize = 20_000;
/// Sem troca de sessão há mais que isso, o relógio do PC move a rede (`tique`).
const SEM_SESSAO_MS: u128 = 50;

/// SSID e senha do AP virtual de um roteador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigWifi {
    pub ssid: String,
    /// Vazia = rede aberta; senão WPA2-PSK (8 a 63 caracteres).
    pub senha: String,
}

impl Default for ConfigWifi {
    fn default() -> Self {
        ConfigWifi {
            ssid: "laboratorio".into(),
            senha: String::new(),
        }
    }
}

impl ConfigWifi {
    /// Configuração no formato do esp32sim (`ssid=..,psk=..`).
    pub fn texto_esp32sim(&self) -> String {
        if self.senha.is_empty() {
            format!("ssid={}", self.ssid)
        } else {
            format!("ssid={},psk={}", self.ssid, self.senha)
        }
    }
}

/// Protocolo de transporte de uma porta publicada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transporte {
    Tcp,
    Udp,
}

impl Transporte {
    pub fn texto(self) -> &'static str {
        match self {
            Transporte::Tcp => "tcp",
            Transporte::Udp => "udp",
        }
    }
}

#[derive(Clone, Debug)]
struct Publicacao {
    dispositivo: String,
    porta: u16,
    porta_pc: u16,
    transporte: Transporte,
    alcance: Alcance,
    /// MAC do dispositivo quando o dono publicou: outro dispositivo com o mesmo id (de outro
    /// laboratório ou recriado) não herda a publicação.
    mac: Mac,
    /// `None` enquanto o dispositivo não está numa rede (é refeita quando ele volta).
    id: Option<(String, IdPublicacao)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Membro {
    roteador: String,
    tipo: String,
    mac: Mac,
    ip: Ipv4Addr,
    modo: ModoRede,
    /// ESP32 (troca quadros pela sessão de execução).
    esp32: bool,
}

struct RedeRoteador {
    rede: Rede,
    /// Membros com que a rede foi montada (mudou = rede refeita).
    membros: Vec<(String, Membro)>,
    portas: BTreeMap<String, Porta>,
    /// Última troca feita por uma sessão (tempo do PC).
    ultima_troca: Instant,
    /// Último avanço pelo relógio do PC.
    ultimo_tique: Instant,
}

/// Um evento de pacote com número e com os dispositivos do Mapa.
#[derive(Clone, Debug)]
struct EventoLab {
    id: u64,
    roteador: String,
    de: Option<String>,
    para: Option<String>,
    evento: EventoPacote,
}

#[derive(Default)]
struct Interno {
    redes: BTreeMap<String, RedeRoteador>,
    membros: BTreeMap<String, Membro>,
    /// MAC (texto) → dispositivo do Mapa (inclui o MAC do roteador).
    nomes: BTreeMap<String, String>,
    wifi: BTreeMap<String, ConfigWifi>,
    publicacoes: Vec<Publicacao>,
    eventos: VecDeque<EventoLab>,
    seq: u64,
    descartados: u64,
    simulacao: bool,
    filtro: Option<Vec<Protocolo>>,
    /// Portas do PC que nenhum roteador alcança (a API do app: o firmware não comanda o
    /// emulador). Ver docs/seguranca/auditoria-03-12-2026.md, EMU-SA-01.
    portas_pc_bloqueadas: Vec<u16>,
    /// Quadros de todas as redes para o `.pcap` (`rede_captura`).
    captura: rede::pcap::Captura,
    captura_ligada: bool,
}

/// Quanto a captura guarda no máximo (todas as redes juntas); passando, os mais antigos saem.
pub const LIMITE_CAPTURA: usize = 32 * 1024 * 1024;

/// A rede de todo o laboratório. Compartilhada (`Arc`) entre o servidor e as sessões.
#[derive(Default)]
pub struct RedeLaboratorio {
    interno: Mutex<Interno>,
}

/// `aa:bb:cc:dd:ee:ff` → bytes.
pub fn ler_mac(texto: &str) -> Option<Mac> {
    let partes: Vec<u8> = texto
        .split([':', '-'])
        .map(|p| u8::from_str_radix(p, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    partes.try_into().ok()
}

fn base_da_sub_rede(sub: &str) -> Option<[u8; 3]> {
    let v: Vec<u8> = sub
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<Vec<u8>>>()?;
    v.try_into().ok()
}

fn modo_rede(m: ModoRede) -> Modo {
    match m {
        ModoRede::Isolada => Modo::Isolada,
        ModoRede::Publicada => Modo::Publicada,
        // A ponte com a placa real não está ligada aqui (feature `ponte`, docs/12): vira NAT.
        ModoRede::Nat | ModoRede::Ponte => Modo::Nat,
    }
}

fn nome_modo(m: Modo) -> &'static str {
    match m {
        Modo::Isolada => "isolada",
        Modo::Nat => "nat",
        Modo::Publicada => "publicada",
    }
}

/// Página do servidor HTTP virtual.
fn pagina_servidor(id: &str, nome: &str) -> String {
    // o id vem do laboratório (pode ser de outra pessoa): texto, não HTML
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let (id, nome) = (esc(id), esc(nome));
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>{nome}</title>\
         <h1>{nome}</h1><p>Servidor HTTP virtual do laboratório ({id}).</p>"
    )
}

fn evento_json(e: &EventoLab) -> Value {
    let mut v = serde_json::to_value(&e.evento).unwrap_or_else(|_| json!({}));
    v["id"] = json!(e.id);
    v["roteador"] = json!(e.roteador);
    v["de"] = json!(e.de);
    v["para"] = json!(e.para);
    v["protocolo_nome"] = json!(e.evento.protocolo.nome());
    v
}

impl Interno {
    fn nome_de(&self, mac: &str) -> Option<String> {
        if mac == "ff:ff:ff:ff:ff:ff" {
            return Some("todos".into());
        }
        self.nomes.get(mac).cloned()
    }

    fn sim_json(&self, roteador: &str, e: &EventoSimulacao) -> Value {
        let mut v = serde_json::to_value(e).unwrap_or_else(|_| json!({}));
        v["roteador"] = json!(roteador);
        v["de"] = json!(self.nome_de(&e.evento.mac_origem));
        v["para"] = json!(self.nome_de(&e.evento.mac_destino));
        v["protocolo_nome"] = json!(e.evento.protocolo.nome());
        v
    }

    /// Passa os eventos novos de cada rede para o registro do laboratório.
    fn coletar(&mut self) {
        if self.captura_ligada {
            for r in self.redes.values_mut() {
                for (t, q) in r.rede.retirar_captura() {
                    self.captura.anotar(t, &q);
                }
            }
        }
        let mut novos = Vec::new();
        for (id, r) in self.redes.iter_mut() {
            for ev in r.rede.retirar_eventos() {
                novos.push((id.clone(), ev));
            }
        }
        for (roteador, evento) in novos {
            self.seq += 1;
            let e = EventoLab {
                id: self.seq,
                de: self.nome_de(&evento.mac_origem),
                para: self.nome_de(&evento.mac_destino),
                roteador,
                evento,
            };
            if self.eventos.len() == LIMITE_EVENTOS {
                self.eventos.pop_front();
                self.descartados += 1;
            }
            self.eventos.push_back(e);
        }
    }

    fn montar_rede(&self, roteador: &str, sub: &str, membros: &[(String, Membro)]) -> RedeRoteador {
        let base = base_da_sub_rede(sub).unwrap_or([10, 0, 2]);
        let wifi = self.wifi.get(roteador).cloned().unwrap_or_default();
        let mut cfg = ConfigRede::padrao(Modo::Nat);
        cfg.portas_pc_bloqueadas = self.portas_pc_bloqueadas.clone();
        cfg.base = base;
        cfg.mac_roteador = [0x02, 0x53, 0x49, 0x4d, 0x00, base[2]];
        cfg.ssid = wifi.ssid;
        let mut rede = Rede::nova(cfg);
        if self.captura_ligada {
            rede.capturar(Some(LIMITE_CAPTURA));
        }
        let mut portas = BTreeMap::new();
        for (id, m) in membros {
            match m.tipo.as_str() {
                "broker-mqtt" => {
                    let s = rede.adicionar_broker_mqtt(id, m.mac, m.ip);
                    portas.insert(id.clone(), rede.porta_do_servidor(s));
                }
                "servidor-http" => {
                    let pagina = pagina_servidor(id, id);
                    let http = ServidorHttp::novo().rota(
                        "/",
                        "text/html; charset=utf-8",
                        pagina.as_bytes(),
                    );
                    let s = rede.adicionar_servidor_http(id, m.mac, m.ip, http);
                    portas.insert(id.clone(), rede.porta_do_servidor(s));
                }
                "pc-virtual" | "celular" => {
                    rede.reservar_ip(m.mac, m.ip);
                    let e = rede.adicionar_estacao(id, m.mac, TipoPorta::Wifi);
                    portas.insert(id.clone(), rede.porta_da_estacao(e));
                    rede.registrar_nome(id, m.ip);
                }
                _ => {
                    rede.reservar_ip(m.mac, m.ip);
                    rede.registrar_nome(id, m.ip);
                    portas.insert(id.clone(), rede.conectar(m.mac, TipoPorta::Wifi));
                }
            }
        }
        if self.simulacao {
            rede.simulacao_ligar(self.filtro.clone());
        }
        RedeRoteador {
            rede,
            membros: membros.to_vec(),
            portas,
            ultima_troca: Instant::now() - std::time::Duration::from_secs(1),
            ultimo_tique: Instant::now(),
        }
    }

    /// (Re)abre as publicações do dispositivo na rede em que ele está agora.
    fn aplicar_publicacoes(&mut self) {
        let mut pubs = std::mem::take(&mut self.publicacoes);
        // Publicar é consentimento do dono para aquele dispositivo: MAC diferente é outro.
        pubs.retain(|p| {
            self.membros
                .get(&p.dispositivo)
                .is_none_or(|m| m.mac == p.mac)
        });
        for p in pubs.iter_mut() {
            let Some(m) = self.membros.get(&p.dispositivo).cloned() else {
                p.id = None;
                continue;
            };
            if p.id.as_ref().is_some_and(|(r, _)| *r == m.roteador) {
                continue;
            }
            let Some(r) = self.redes.get_mut(&m.roteador) else {
                continue;
            };
            let res = match p.transporte {
                Transporte::Tcp => r.rede.publicar_tcp(m.mac, p.porta, p.porta_pc, p.alcance),
                Transporte::Udp => r.rede.publicar_udp(m.mac, p.porta, p.porta_pc, p.alcance),
            };
            p.id = res.ok().map(|(id, porta)| {
                p.porta_pc = porta;
                (m.roteador.clone(), id)
            });
        }
        self.publicacoes = pubs;
    }
}

impl RedeLaboratorio {
    pub fn nova() -> Self {
        Self::default()
    }

    /// Nenhum dispositivo alcança esta porta do PC pelo roteador (`10.0.N.2:porta`). O servidor
    /// bloqueia a porta da própria API: sem isso o firmware mandaria comandos ao emulador
    /// (gravar arquivos no PC, por exemplo).
    pub fn bloquear_porta_do_pc(&self, porta: u16) {
        let mut i = self.interno.lock().unwrap();
        if !i.portas_pc_bloqueadas.contains(&porta) {
            i.portas_pc_bloqueadas.push(porta);
        }
        for r in i.redes.values_mut() {
            r.rede.bloquear_porta_pc(porta);
        }
    }

    /// Portas do PC bloqueadas para os dispositivos.
    pub fn portas_pc_bloqueadas(&self) -> Vec<u16> {
        self.interno.lock().unwrap().portas_pc_bloqueadas.clone()
    }

    /// Refaz as redes a partir do Mapa. Uma rede só é recriada se os membros dela mudaram (o
    /// ESP32 rodando pede IP de novo); mudança só de modo é aplicada sem recriar.
    pub fn atualizar(&self, lab: &Laboratorio) {
        let mut i = self.interno.lock().unwrap();
        // roteadores e membros
        let roteadores: Vec<(String, String, ModoRede)> = lab
            .dispositivos
            .iter()
            .filter(|d| d.tipo == "roteador-wifi")
            .filter_map(|d| {
                d.rede
                    .sub_rede
                    .clone()
                    .map(|s| (d.id.clone(), s, d.rede.modo))
            })
            .collect();
        let mut membros: BTreeMap<String, Membro> = BTreeMap::new();
        for d in &lab.dispositivos {
            let recebe = tipo_dispositivo(&d.tipo).is_some_and(|t| t.recebe_ip);
            if !recebe {
                continue;
            }
            let (Some(ip), Some(mac)) = (
                d.rede
                    .ip
                    .as_deref()
                    .and_then(|s| s.parse::<Ipv4Addr>().ok()),
                d.rede.mac.as_deref().and_then(ler_mac),
            ) else {
                continue;
            };
            let o = ip.octets();
            let sub = format!("{}.{}.{}", o[0], o[1], o[2]);
            let Some((rid, _, _)) = roteadores.iter().find(|(_, s, _)| *s == sub) else {
                continue;
            };
            membros.insert(
                d.id.clone(),
                Membro {
                    roteador: rid.clone(),
                    tipo: d.tipo.clone(),
                    mac,
                    ip,
                    modo: d.rede.modo,
                    esp32: placa_de(&d.tipo).is_some() && d.tipo.starts_with("esp32"),
                },
            );
        }
        // Wi-Fi de cada roteador vem do laboratório (`rede_wifi` é um comando do laboratório:
        // desfaz e vai para o arquivo).
        for d in lab
            .dispositivos
            .iter()
            .filter(|d| d.tipo == "roteador-wifi")
        {
            let cfg = d
                .rede
                .wifi
                .as_ref()
                .map(|w| ConfigWifi {
                    ssid: w.ssid.clone(),
                    senha: w.senha.clone(),
                })
                .unwrap_or_default();
            if i.wifi.get(&d.id) != Some(&cfg) {
                if let Some(r) = i.redes.get_mut(&d.id) {
                    r.rede.config.ssid = cfg.ssid.clone();
                }
                i.wifi.insert(d.id.clone(), cfg);
            }
        }
        // redes que sumiram
        let vivos: Vec<&String> = roteadores.iter().map(|(r, _, _)| r).collect();
        i.redes.retain(|id, _| vivos.contains(&id));
        // cada roteador
        for (rid, sub, modo_r) in &roteadores {
            let deste: Vec<(String, Membro)> = membros
                .iter()
                .filter(|(_, m)| m.roteador == *rid)
                .map(|(k, m)| (k.clone(), m.clone()))
                .collect();
            let refazer = match i.redes.get(rid) {
                Some(r) => r.membros != deste,
                None => true,
            };
            if refazer {
                let nova = i.montar_rede(rid, sub, &deste);
                i.redes.insert(rid.clone(), nova);
                for p in i.publicacoes.iter_mut() {
                    if p.id.as_ref().is_some_and(|(r, _)| r == rid) {
                        p.id = None;
                    }
                }
            }
            let mut modo = modo_rede(*modo_r);
            if modo != Modo::Isolada && deste.iter().any(|(_, m)| m.modo == ModoRede::Publicada) {
                modo = Modo::Publicada;
            }
            if let Some(r) = i.redes.get_mut(rid) {
                if r.rede.modo() != modo {
                    r.rede.definir_modo(modo);
                }
            }
            // Fora do modo Publicada a porta da LAN fecha (definir_modo) e não volta sozinha.
            if modo != Modo::Publicada {
                i.publicacoes.retain(|p| {
                    p.alcance != Alcance::Lan || !deste.iter().any(|(id, _)| *id == p.dispositivo)
                });
            }
        }
        // nomes para os eventos
        let mut nomes = BTreeMap::new();
        for (id, m) in &membros {
            nomes.insert(mac_texto(&m.mac), id.clone());
        }
        for (rid, r) in &i.redes {
            nomes.insert(mac_texto(&r.rede.mac_roteador()), rid.clone());
        }
        i.nomes = nomes;
        i.membros = membros;
        i.aplicar_publicacoes();
        // Falhas de rede por dispositivo (sem refazer a rede: muda só a porta).
        let falhas: BTreeMap<&str, (rede::Falha, bool)> = lab
            .dispositivos
            .iter()
            .filter_map(|d| {
                let f = d.rede.falha?;
                Some((
                    d.id.as_str(),
                    (
                        rede::Falha {
                            perda: f.perda_pct.clamp(0.0, 100.0) / 100.0,
                            atraso_us: (f.latencia_ms.clamp(0.0, 10_000.0) * 1000.0) as u64,
                            variacao_us: (f.variacao_ms.clamp(0.0, 10_000.0) * 1000.0) as u64,
                        },
                        f.desligada,
                    ),
                ))
            })
            .collect();
        for r in i.redes.values_mut() {
            for (disp, porta) in &r.portas {
                let f = falhas.get(disp.as_str());
                r.rede.definir_falha(*porta, f.map(|(x, _)| *x));
                let caida = f.is_some_and(|(_, d)| *d);
                if r.rede.porta_ligada(*porta) == caida {
                    r.rede.ligar_porta(*porta, !caida);
                }
            }
        }
    }

    pub fn wifi_de(&self, roteador: &str) -> ConfigWifi {
        let i = self.interno.lock().unwrap();
        i.wifi.get(roteador).cloned().unwrap_or_default()
    }

    /// Roteadores conhecidos.
    pub fn roteadores(&self) -> Vec<String> {
        self.interno.lock().unwrap().redes.keys().cloned().collect()
    }

    /// Configuração do AP virtual para o ESP32 `disp` (formato do esp32sim), se ele está numa
    /// rede. `None` = sem roteador: o firmware não acha AP nenhum.
    pub fn config_wifi(&self, disp: &str) -> Option<String> {
        let i = self.interno.lock().unwrap();
        let m = i.membros.get(disp).filter(|m| m.esp32)?;
        Some(
            i.wifi
                .get(&m.roteador)
                .cloned()
                .unwrap_or_default()
                .texto_esp32sim(),
        )
    }

    /// Troca os quadros de `disp` com a rede e a faz andar até `agora_us`. Devolve `false` se o
    /// dispositivo não está em rede nenhuma (os quadros dele são descartados).
    pub fn trocar(&self, disp: &str, mcu: &mut dyn McuLigado, agora_us: u64) -> bool {
        let saindo = mcu.rede_quadros_enviados();
        let mut i = self.interno.lock().unwrap();
        let Some(rid) = i.membros.get(disp).map(|m| m.roteador.clone()) else {
            return false;
        };
        let Some(r) = i.redes.get_mut(&rid) else {
            return false;
        };
        let Some(porta) = r.portas.get(disp).copied() else {
            return false;
        };
        for q in &saindo {
            r.rede.enviar(porta, q, agora_us);
        }
        r.rede.avancar(agora_us);
        while let Some(q) = r.rede.receber(porta) {
            if mcu.rede_receber_quadro(&q).is_err() {
                // fila do chip cheia: o quadro se perde, como no ar
            }
        }
        r.ultima_troca = Instant::now();
        i.coletar();
        true
    }

    /// Relógio do PC para as redes sem sessão rodando (dispositivos virtuais, portas
    /// publicadas, NAT). No modo Simulação o relógio fica parado.
    pub fn tique(&self) {
        let mut i = self.interno.lock().unwrap();
        if i.simulacao {
            for r in i.redes.values_mut() {
                r.ultimo_tique = Instant::now();
            }
            return;
        }
        for r in i.redes.values_mut() {
            let dt = r.ultimo_tique.elapsed();
            r.ultimo_tique = Instant::now();
            if r.ultima_troca.elapsed().as_millis() < SEM_SESSAO_MS {
                continue;
            }
            let agora = r.rede.agora_us() + dt.as_micros() as u64;
            r.rede.avancar(agora);
        }
        i.coletar();
    }

    /// Faz todas as redes andarem `dt_us` (usado pelo passo do modo Simulação e pelos testes).
    pub fn avancar_todas(&self, dt_us: u64) {
        let mut i = self.interno.lock().unwrap();
        for r in i.redes.values_mut() {
            let agora = r.rede.agora_us() + dt_us;
            r.rede.avancar(agora);
        }
        i.coletar();
    }

    /// Liga (começa do zero) ou desliga a captura dos quadros de todas as redes. Desligada, o
    /// que foi capturado continua guardado para exportar.
    pub fn captura_ligar(&self, ligar: bool) {
        let mut i = self.interno.lock().unwrap();
        i.coletar();
        if ligar {
            i.captura = rede::pcap::Captura::nova(LIMITE_CAPTURA);
        }
        i.captura_ligada = ligar;
        for r in i.redes.values_mut() {
            r.rede.capturar(ligar.then_some(LIMITE_CAPTURA));
        }
    }

    /// `{ligada, quadros, bytes, descartados}` da captura.
    pub fn captura_json(&self) -> Value {
        let mut i = self.interno.lock().unwrap();
        i.coletar();
        json!({
            "ligada": i.captura_ligada,
            "quadros": i.captura.len(),
            "bytes": i.captura.bytes(),
            "descartados": i.captura.descartados(),
        })
    }

    /// O `.pcap` do que foi capturado, em ordem de tempo (as redes são juntadas).
    pub fn captura_pcap(&self) -> Vec<u8> {
        let mut i = self.interno.lock().unwrap();
        i.coletar();
        let mut q: Vec<&(u64, Vec<u8>)> = i.captura.quadros().collect();
        q.sort_by_key(|(t, _)| *t);
        rede::pcap::pcap_de(q.into_iter().map(|(t, x)| (*t, x.as_slice())))
    }

    /// Acesso direto à `Rede` de um roteador (testes, PC virtual).
    pub fn com_rede<T>(&self, roteador: &str, f: impl FnOnce(&mut Rede) -> T) -> Option<T> {
        let mut i = self.interno.lock().unwrap();
        let r = i.redes.get_mut(roteador).map(|r| f(&mut r.rede));
        i.coletar();
        r
    }

    /// Roteador da rede em que `disp` está.
    pub fn roteador_de(&self, disp: &str) -> Option<String> {
        let i = self.interno.lock().unwrap();
        i.membros.get(disp).map(|m| m.roteador.clone())
    }

    // ------------------------------------------------------------ publicação

    /// Publica a porta `porta` do dispositivo no PC (`porta_pc` 0 = livre). `Alcance::Lan` só
    /// com o modo Publicada. Devolve a porta aberta.
    pub fn publicar(
        &self,
        disp: &str,
        porta: u16,
        porta_pc: u16,
        transporte: Transporte,
        alcance: Alcance,
    ) -> Result<u16, String> {
        let mut i = self.interno.lock().unwrap();
        let m =
            i.membros.get(disp).cloned().ok_or_else(|| {
                format!("'{disp}' não está em rede: ligue-o a um roteador no Mapa")
            })?;
        // Mesma porta já publicada: fecha antes.
        Self::fechar(&mut i, disp, porta, transporte);
        let r = i
            .redes
            .get_mut(&m.roteador)
            .ok_or("a rede do roteador não existe")?;
        let (id, aberta) = match transporte {
            Transporte::Tcp => r.rede.publicar_tcp(m.mac, porta, porta_pc, alcance),
            Transporte::Udp => r.rede.publicar_udp(m.mac, porta, porta_pc, alcance),
        }
        .map_err(|e| e.to_string())?;
        i.publicacoes.push(Publicacao {
            dispositivo: disp.to_string(),
            porta,
            porta_pc: aberta,
            transporte,
            alcance,
            mac: m.mac,
            id: Some((m.roteador.clone(), id)),
        });
        Ok(aberta)
    }

    fn fechar(i: &mut Interno, disp: &str, porta: u16, transporte: Transporte) -> bool {
        let mut fechou = false;
        let mut restantes = Vec::new();
        for p in std::mem::take(&mut i.publicacoes) {
            if p.dispositivo == disp && p.porta == porta && p.transporte == transporte {
                if let Some((rid, id)) = &p.id {
                    if let Some(r) = i.redes.get_mut(rid) {
                        r.rede.despublicar(*id);
                    }
                }
                fechou = true;
            } else {
                restantes.push(p);
            }
        }
        i.publicacoes = restantes;
        fechou
    }

    /// Fecha todas as publicações: o laboratório foi trocado (abrir/novo). O consentimento do
    /// dono valia para o anterior; o arquivo novo não reabre porta (docs/12).
    pub fn esquecer_publicacoes(&self) {
        let mut i = self.interno.lock().unwrap();
        for p in std::mem::take(&mut i.publicacoes) {
            if let Some((rid, id)) = p.id {
                if let Some(r) = i.redes.get_mut(&rid) {
                    r.rede.despublicar(id);
                }
            }
        }
    }

    /// Fecha a publicação. `false` se não existia.
    pub fn despublicar(&self, disp: &str, porta: u16, transporte: Transporte) -> bool {
        let mut i = self.interno.lock().unwrap();
        Self::fechar(&mut i, disp, porta, transporte)
    }

    // ------------------------------------------------------------ simulação

    /// Liga o modo Simulação em todas as redes (relógio parado, quadros do filtro retidos).
    pub fn simulacao_ligar(&self, filtro: Option<Vec<Protocolo>>) {
        let mut i = self.interno.lock().unwrap();
        i.simulacao = true;
        i.filtro = filtro.clone();
        for r in i.redes.values_mut() {
            r.rede.simulacao_ligar(filtro.clone());
        }
    }

    /// Troca o filtro (com o modo ligado ou não).
    pub fn simulacao_filtro(&self, filtro: Option<Vec<Protocolo>>) {
        let mut i = self.interno.lock().unwrap();
        i.filtro = filtro.clone();
        for r in i.redes.values_mut() {
            r.rede.simulacao_filtro(filtro.clone());
        }
    }

    /// Desliga e entrega o que estava retido. Devolve quantos quadros saíram.
    pub fn simulacao_desligar(&self) -> usize {
        let mut i = self.interno.lock().unwrap();
        i.simulacao = false;
        let mut n = 0;
        for r in i.redes.values_mut() {
            n += r.rede.simulacao_desligar();
        }
        i.coletar();
        n
    }

    /// Filtro de protocolos do modo Simulação (`None` = todos).
    pub fn filtro(&self) -> Option<Vec<Protocolo>> {
        self.interno.lock().unwrap().filtro.clone()
    }

    pub fn simulacao_ativa(&self) -> bool {
        self.interno.lock().unwrap().simulacao
    }

    /// Quadros retidos em todas as redes.
    pub fn simulacao_retidos(&self) -> usize {
        let i = self.interno.lock().unwrap();
        i.redes.values().map(|r| r.rede.simulacao_retidos()).sum()
    }

    /// Entrega o quadro retido mais antigo (de qualquer rede). `None` se não há nenhum.
    pub fn simulacao_passo(&self) -> Option<Value> {
        let mut i = self.interno.lock().unwrap();
        let rid = i
            .redes
            .iter()
            .filter_map(|(id, r)| {
                r.rede
                    .simulacao()
                    .retidos()
                    .first()
                    .map(|e| ((e.evento.instante_us, e.id), id.clone()))
            })
            .min()
            .map(|(_, id)| id)?;
        let ev = i.redes.get_mut(&rid)?.rede.simulacao_passo()?;
        i.coletar();
        Some(i.sim_json(&rid, &ev))
    }

    /// Estado do modo Simulação: retidos e últimos entregues (até `limite`).
    pub fn simulacao_json(&self, limite: usize) -> Value {
        let i = self.interno.lock().unwrap();
        let mut retidos = Vec::new();
        let mut entregues = Vec::new();
        for (rid, r) in &i.redes {
            for e in r.rede.simulacao().retidos() {
                retidos.push(i.sim_json(rid, &e));
            }
            for e in r.rede.simulacao().entregues() {
                entregues.push(i.sim_json(rid, &e));
            }
        }
        // Retidos na ordem em que o passo os entrega; entregues na ordem de entrega (por rede).
        retidos.sort_by_key(|v| (v["instante_us"].as_u64(), v["id"].as_u64()));
        let n = entregues.len();
        let entregues: Vec<Value> = entregues
            .into_iter()
            .skip(n.saturating_sub(limite))
            .collect();
        json!({
            "ativa": i.simulacao,
            "filtro": i.filtro.as_ref().map(|f| f.iter().map(|p| p.nome()).collect::<Vec<_>>()),
            "retidos": retidos,
            "entregues": entregues,
        })
    }

    // ------------------------------------------------------------ eventos

    /// Eventos com número maior que `desde`, do mais antigo ao mais novo (no máximo `limite`).
    /// Filtros opcionais por protocolo e por dispositivo (origem ou destino).
    pub fn eventos(
        &self,
        desde: u64,
        limite: usize,
        protocolos: Option<&[Protocolo]>,
        dispositivo: Option<&str>,
    ) -> Value {
        let i = self.interno.lock().unwrap();
        let lista: Vec<Value> = i
            .eventos
            .iter()
            .filter(|e| e.id > desde)
            .filter(|e| protocolos.is_none_or(|p| p.contains(&e.evento.protocolo)))
            .filter(|e| {
                dispositivo.is_none_or(|d| {
                    e.de.as_deref() == Some(d)
                        || e.para.as_deref() == Some(d)
                        || e.para.as_deref() == Some("todos")
                })
            })
            .take(limite)
            .map(evento_json)
            .collect();
        // Lista cheia: continua do último entregue; senão, já olhou tudo até o mais novo.
        let ultimo = if lista.len() == limite {
            lista.last().and_then(|v| v["id"].as_u64()).unwrap_or(desde)
        } else {
            i.seq.max(desde)
        };
        json!({
            "eventos": lista,
            "ultimo_id": ultimo,
            "total": i.seq,
            "descartados": i.descartados,
        })
    }

    /// Número do evento mais novo.
    pub fn ultimo_evento(&self) -> u64 {
        self.interno.lock().unwrap().seq
    }

    // ------------------------------------------------------------ estado

    /// Redes, membros (IP do DHCP quando já concedido), publicações e modo Simulação.
    pub fn estado_json(&self) -> Value {
        let i = self.interno.lock().unwrap();
        let redes: Vec<Value> = i
            .redes
            .iter()
            .map(|(rid, r)| {
                let membros: Vec<Value> = r
                    .membros
                    .iter()
                    .map(|(id, m)| {
                        let concedido = r.rede.ip_de(&m.mac);
                        json!({
                            "dispositivo": id, "tipo": m.tipo, "mac": mac_texto(&m.mac),
                            "ip": m.ip.to_string(),
                            "ip_concedido": concedido.map(|ip| ip.to_string()),
                            "esp32": m.esp32,
                        })
                    })
                    .collect();
                let wifi = i.wifi.get(rid).cloned().unwrap_or_default();
                json!({
                    "roteador": rid,
                    "modo": nome_modo(r.rede.modo()),
                    "ip_roteador": r.rede.ip_roteador().to_string(),
                    "ssid": wifi.ssid,
                    "wpa2": !wifi.senha.is_empty(),
                    "tempo_s": r.rede.agora_us() as f64 / 1e6,
                    "membros": membros,
                    "conexoes_nat": r.rede.conexoes_nat(),
                })
            })
            .collect();
        let pubs: Vec<Value> = i
            .publicacoes
            .iter()
            .map(|p| {
                let host = match p.alcance {
                    Alcance::Local => "127.0.0.1".to_string(),
                    Alcance::Lan => Rede::ip_da_lan()
                        .map(|ip| ip.to_string())
                        .unwrap_or_else(|| "0.0.0.0".into()),
                };
                json!({
                    "dispositivo": p.dispositivo, "porta": p.porta, "porta_pc": p.porta_pc,
                    "protocolo": p.transporte.texto(),
                    "alcance": if p.alcance == Alcance::Lan { "lan" } else { "local" },
                    "ativa": p.id.is_some(),
                    "url": (p.transporte == Transporte::Tcp)
                        .then(|| format!("http://{host}:{}/", p.porta_pc)),
                })
            })
            .collect();
        json!({
            "redes": redes,
            "publicacoes": pubs,
            "simulacao": { "ativa": i.simulacao,
                "filtro": i.filtro.as_ref().map(|f| f.iter().map(|p| p.nome()).collect::<Vec<_>>()) },
            "ultimo_evento": i.seq,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_mac_e_sub_rede() {
        assert_eq!(
            ler_mac("24:0a:c4:00:00:04"),
            Some([0x24, 0x0a, 0xc4, 0, 0, 4])
        );
        assert_eq!(ler_mac("24:0a:c4"), None);
        assert_eq!(base_da_sub_rede("10.0.3"), Some([10, 0, 3]));
    }

    #[test]
    fn wifi_no_formato_do_esp32sim() {
        assert_eq!(ConfigWifi::default().texto_esp32sim(), "ssid=laboratorio");
        let c = ConfigWifi {
            ssid: "esp32sim".into(),
            senha: "esp32sim-pass".into(),
        };
        assert_eq!(c.texto_esp32sim(), "ssid=esp32sim,psk=esp32sim-pass");
    }
}
