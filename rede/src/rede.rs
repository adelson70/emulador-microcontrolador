//! A rede do laboratório: switch/AP virtual com o roteador, serviços, estações, ESP-NOW e o
//! registro de eventos, tudo movido por um relógio de simulação em microssegundos.
//!
//! Uso típico:
//!
//! ```
//! use rede::{ConfigRede, Modo, Rede, TipoPorta};
//! let mut rede = Rede::nova(ConfigRede::padrao(Modo::Nat));
//! let porta = rede.conectar([0x24, 0x0a, 0xc4, 0, 0, 1], TipoPorta::Wifi);
//! // O dispositivo manda seus quadros por `enviar(porta, ..)` e lê os dele em `receber(porta)`.
//! rede.avancar(1_000);
//! assert!(rede.receber(porta).is_none());
//! ```

use crate::espnow::{self, Entrega, ErroEspNow, EspNow, MensagemEspNow};
use crate::estacao::Estacao;
use crate::eventos::{classificar, EventoPacote, Protocolo, Registro};
use crate::gateway::{Alcance, ConfigGateway, Gateway, IdPublicacao};
use crate::http::ServidorHttp;
use crate::mqtt::Broker;
use crate::ponte::PortaExterna;
use crate::quadro::{mac_de_grupo, mac_texto, Eth, Mac, BROADCAST};
use crate::servico::{AppTcp, ServidorTcp};
use crate::simulacao::{EstadoEvento, EventoSimulacao, Simulacao};
use crate::switch::{Porta, Switch};
use crate::wifi;
use std::collections::BTreeMap;
use std::fmt;
use std::net::Ipv4Addr;

/// Modos de rede (docs/12). A Ponte é por dispositivo: ver `ligar_na_ponte`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Só a rede virtual: nada sai, nada entra.
    Isolada,
    /// Saída para a internet pelo PC (NAT) e portas publicadas só no `127.0.0.1`.
    Nat,
    /// NAT + portas publicadas também para a LAN.
    Publicada,
}

/// Como o dispositivo se liga ao switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoPorta {
    Cabo,
    /// Pelo AP virtual: aceita quadros 802.11 (`enviar_80211`).
    Wifi,
}

#[derive(Debug, Clone)]
pub struct ConfigRede {
    pub modo: Modo,
    /// Sub-rede `base.0/24` (padrão 10.0.2, o primeiro roteador do laboratório).
    pub base: [u8; 3],
    pub mac_roteador: Mac,
    /// O IP do roteador alcança o `127.0.0.1` do PC (como no QEMU).
    pub pc_acessivel: bool,
    /// Portas do PC que o `10.0.N.2` não alcança, mesmo com `pc_acessivel` (a do próprio app:
    /// o firmware não pode comandar o emulador). Ver docs/seguranca/auditoria-03-12-2026.md.
    pub portas_pc_bloqueadas: Vec<u16>,
    pub ssid: String,
    /// Quantos eventos de pacote o registro guarda.
    pub eventos: usize,
}

impl ConfigRede {
    pub fn padrao(modo: Modo) -> Self {
        ConfigRede {
            modo,
            base: [10, 0, 2],
            mac_roteador: [0x02, 0x53, 0x49, 0x4d, 0x00, 0x02],
            pc_acessivel: true,
            portas_pc_bloqueadas: Vec::new(),
            ssid: "laboratorio".into(),
            eventos: 10_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroRede {
    /// O modo atual não permite (ex.: publicar na LAN fora do modo Publicada).
    ModoNaoPermite(&'static str),
    Es(String),
}

impl fmt::Display for ErroRede {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroRede::ModoNaoPermite(m) => write!(f, "{m}"),
            ErroRede::Es(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroRede {}

/// O que um quadro 802.11 enviado ao AP virtual virou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destino80211 {
    /// Dados: virou Ethernet no switch.
    Dados,
    /// ESP-NOW: virou mensagem para os outros dispositivos.
    EspNow,
    /// Gerência (associação, beacon…) ou outro: ignorado aqui, é do AP do chip.
    Ignorado,
}

/// Índice de um servidor de serviço (HTTP, MQTT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdServidor(pub usize);

/// Índice de uma estação (PC virtual).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdEstacao(pub usize);

/// Teto de quadros retidos pela falha de rede (latência/variação) em cada rede. Acima disso o
/// quadro conta como perdido.
pub const ATRASADOS_MAX: usize = 4096;
/// Teto de cada parcela do atraso (latência e variação): 10 s, o mesmo do `rede_falha`.
pub const ATRASO_MAX_US: u64 = 10_000_000;

/// Falha simulada na saída de uma porta (o que o dispositivo manda): perda e atraso.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Falha {
    /// Chance de perder cada quadro, de 0 a 1.
    pub perda: f64,
    /// Atraso fixo, em µs.
    pub atraso_us: u64,
    /// Variação somada ao atraso (0 a este valor, sorteada por quadro), em µs.
    pub variacao_us: u64,
}

impl Falha {
    pub fn nenhuma(&self) -> bool {
        self.perda <= 0.0 && self.atraso_us == 0 && self.variacao_us == 0
    }
}

struct InfoPorta {
    mac: Mac,
    tipo: TipoPorta,
    ponte: bool,
}

pub struct Rede {
    pub config: ConfigRede,
    switch: Switch,
    gateway: Gateway,
    porta_gateway: Porta,
    servidores: Vec<(Porta, ServidorTcp)>,
    estacoes: Vec<(Porta, Estacao)>,
    portas: BTreeMap<Porta, InfoPorta>,
    espnow: EspNow,
    eventos: Registro,
    /// Quadros brutos para o `.pcap` (só quando ligada).
    captura: Option<crate::pcap::Captura>,
    /// Falhas por porta, sorteio determinístico (xorshift) e quadros atrasados
    /// `(entrega_us, ordem, porta, quadro)`.
    falhas: BTreeMap<Porta, Falha>,
    sorteio: u64,
    atrasados: Vec<(u64, u64, Porta, Vec<u8>)>,
    ordem_atraso: u64,
    ponte: Option<Box<dyn PortaExterna>>,
    agora_us: u64,
    seq80211: u16,
    sim: Simulacao,
}

impl Rede {
    pub fn nova(config: ConfigRede) -> Self {
        let gateway = Gateway::novo(
            ConfigGateway {
                mac: config.mac_roteador,
                base: config.base,
                nat: config.modo != Modo::Isolada,
                pc_acessivel: config.pc_acessivel,
                portas_pc_bloqueadas: config.portas_pc_bloqueadas.clone(),
            },
            0,
        );
        let mut switch = Switch::default();
        let porta_gateway = switch.nova_porta("roteador");
        let eventos = Registro::novo(config.eventos);
        Rede {
            config,
            switch,
            gateway,
            porta_gateway,
            servidores: Vec::new(),
            estacoes: Vec::new(),
            portas: BTreeMap::new(),
            espnow: EspNow::novo(),
            eventos,
            captura: None,
            falhas: BTreeMap::new(),
            sorteio: 0x9E37_79B9_7F4A_7C15,
            atrasados: Vec::new(),
            ordem_atraso: 0,
            ponte: None,
            agora_us: 0,
            seq80211: 0,
            sim: Simulacao::default(),
        }
    }

    pub fn modo(&self) -> Modo {
        self.config.modo
    }

    /// Troca o modo. Sair de Publicada fecha as portas abertas para a LAN; ir para Isolada
    /// fecha todas e desliga o NAT.
    pub fn definir_modo(&mut self, modo: Modo) {
        self.config.modo = modo;
        self.gateway.definir_nat(modo != Modo::Isolada);
        match modo {
            Modo::Isolada => self.gateway.fechar_publicacoes(),
            Modo::Nat => {
                self.gateway.fechar_publicacoes_lan();
            }
            Modo::Publicada => {}
        }
    }

    /// O IP do roteador deixa de alcançar esta porta do PC (a da API do emulador).
    pub fn bloquear_porta_pc(&mut self, porta: u16) {
        if !self.config.portas_pc_bloqueadas.contains(&porta) {
            self.config.portas_pc_bloqueadas.push(porta);
        }
        self.gateway.bloquear_porta_pc(porta);
    }

    /// IP do roteador (gateway e DNS).
    pub fn ip_roteador(&self) -> Ipv4Addr {
        self.gateway.ip
    }

    pub fn mac_roteador(&self) -> Mac {
        self.gateway.mac
    }

    /// Instante da simulação da última chamada a `avancar`.
    pub fn agora_us(&self) -> u64 {
        self.agora_us
    }

    // ------------------------------------------------------------------ portas

    /// Liga um dispositivo (pelo MAC) ao switch. Entra também no "ar" do ESP-NOW.
    pub fn conectar(&mut self, mac: Mac, tipo: TipoPorta) -> Porta {
        let rotulo = mac_texto(&mac);
        let p = self.switch.nova_porta(&rotulo);
        self.portas.insert(
            p,
            InfoPorta {
                mac,
                tipo,
                ponte: false,
            },
        );
        self.espnow.registrar(mac);
        p
    }

    /// Como o dispositivo está ligado (cabo ou Wi-Fi).
    pub fn tipo_da_porta(&self, porta: Porta) -> Option<TipoPorta> {
        self.portas.get(&porta).map(|i| i.tipo)
    }

    /// Esse MAC sempre recebe esse IP pelo DHCP (o IP do Mapa).
    pub fn reservar_ip(&mut self, mac: Mac, ip: Ipv4Addr) {
        self.gateway.dhcp.reservar(mac, ip);
    }

    /// IP atual do dispositivo (concessão DHCP confirmada).
    pub fn ip_de(&self, mac: &Mac) -> Option<Ipv4Addr> {
        self.gateway.dhcp.ip_de(mac)
    }

    /// Nome que o DNS do roteador resolve para `ip`.
    pub fn registrar_nome(&mut self, nome: &str, ip: Ipv4Addr) {
        self.gateway.registrar_nome(nome, ip);
    }

    /// Derruba ou levanta a ligação (falha de rede por botão ou roteiro, O4).
    pub fn ligar_porta(&mut self, porta: Porta, ligada: bool) {
        self.switch.ligar(porta, ligada);
    }

    pub fn porta_ligada(&self, porta: Porta) -> bool {
        self.switch.ligada(porta)
    }

    /// Um quadro Ethernet (sem FCS) sai do dispositivo para a rede.
    pub fn enviar(&mut self, porta: Porta, quadro: &[u8], agora_us: u64) {
        self.agora_us = self.agora_us.max(agora_us);
        self.injetar(porta, quadro, agora_us);
    }

    /// Próximo quadro Ethernet para o dispositivo.
    pub fn receber(&mut self, porta: Porta) -> Option<Vec<u8>> {
        self.switch.receber(porta)
    }

    /// Liga (`Some(limite em bytes)`) ou desliga (`None`) a captura dos quadros brutos.
    pub fn capturar(&mut self, limite: Option<usize>) {
        self.captura = limite.map(crate::pcap::Captura::nova);
    }

    /// Quadros capturados desde a última retirada: `(instante_us, quadro)`.
    pub fn retirar_captura(&mut self) -> Vec<(u64, Vec<u8>)> {
        self.captura
            .as_mut()
            .map(crate::pcap::Captura::retirar)
            .unwrap_or_default()
    }

    fn registrar_evento(&mut self, quadro: &[u8], agora_us: u64) -> Option<EventoPacote> {
        if let Some(c) = self.captura.as_mut() {
            c.anotar(agora_us, quadro);
        }
        let ev = classificar(quadro, agora_us)?;
        self.eventos.registrar(ev.clone());
        Some(ev)
    }

    /// Liga (`Some`) ou tira (`None` ou falha zerada) a falha na saída de `porta`.
    pub fn definir_falha(&mut self, porta: Porta, falha: Option<Falha>) {
        match falha.filter(|f| !f.nenhuma()) {
            Some(f) => {
                self.falhas.insert(porta, f);
            }
            None => {
                self.falhas.remove(&porta);
            }
        }
    }

    /// Número de 0 a 1 (xorshift64*; a mesma sequência a cada rede nova).
    fn sortear(&mut self) -> f64 {
        let mut x = self.sorteio;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.sorteio = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Quantos quadros a falha de rede está segurando (latência/variação).
    pub fn atrasados_pendentes(&self) -> usize {
        self.atrasados.len()
    }

    /// Quadros atrasados cujo instante chegou, em ordem.
    fn soltar_atrasados(&mut self, agora_us: u64) -> bool {
        if self.atrasados.is_empty() {
            return false;
        }
        self.atrasados.sort_by_key(|(t, o, _, _)| (*t, *o));
        let n = self
            .atrasados
            .iter()
            .take_while(|(t, _, _, _)| *t <= agora_us)
            .count();
        if n == 0 {
            return false;
        }
        let prontos: Vec<_> = self.atrasados.drain(..n).collect();
        for (t, _, porta, q) in prontos {
            self.injetar_ja(porta, &q, t);
        }
        true
    }

    /// Passa um quadro pelo switch (ou pela ponte, se a porta estiver nela) e o registra. No modo
    /// Simulação, o quadro que passa no filtro fica na fila até o próximo passo. Com falha na
    /// porta, o quadro pode ser perdido (fica no registro como "perdido") ou atrasado.
    fn injetar(&mut self, porta: Porta, quadro: &[u8], agora_us: u64) {
        if !self.switch.ligada(porta) {
            return;
        }
        if let Some(f) = self.falhas.get(&porta).copied() {
            if f.perda > 0.0 && self.sortear() < f.perda {
                if let Some(mut ev) = classificar(quadro, agora_us) {
                    ev.resumo = format!("(perdido) {}", ev.resumo);
                    self.eventos.registrar(ev);
                }
                return;
            }
            let variacao = f.variacao_us.min(ATRASO_MAX_US);
            let extra = if variacao > 0 {
                (self.sortear() * (variacao + 1) as f64) as u64
            } else {
                0
            };
            let atraso = f.atraso_us.min(ATRASO_MAX_US) + extra;
            if atraso > 0 {
                // Fila cheia (o firmware manda mais do que a falha segura): o quadro se perde,
                // como num enlace saturado de verdade (EMU-SA-09).
                if self.atrasados.len() >= ATRASADOS_MAX {
                    if let Some(mut ev) = classificar(quadro, agora_us) {
                        ev.resumo = format!("(perdido, fila de atraso cheia) {}", ev.resumo);
                        self.eventos.registrar(ev);
                    }
                    return;
                }
                self.ordem_atraso += 1;
                self.atrasados
                    .push((agora_us + atraso, self.ordem_atraso, porta, quadro.to_vec()));
                return;
            }
        }
        self.injetar_ja(porta, quadro, agora_us);
    }

    fn injetar_ja(&mut self, porta: Porta, quadro: &[u8], agora_us: u64) {
        if !self.switch.ligada(porta) {
            return;
        }
        let ev = self.registrar_evento(quadro, agora_us);
        if let Some(ev) = ev.filter(|e| self.sim.retem(e.protocolo)) {
            if let Some(solto) = self.sim.reter(porta, quadro, ev) {
                self.entregar(solto.porta, &solto.quadro);
            }
            return;
        }
        self.entregar(porta, quadro);
    }

    /// Entrega de verdade: switch ou ponte.
    fn entregar(&mut self, porta: Porta, quadro: &[u8]) {
        if !self.switch.ligada(porta) {
            return;
        }
        let ponte = self.portas.get(&porta).is_some_and(|i| i.ponte);
        if ponte {
            if let Some(p) = self.ponte.as_mut() {
                let _ = p.enviar(quadro);
            }
            return;
        }
        self.switch.encaminhar(porta, quadro);
    }

    // ------------------------------------------------------------------- 802.11

    /// Quadro 802.11 vindo do rádio do dispositivo: dados viram Ethernet; ESP-NOW vira mensagem.
    pub fn enviar_80211(&mut self, porta: Porta, quadro: &[u8], agora_us: u64) -> Destino80211 {
        if self.tipo_da_porta(porta) != Some(TipoPorta::Wifi) {
            return Destino80211::Ignorado;
        }
        if let Some(eth) = wifi::dados_para_eth(quadro) {
            self.enviar(porta, &eth, agora_us);
            return Destino80211::Dados;
        }
        if let Some((o, d, dados)) = espnow::decodificar_80211(quadro) {
            let _ = self.espnow_enviar(&o, &d, &dados, agora_us);
            return Destino80211::EspNow;
        }
        Destino80211::Ignorado
    }

    /// Próximo quadro para o rádio do dispositivo, já em 802.11 de dados (AP -> estação).
    pub fn receber_80211(&mut self, porta: Porta) -> Option<Vec<u8>> {
        let eth = self.receber(porta)?;
        self.seq80211 = self.seq80211.wrapping_add(1) & 0x0fff;
        wifi::eth_para_dados(&eth, &self.config.mac_roteador, self.seq80211)
    }

    /// SSID do AP virtual.
    pub fn ssid(&self) -> &str {
        &self.config.ssid
    }

    // ------------------------------------------------------------------ ESP-NOW

    pub fn espnow_adicionar_peer(&mut self, origem: &Mac, peer: Mac) -> Result<(), ErroEspNow> {
        self.espnow.adicionar_peer(origem, peer)
    }

    pub fn espnow_definir_canal(&mut self, mac: &Mac, canal: u8) {
        self.espnow.definir_canal(mac, canal);
    }

    /// `esp_now_send`. Registra o evento para o modo Simulação.
    pub fn espnow_enviar(
        &mut self,
        origem: &Mac,
        destino: &Mac,
        dados: &[u8],
        agora_us: u64,
    ) -> Result<Entrega, ErroEspNow> {
        let r = self.espnow.enviar(origem, destino, dados, agora_us)?;
        let (o, d) = (mac_texto(origem), mac_texto(destino));
        self.eventos.registrar(EventoPacote {
            instante_us: agora_us,
            protocolo: Protocolo::EspNow,
            origem: o.clone(),
            destino: d.clone(),
            mac_origem: o,
            mac_destino: d,
            tamanho: dados.len(),
            resumo: if r.ok() {
                format!("ESP-NOW {} bytes", dados.len())
            } else {
                format!("ESP-NOW {} bytes (ninguém recebeu)", dados.len())
            },
        });
        Ok(r)
    }

    /// O callback `OnDataRecv` do dispositivo.
    pub fn espnow_receber(&mut self, mac: &Mac) -> Option<MensagemEspNow> {
        self.espnow.receber(mac)
    }

    // ------------------------------------------------------------------ serviços

    fn novo_servidor(
        &mut self,
        nome: &str,
        mac: Mac,
        ip: Ipv4Addr,
        porta_tcp: u16,
        app: Box<dyn AppTcp>,
    ) -> IdServidor {
        let porta = self.switch.nova_porta(nome);
        self.gateway.dhcp.fixar(mac, ip);
        self.gateway.registrar_nome(nome, ip);
        let s = ServidorTcp::novo(
            nome,
            mac,
            ip,
            self.gateway.ip,
            porta_tcp,
            app,
            self.agora_us,
        );
        self.servidores.push((porta, s));
        IdServidor(self.servidores.len() - 1)
    }

    /// Servidor HTTP virtual na porta 80 (dispositivo `servidor-http`).
    pub fn adicionar_servidor_http(
        &mut self,
        nome: &str,
        mac: Mac,
        ip: Ipv4Addr,
        http: ServidorHttp,
    ) -> IdServidor {
        self.novo_servidor(nome, mac, ip, 80, Box::new(http))
    }

    /// Broker MQTT virtual na porta 1883 (dispositivo `broker-mqtt`).
    pub fn adicionar_broker_mqtt(&mut self, nome: &str, mac: Mac, ip: Ipv4Addr) -> IdServidor {
        self.novo_servidor(nome, mac, ip, 1883, Box::new(Broker::novo()))
    }

    /// Acesso à aplicação de um servidor (ex.: `rede.app::<Broker>(id)`).
    pub fn app<T: AppTcp>(&mut self, id: IdServidor) -> Option<&mut T> {
        self.servidores.get_mut(id.0)?.1.app().como::<T>()
    }

    /// PC virtual (cliente com pilha completa e DHCP).
    pub fn adicionar_estacao(&mut self, nome: &str, mac: Mac, tipo: TipoPorta) -> IdEstacao {
        let porta = self.conectar(mac, tipo);
        self.estacoes
            .push((porta, Estacao::nova(nome, mac, self.agora_us)));
        IdEstacao(self.estacoes.len() - 1)
    }

    pub fn estacao(&mut self, id: IdEstacao) -> &mut Estacao {
        &mut self.estacoes[id.0].1
    }

    pub fn porta_da_estacao(&self, id: IdEstacao) -> Porta {
        self.estacoes[id.0].0
    }

    /// Porta do switch de um servidor virtual (broker, HTTP).
    pub fn porta_do_servidor(&self, id: IdServidor) -> Porta {
        self.servidores[id.0].0
    }

    // -------------------------------------------------------------- publicação

    fn checar_publicacao(&self, alcance: Alcance) -> Result<(), ErroRede> {
        match (self.config.modo, alcance) {
            (Modo::Isolada, _) => Err(ErroRede::ModoNaoPermite(
                "rede Isolada: não publica porta nenhuma",
            )),
            (Modo::Nat, Alcance::Lan) => Err(ErroRede::ModoNaoPermite(
                "publicar para a LAN exige o modo Publicada",
            )),
            _ => Ok(()),
        }
    }

    /// Abre `porta_pc` no PC e leva as conexões ao dispositivo `mac:porta`. `porta_pc` 0 = livre.
    /// Devolve a porta aberta. `Alcance::Lan` só no modo Publicada (opt-in).
    pub fn publicar_tcp(
        &mut self,
        mac: Mac,
        porta_dispositivo: u16,
        porta_pc: u16,
        alcance: Alcance,
    ) -> Result<(IdPublicacao, u16), ErroRede> {
        self.checar_publicacao(alcance)?;
        self.gateway
            .publicar_tcp(mac, porta_dispositivo, porta_pc, alcance)
            .map_err(|e| ErroRede::Es(e.to_string()))
    }

    /// Como `publicar_tcp`, para UDP.
    pub fn publicar_udp(
        &mut self,
        mac: Mac,
        porta_dispositivo: u16,
        porta_pc: u16,
        alcance: Alcance,
    ) -> Result<(IdPublicacao, u16), ErroRede> {
        self.checar_publicacao(alcance)?;
        self.gateway
            .publicar_udp(mac, porta_dispositivo, porta_pc, alcance)
            .map_err(|e| ErroRede::Es(e.to_string()))
    }

    pub fn despublicar(&mut self, id: IdPublicacao) -> bool {
        self.gateway.despublicar(id)
    }

    /// IP do PC na LAN (o que um celular usaria). Não envia nada: só pergunta ao sistema qual
    /// interface sairia para a internet.
    pub fn ip_da_lan() -> Option<Ipv4Addr> {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:9").ok()?;
        match s.local_addr().ok()?.ip() {
            std::net::IpAddr::V4(v4) if !v4.is_unspecified() => Some(v4),
            _ => None,
        }
    }

    // ------------------------------------------------------------------- ponte

    /// Anexa a placa de rede real (ou outra `PortaExterna`). Nenhum dispositivo usa até
    /// `ligar_na_ponte`.
    pub fn anexar_ponte(&mut self, ponte: Box<dyn PortaExterna>) {
        self.ponte = Some(ponte);
    }

    /// Tira o dispositivo do switch virtual e o põe na LAN real (modo 4, opt-in por dispositivo).
    /// Falha sem ponte anexada. Mesmo MAC, mesmo DHCP do roteador real.
    pub fn ligar_na_ponte(&mut self, porta: Porta, na_ponte: bool) -> Result<(), ErroRede> {
        if na_ponte && self.ponte.is_none() {
            return Err(ErroRede::ModoNaoPermite("sem ponte anexada"));
        }
        if let Some(i) = self.portas.get_mut(&porta) {
            i.ponte = na_ponte;
        }
        Ok(())
    }

    fn ler_ponte(&mut self, agora_us: u64) -> bool {
        let mut mexeu = false;
        let pontes: Vec<(Porta, Mac)> = self
            .portas
            .iter()
            .filter(|(_, i)| i.ponte)
            .map(|(p, i)| (*p, i.mac))
            .collect();
        let Some(ponte) = self.ponte.as_mut() else {
            return false;
        };
        let mut chegados = Vec::new();
        while let Some(q) = ponte.receber() {
            chegados.push(q);
        }
        for q in chegados {
            let Some(eth) = Eth::ler(&q) else { continue };
            // Eco do que nós mesmos mandamos.
            if pontes.iter().any(|(_, m)| *m == eth.origem) {
                continue;
            }
            for (p, m) in &pontes {
                if eth.destino == *m || mac_de_grupo(&eth.destino) {
                    self.registrar_evento(&q, agora_us);
                    // Entrega direto na fila da porta: o switch virtual não participa.
                    self.switch_entregar(*p, &q);
                    mexeu = true;
                }
            }
        }
        mexeu
    }

    fn switch_entregar(&mut self, porta: Porta, quadro: &[u8]) {
        // Reaproveita a fila da porta: um quadro "vindo de fora" entra pela porta do roteador
        // apenas para o contador, mas é entregue só a `porta`.
        self.switch.entregar_direto(porta, quadro);
    }

    // ------------------------------------------------------------------- laço

    /// Move a simulação até `agora_us`: roteador, serviços e estações trabalham e os quadros
    /// circulam pelo switch até a rede assentar (ou 64 voltas, contra laços de quadros).
    pub fn avancar(&mut self, agora_us: u64) {
        self.agora_us = self.agora_us.max(agora_us);
        let agora = self.agora_us;
        for _ in 0..64 {
            let mut mexeu = self.ler_ponte(agora);
            mexeu |= self.soltar_atrasados(agora);

            while let Some(q) = self.switch.receber(self.porta_gateway) {
                self.gateway.entrada(q, agora);
                mexeu = true;
            }
            for q in self.gateway.poll(agora) {
                self.injetar(self.porta_gateway, &q, agora);
                mexeu = true;
            }

            for i in 0..self.servidores.len() {
                let porta = self.servidores[i].0;
                while let Some(q) = self.switch.receber(porta) {
                    self.servidores[i].1.entrada(q, agora);
                    mexeu = true;
                }
                for q in self.servidores[i].1.poll(agora) {
                    self.injetar(porta, &q, agora);
                    mexeu = true;
                }
            }

            for i in 0..self.estacoes.len() {
                let porta = self.estacoes[i].0;
                while let Some(q) = self.switch.receber(porta) {
                    self.estacoes[i].1.entrada(q);
                    mexeu = true;
                }
                for q in self.estacoes[i].1.poll(agora) {
                    self.injetar(porta, &q, agora);
                    mexeu = true;
                }
            }
            if !mexeu {
                break;
            }
        }
    }

    /// O roteador tem conexão ou consulta esperando o PC? (o chamador deve dar tempo real)
    pub fn ocupada(&self) -> bool {
        self.gateway.ocupado()
    }

    // --------------------------------------------------------------- simulação

    /// Liga o modo Simulação: quadros dos protocolos do filtro (`None` = todos) ficam na fila
    /// até `simulacao_passo`.
    pub fn simulacao_ligar(&mut self, filtro: Option<Vec<Protocolo>>) {
        self.sim.definir_filtro(filtro);
        self.sim.ligar(true);
    }

    /// Troca o filtro sem mexer na fila.
    pub fn simulacao_filtro(&mut self, filtro: Option<Vec<Protocolo>>) {
        self.sim.definir_filtro(filtro);
    }

    /// Desliga o modo Simulação e entrega tudo o que estava retido, em ordem. Devolve quantos.
    pub fn simulacao_desligar(&mut self) -> usize {
        self.sim.ligar(false);
        let mut n = 0;
        while let Some(r) = self.sim.fila.pop_front() {
            self.sim.anotar(&r, EstadoEvento::Solto);
            self.entregar(r.porta, &r.quadro);
            n += 1;
        }
        let agora = self.agora_us;
        self.avancar(agora);
        n
    }

    pub fn simulacao_ativa(&self) -> bool {
        self.sim.ativa()
    }

    pub fn simulacao(&self) -> &Simulacao {
        &self.sim
    }

    /// Entrega o quadro retido mais antigo e deixa o roteador e os serviços reagirem (as
    /// respostas deles também ficam retidas). `None` se a fila está vazia.
    pub fn simulacao_passo(&mut self) -> Option<EventoSimulacao> {
        let r = self.sim.fila.pop_front()?;
        let ev = self.sim.anotar(&r, EstadoEvento::Entregue);
        self.entregar(r.porta, &r.quadro);
        let agora = self.agora_us;
        self.avancar(agora);
        Some(ev)
    }

    /// Quantos quadros esperam o passo.
    pub fn simulacao_retidos(&self) -> usize {
        self.sim.fila.len()
    }

    // ------------------------------------------------------------------ eventos

    pub fn eventos(&self) -> impl Iterator<Item = &EventoPacote> {
        self.eventos.eventos()
    }

    /// Entrega e esvazia os eventos (para o modo Simulação).
    pub fn retirar_eventos(&mut self) -> Vec<EventoPacote> {
        self.eventos.retirar()
    }

    pub fn registro(&mut self) -> &mut Registro {
        &mut self.eventos
    }

    /// Destinos reais das conexões NAT em andamento (para o painel de rede).
    pub fn conexoes_nat(&self) -> Vec<String> {
        self.gateway.destinos_tcp()
    }

    pub fn estatisticas(&self) -> &crate::gateway::EstatisticasGateway {
        &self.gateway.estatisticas
    }

    /// Mac de broadcast, para quem monta quadros.
    pub const BROADCAST: Mac = BROADCAST;
}
