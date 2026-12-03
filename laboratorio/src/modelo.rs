//! Estado do laboratório (é o que vai para o `projeto.json`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const FORMATO: &str = "emulador-microcontrolador/laboratorio";
pub const VERSAO_FORMATO: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Laboratorio {
    pub formato: String,
    pub versao: u32,
    pub nome: String,
    #[serde(default)]
    pub dispositivos: Vec<Dispositivo>,
    #[serde(default)]
    pub pecas: Vec<Peca>,
    #[serde(default)]
    pub fios: Vec<Fio>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// Próximo número de cada prefixo de id (`led` → 3 gera `led-3`).
    #[serde(default)]
    pub contadores: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Dispositivo {
    pub id: String,
    pub tipo: String,
    pub nome: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rede: RedeDispositivo,
    /// Código do editor (sketch Arduino) deste microcontrolador: vai junto no arquivo do
    /// laboratório (`codigo_definir`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codigo: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModoRede {
    Isolada,
    #[default]
    Nat,
    Publicada,
    Ponte,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct RedeDispositivo {
    #[serde(default)]
    pub modo: ModoRede,
    /// IP na rede virtual do laboratório (DHCP do roteador ou fixo).
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub ip_fixo: bool,
    #[serde(default)]
    pub mac: Option<String>,
    /// Sub-rede quando o dispositivo é um roteador (ex.: "10.0.2").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_rede: Option<String>,
    /// AP virtual do roteador (`rede_wifi`). Sem isto: SSID "laboratorio", aberta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wifi: Option<WifiRoteador>,
    /// Falha simulada na ligação do dispositivo (`rede_falha`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falha: Option<FalhaRede>,
}

/// Perda e atraso na saída do dispositivo (o que ele manda para a rede).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct FalhaRede {
    /// Chance de perder cada pacote, em % (0 a 100).
    #[serde(default)]
    pub perda_pct: f64,
    /// Atraso fixo, em ms (0 a 10000).
    #[serde(default)]
    pub latencia_ms: f64,
    /// Variação sorteada somada ao atraso (jitter), em ms (0 a 10000).
    #[serde(default)]
    pub variacao_ms: f64,
    /// Ligação caída: nada passa, nos dois sentidos (o Wi-Fi do firmware não percebe na hora:
    /// o AP do esp32sim não manda desautenticação; o TCP é que dá tempo esgotado).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desligada: bool,
}

impl FalhaRede {
    pub fn validar(&self) -> Result<(), String> {
        let ok = |v: f64, max: f64| v.is_finite() && (0.0..=max).contains(&v);
        if !ok(self.perda_pct, 100.0) {
            return Err("perda_pct vai de 0 a 100".into());
        }
        if !ok(self.latencia_ms, 10_000.0) || !ok(self.variacao_ms, 10_000.0) {
            return Err("latencia_ms e variacao_ms vão de 0 a 10000".into());
        }
        Ok(())
    }

    pub fn nenhuma(&self) -> bool {
        self.perda_pct == 0.0
            && self.latencia_ms == 0.0
            && self.variacao_ms == 0.0
            && !self.desligada
    }
}

/// SSID e senha do AP virtual de um roteador. A senha fica no arquivo do laboratório em texto:
/// é só da rede emulada.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WifiRoteador {
    pub ssid: String,
    /// Vazia = rede aberta; senão WPA2-PSK (8 a 63 caracteres).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub senha: String,
}

impl Default for WifiRoteador {
    fn default() -> Self {
        WifiRoteador {
            ssid: "laboratorio".into(),
            senha: String::new(),
        }
    }
}

impl WifiRoteador {
    /// Regras do AP virtual (e do formato `ssid=..,psk=..` do esp32sim).
    pub fn validar(&self) -> Result<(), String> {
        let n = self.ssid.len();
        if n == 0 || n > 32 {
            return Err("o SSID precisa ter de 1 a 32 bytes".into());
        }
        if self.ssid.contains(',') || self.senha.contains(',') {
            return Err("SSID e senha não podem ter vírgula".into());
        }
        let s = self.senha.len();
        if s != 0 && !(8..=63).contains(&s) {
            return Err("a senha WPA2 precisa ter de 8 a 63 caracteres (ou ficar vazia)".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Peca {
    pub id: String,
    /// Dispositivo em cuja bancada a peça está.
    pub dispositivo: String,
    pub tipo: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rotacao: i32,
    #[serde(default)]
    pub propriedades: Map<String, Value>,
    /// Pino da peça → furo da protoboard onde está encaixado (ex.: {"A": "e12", "K": "e13"}).
    #[serde(default)]
    pub encaixe: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fio {
    pub id: String,
    pub dispositivo: String,
    /// Ponto de ligação: `placa:GPIO2`, `protoboard:a12` ou `<peça>:<pino>`.
    pub de: String,
    pub para: String,
    pub cor: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Meio {
    Wifi,
    Cabo,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Link {
    pub id: String,
    pub a: String,
    pub b: String,
    pub meio: Meio,
}

impl Laboratorio {
    /// Confere, num laboratório lido de arquivo (que pode vir de outra pessoa), as regras que os
    /// comandos aplicam ao editar: falha de rede (0-100 %, 0-10 s) e Wi-Fi do roteador (o texto
    /// vai para a configuração do AP do esp32sim). EMU-SA-09.
    pub fn validar_arquivo(&self) -> Result<(), String> {
        for d in &self.dispositivos {
            if let Some(f) = &d.rede.falha {
                f.validar()
                    .map_err(|e| format!("{}: falha de rede: {e}", d.id))?;
            }
            if let Some(w) = &d.rede.wifi {
                w.validar().map_err(|e| format!("{}: Wi-Fi: {e}", d.id))?;
            }
        }
        Ok(())
    }

    pub fn novo(nome: impl Into<String>) -> Self {
        Laboratorio {
            formato: FORMATO.to_string(),
            versao: VERSAO_FORMATO,
            nome: nome.into(),
            dispositivos: vec![],
            pecas: vec![],
            fios: vec![],
            links: vec![],
            contadores: BTreeMap::new(),
        }
    }

    pub fn proximo_id(&mut self, prefixo: &str) -> String {
        let n = self.contadores.entry(prefixo.to_string()).or_insert(1);
        let id = format!("{prefixo}-{n}");
        *n += 1;
        id
    }

    pub fn dispositivo(&self, id: &str) -> Option<&Dispositivo> {
        self.dispositivos.iter().find(|d| d.id == id)
    }

    pub fn dispositivo_mut(&mut self, id: &str) -> Option<&mut Dispositivo> {
        self.dispositivos.iter_mut().find(|d| d.id == id)
    }

    pub fn peca(&self, id: &str) -> Option<&Peca> {
        self.pecas.iter().find(|p| p.id == id)
    }

    pub fn peca_mut(&mut self, id: &str) -> Option<&mut Peca> {
        self.pecas.iter_mut().find(|p| p.id == id)
    }
}
