//! Comandos que alteram ou consultam o laboratório. São os mesmos para a interface (usuário) e
//! para o MCP (agente): o nome de cada ferramenta MCP é o `acao` do comando.

use crate::catalogo::{self, placa_de, tipo_dispositivo, tipo_peca, Categoria, Furo};
use crate::circuito::verificar;
use crate::modelo::*;
use crate::rede;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Maior código do editor aceito em `codigo_definir` (1 MB, o mesmo do `compilar`).
pub const MAXIMO_CODIGO: usize = 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum Comando {
    LaboratorioEstado,
    Catalogo,
    CircuitoVerificar {
        dispositivo: Option<String>,
    },
    LaboratorioNovo {
        nome: Option<String>,
    },
    LaboratorioRenomear {
        nome: String,
    },
    LaboratorioSalvar {
        caminho: Option<String>,
    },
    LaboratorioAbrir {
        caminho: String,
    },
    /// Importa um projeto de outro serviço (Wokwi, Fritzing) como um microcontrolador novo (D19). Tratado
    /// pelo servidor com o crate `importar`.
    LaboratorioImportar {
        formato: Option<String>,
        caminho: Option<String>,
        conteudo: Option<String>,
    },
    /// Exporta a bancada de um microcontrolador (`diagram.json` do Wokwi ou netlist do KiCad).
    /// Não altera o laboratório. Tratado pelo servidor com o crate `importar`.
    LaboratorioExportar {
        formato: String,
        dispositivo: Option<String>,
        caminho: Option<String>,
    },
    Desfazer,
    DispositivoAdicionar {
        tipo: String,
        nome: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
    },
    DispositivoEditar {
        id: String,
        nome: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
    },
    DispositivoRemover {
        id: String,
    },
    /// Guarda o código do editor no microcontrolador (vai no arquivo do laboratório). Texto
    /// vazio apaga.
    CodigoDefinir {
        dispositivo: String,
        codigo: String,
    },
    /// Perda e atraso na saída de um dispositivo da rede. `None` mantém o valor; tudo zero tira.
    RedeFalha {
        dispositivo: String,
        perda_pct: Option<f64>,
        latencia_ms: Option<f64>,
        variacao_ms: Option<f64>,
        /// Derruba a ligação (nada passa) ou volta.
        desligada: Option<bool>,
    },
    /// SSID e senha do AP virtual de um roteador. `None` mantém o que está; senha `""` = aberta.
    RedeWifi {
        roteador: Option<String>,
        ssid: Option<String>,
        senha: Option<String>,
    },
    DispositivoClonar {
        id: String,
        quantidade: Option<u32>,
    },
    PecaAdicionar {
        dispositivo: String,
        tipo: String,
        x: Option<f64>,
        y: Option<f64>,
        rotacao: Option<i32>,
        encaixe: Option<BTreeMap<String, String>>,
        propriedades: Option<Map<String, Value>>,
    },
    PecaEditar {
        id: String,
        x: Option<f64>,
        y: Option<f64>,
        rotacao: Option<i32>,
        encaixe: Option<BTreeMap<String, String>>,
        propriedades: Option<Map<String, Value>>,
    },
    PecaRemover {
        id: String,
    },
    FioLigar {
        dispositivo: String,
        de: String,
        para: String,
        cor: Option<String>,
    },
    FioRemover {
        id: String,
    },
    RedeConectar {
        a: String,
        b: String,
        meio: Option<Meio>,
    },
    RedeDesconectar {
        id: String,
    },
    RedeConfigurar {
        dispositivo: String,
        modo: Option<ModoRede>,
        ip: Option<String>,
    },
    VistaMostrar {
        vista: String,
        dispositivo: Option<String>,
    },
    Dizer {
        texto: String,
    },
    /// Grava o firmware no microcontrolador (fase 3). Tratado pelo servidor com o crate
    /// `execucao`.
    FirmwareCarregar {
        dispositivo: Option<String>,
        /// Arquivo (`.bin`, `.elf`, `.hex`, `.uf2`) ou pasta de um build.
        caminho: Option<String>,
        /// Conteúdo do firmware em base64 (alternativa ao caminho).
        base64: Option<String>,
        /// Só ESP32: bootloader e tabela de partições, quando o app vem sozinho.
        bootloader: Option<String>,
        particoes: Option<String>,
        nome: Option<String>,
    },
    /// Compila um sketch Arduino com o arduino-cli (baixado sob demanda). Com `dispositivo`, o
    /// resultado é carregado no microcontrolador.
    Compilar {
        /// Pasta do sketch. Pode ficar vazia quando o código vem em `codigo`.
        #[serde(default)]
        pasta: String,
        /// Texto do sketch (`.ino`), enviado pelo editor da interface. O servidor grava numa
        /// pasta de trabalho por dispositivo e compila de lá.
        codigo: Option<String>,
        fqbn: Option<String>,
        dispositivo: Option<String>,
        nucleo_versao: Option<String>,
        bibliotecas: Option<Vec<String>>,
        sem_baixar: Option<bool>,
    },
    Executar {
        dispositivo: Option<String>,
        /// 1 = tempo real; 0 = o mais rápido possível; 0,1 = dez vezes mais devagar.
        velocidade: Option<f64>,
        /// Anda só este tanto de tempo emulado e pausa.
        por_segundos: Option<f64>,
        /// Com `por_segundos`: só responde quando terminar.
        esperar: Option<bool>,
    },
    Pausar {
        dispositivo: Option<String>,
    },
    Reiniciar {
        dispositivo: Option<String>,
    },
    SerialLer {
        dispositivo: Option<String>,
        /// Devolve tudo o que o firmware já escreveu, não só o que é novo.
        tudo: Option<bool>,
        /// Lê a partir desta posição absoluta (bytes) sem mexer no cursor do MCP; a resposta
        /// traz `fim`. A interface usa isto para não roubar a leitura do agente.
        desde: Option<u64>,
        porta: Option<u8>,
    },
    SerialEscrever {
        dispositivo: Option<String>,
        texto: String,
        porta: Option<u8>,
    },
    SerialEsperar {
        dispositivo: Option<String>,
        texto: String,
        /// Segundos de espera (padrão 10).
        timeout: Option<f64>,
        porta: Option<u8>,
    },
    PinoLer {
        dispositivo: Option<String>,
        pino: String,
    },
    PinoDefinir {
        dispositivo: Option<String>,
        pino: String,
        /// `1`/`0`, `true`/`false`, `"alto"`/`"baixo"` ou `"solto"`.
        nivel: Option<Value>,
        /// Tensão analógica no pino (ADC), em milivolts.
        milivolts: Option<f64>,
    },
    PecaAjustar {
        peca: String,
        propriedade: String,
        valor: Value,
    },
    TelaCapturar {
        peca: Option<String>,
        dispositivo: Option<String>,
        /// `texto` (padrão), `png` (base64) ou `bits`.
        formato: Option<String>,
    },
    ExecucaoEstado {
        dispositivo: Option<String>,
    },
}

impl Comando {
    /// Comandos de execução do firmware: tratados pelo servidor, não por `aplicar`.
    pub fn eh_execucao(&self) -> bool {
        matches!(
            self,
            Comando::FirmwareCarregar { .. }
                | Comando::Compilar { .. }
                | Comando::Executar { .. }
                | Comando::Pausar { .. }
                | Comando::Reiniciar { .. }
                | Comando::SerialLer { .. }
                | Comando::SerialEscrever { .. }
                | Comando::SerialEsperar { .. }
                | Comando::PinoLer { .. }
                | Comando::PinoDefinir { .. }
                | Comando::PecaAjustar { .. }
                | Comando::TelaCapturar { .. }
                | Comando::ExecucaoEstado { .. }
        )
    }

    pub fn nome(&self) -> &'static str {
        match self {
            Comando::LaboratorioEstado => "laboratorio_estado",
            Comando::Catalogo => "catalogo",
            Comando::CircuitoVerificar { .. } => "circuito_verificar",
            Comando::LaboratorioNovo { .. } => "laboratorio_novo",
            Comando::LaboratorioRenomear { .. } => "laboratorio_renomear",
            Comando::LaboratorioSalvar { .. } => "laboratorio_salvar",
            Comando::LaboratorioAbrir { .. } => "laboratorio_abrir",
            Comando::LaboratorioImportar { .. } => "laboratorio_importar",
            Comando::LaboratorioExportar { .. } => "laboratorio_exportar",
            Comando::Desfazer => "desfazer",
            Comando::DispositivoAdicionar { .. } => "dispositivo_adicionar",
            Comando::DispositivoEditar { .. } => "dispositivo_editar",
            Comando::DispositivoRemover { .. } => "dispositivo_remover",
            Comando::DispositivoClonar { .. } => "dispositivo_clonar",
            Comando::CodigoDefinir { .. } => "codigo_definir",
            Comando::RedeWifi { .. } => "rede_wifi",
            Comando::RedeFalha { .. } => "rede_falha",
            Comando::PecaAdicionar { .. } => "peca_adicionar",
            Comando::PecaEditar { .. } => "peca_editar",
            Comando::PecaRemover { .. } => "peca_remover",
            Comando::FioLigar { .. } => "fio_ligar",
            Comando::FioRemover { .. } => "fio_remover",
            Comando::RedeConectar { .. } => "rede_conectar",
            Comando::RedeDesconectar { .. } => "rede_desconectar",
            Comando::RedeConfigurar { .. } => "rede_configurar",
            Comando::VistaMostrar { .. } => "vista_mostrar",
            Comando::Dizer { .. } => "dizer",
            Comando::FirmwareCarregar { .. } => "firmware_carregar",
            Comando::Compilar { .. } => "compilar",
            Comando::Executar { .. } => "executar",
            Comando::Pausar { .. } => "pausar",
            Comando::Reiniciar { .. } => "reiniciar",
            Comando::SerialLer { .. } => "serial_ler",
            Comando::SerialEscrever { .. } => "serial_escrever",
            Comando::SerialEsperar { .. } => "serial_esperar",
            Comando::PinoLer { .. } => "pino_ler",
            Comando::PinoDefinir { .. } => "pino_definir",
            Comando::PecaAjustar { .. } => "peca_ajustar",
            Comando::TelaCapturar { .. } => "tela_capturar",
            Comando::ExecucaoEstado { .. } => "execucao_estado",
        }
    }
}

/// Onde a ação acontece — a interface leva o cursor do agente até lá.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Foco {
    /// `mapa`, `bancada` ou `atual` (não muda a vista).
    pub vista: &'static str,
    pub dispositivo: Option<String>,
    pub alvo: Alvo,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Alvo {
    Nenhum,
    Dispositivo { id: String },
    Peca { id: String },
    Fio { id: String },
    Link { id: String },
}

#[derive(Clone, Debug, Serialize)]
pub struct Resposta {
    pub mensagem: String,
    pub dados: Value,
    #[serde(skip)]
    pub foco: Option<Foco>,
    /// Se mudou o estado (vai para o histórico de desfazer e é salvo).
    #[serde(skip)]
    pub mudou: bool,
}

fn ok(
    mensagem: impl Into<String>,
    dados: Value,
    foco: Option<Foco>,
    mudou: bool,
) -> Result<Resposta, String> {
    Ok(Resposta {
        mensagem: mensagem.into(),
        dados,
        foco,
        mudou,
    })
}

fn foco(vista: &'static str, dispositivo: Option<&str>, alvo: Alvo) -> Option<Foco> {
    Some(Foco {
        vista,
        dispositivo: dispositivo.map(str::to_string),
        alvo,
    })
}

/// Estado completo que a interface e o agente enxergam (laboratório + avisos).
pub fn estado_publico(lab: &Laboratorio) -> Value {
    let mut v = serde_json::to_value(lab).unwrap_or_else(|_| json!({}));
    v["avisos"] = serde_json::to_value(verificar(lab, None)).unwrap_or_else(|_| json!([]));
    v
}

/// Valida e normaliza um ponto de ligação da bancada de `disp`.
fn ponto(lab: &Laboratorio, disp: &str, p: &str) -> Result<String, String> {
    let (dono, pino) = p.split_once(':').ok_or_else(|| {
        format!("ponto '{p}' inválido: use placa:<pino>, protoboard:<furo> ou <peça>:<pino>")
    })?;
    match dono {
        "placa" => lab
            .dispositivo(disp)
            .and_then(|d| placa_de(&d.tipo))
            .and_then(|placa| placa.normalizar(pino))
            .map(|x| format!("placa:{x}"))
            .ok_or_else(|| format!("a placa não tem o pino '{pino}' (veja catalogo → placas)")),
        "protoboard" => Furo::ler(pino)
            .map(|f| format!("protoboard:{}", f.nome()))
            .ok_or_else(|| {
                format!("furo '{pino}' não existe (a1..j30, t+1..t+30, t-1.., b+1.., b-1..)")
            }),
        id => {
            let peca = lab
                .peca(id)
                .ok_or_else(|| format!("peça '{id}' não existe"))?;
            if peca.dispositivo != disp {
                return Err(format!(
                    "a peça '{id}' está na bancada de '{}', não de '{disp}'",
                    peca.dispositivo
                ));
            }
            let t = tipo_peca(&peca.tipo).ok_or("tipo de peça desconhecido")?;
            let achado = t
                .pinos
                .iter()
                .find(|x| x.eq_ignore_ascii_case(pino))
                .ok_or_else(|| {
                    format!(
                        "a peça '{id}' ({}) não tem o pino '{pino}'; pinos: {}",
                        t.nome,
                        t.pinos.join(", ")
                    )
                })?;
            Ok(format!("{id}:{achado}"))
        }
    }
}

fn validar_encaixe(
    tipo: &catalogo::TipoPeca,
    enc: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut saida = BTreeMap::new();
    for (pino, furo) in enc {
        let p = tipo
            .pinos
            .iter()
            .find(|x| x.eq_ignore_ascii_case(pino))
            .ok_or_else(|| {
                format!(
                    "{} não tem o pino '{pino}'; pinos: {}",
                    tipo.nome,
                    tipo.pinos.join(", ")
                )
            })?;
        let f = Furo::ler(furo)
            .ok_or_else(|| format!("furo '{furo}' não existe (a1..j30, t+N, t-N, b+N, b-N)"))?;
        saida.insert(p.to_string(), f.nome());
    }
    Ok(saida)
}

fn cor_padrao(lab: &Laboratorio, de: &str, para: &str) -> String {
    let tem = |s: &str| de.ends_with(s) || para.ends_with(s);
    if tem(":GND")
        || tem(":GND2")
        || de.contains("protoboard:t-")
        || para.contains("protoboard:t-")
        || de.contains("protoboard:b-")
        || para.contains("protoboard:b-")
    {
        return "preto".into();
    }
    if tem(":3V3")
        || tem(":VIN")
        || de.contains("protoboard:t+")
        || para.contains("protoboard:t+")
        || de.contains("protoboard:b+")
        || para.contains("protoboard:b+")
    {
        return "vermelho".into();
    }
    const SINAIS: [&str; 4] = ["amarelo", "verde", "azul", "laranja"];
    SINAIS[lab.fios.len() % SINAIS.len()].into()
}

fn posicao_livre_mapa(lab: &Laboratorio) -> (f64, f64) {
    for linha in 0..4 {
        for col in 0..6 {
            let (x, y) = (180.0 + col as f64 * 210.0, 140.0 + linha as f64 * 170.0);
            if lab
                .dispositivos
                .iter()
                .all(|d| (d.x - x).abs() > 190.0 || (d.y - y).abs() > 105.0)
            {
                return (x, y);
            }
        }
    }
    (700.0, 400.0)
}

fn posicao_livre_bancada(lab: &Laboratorio, disp: &str) -> (f64, f64) {
    for y in [110.0, 680.0] {
        for i in 0..12 {
            let x = 400.0 + i as f64 * 75.0;
            if lab
                .pecas
                .iter()
                .filter(|p| p.dispositivo == disp && p.encaixe.is_empty())
                .all(|p| (p.x - x).abs() > 55.0 || (p.y - y).abs() > 50.0)
            {
                return (x, y);
            }
        }
    }
    (700.0, 110.0)
}

/// Aplica um comando ao laboratório. Desfazer, salvar, abrir e importar são tratados por quem guarda o
/// histórico e o arquivo (o servidor); aqui devolvem erro.
pub fn aplicar(lab: &mut Laboratorio, cmd: Comando) -> Result<Resposta, String> {
    match cmd {
        Comando::LaboratorioEstado => ok("estado do laboratório", estado_publico(lab), None, false),
        Comando::Catalogo => ok(
            "catálogo de dispositivos, peças, pinos e furos",
            catalogo::catalogo_json(),
            None,
            false,
        ),
        Comando::CircuitoVerificar { dispositivo } => {
            let avisos = verificar(lab, dispositivo.as_deref());
            let n = avisos.len();
            ok(format!("{n} aviso(s)"), json!(avisos), None, false)
        }
        Comando::LaboratorioNovo { nome } => {
            *lab = Laboratorio::novo(nome.unwrap_or_else(|| "Laboratório".into()));
            ok(
                format!("novo laboratório '{}'", lab.nome),
                estado_publico(lab),
                foco("mapa", None, Alvo::Nenhum),
                true,
            )
        }
        Comando::LaboratorioRenomear { nome } => {
            lab.nome = nome.clone();
            ok(
                format!("laboratório renomeado para '{nome}'"),
                json!({ "nome": nome }),
                foco("atual", None, Alvo::Nenhum),
                true,
            )
        }
        Comando::CodigoDefinir {
            dispositivo,
            codigo,
        } => {
            if codigo.len() > MAXIMO_CODIGO {
                return Err("código grande demais (máximo 1 MB)".into());
            }
            let d = lab
                .dispositivos
                .iter_mut()
                .find(|d| d.id == dispositivo)
                .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
            if placa_de(&d.tipo).is_none() {
                return Err(format!("'{dispositivo}' não é um microcontrolador"));
            }
            let bytes = codigo.len();
            d.codigo = (!codigo.is_empty()).then_some(codigo);
            ok(
                format!("código de {dispositivo} guardado ({bytes} bytes)"),
                json!({ "dispositivo": dispositivo, "bytes": bytes }),
                foco("atual", None, Alvo::Nenhum),
                true,
            )
        }
        Comando::RedeFalha {
            dispositivo,
            perda_pct,
            latencia_ms,
            variacao_ms,
            desligada,
        } => {
            let d = lab
                .dispositivo_mut(&dispositivo)
                .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
            if !tipo_dispositivo(&d.tipo).is_some_and(|t| t.recebe_ip) {
                return Err(format!(
                    "'{dispositivo}' não é um dispositivo de rede (use um ESP32, PC virtual ou celular)"
                ));
            }
            let atual = d.rede.falha.unwrap_or_default();
            let nova = FalhaRede {
                perda_pct: perda_pct.unwrap_or(atual.perda_pct),
                latencia_ms: latencia_ms.unwrap_or(atual.latencia_ms),
                variacao_ms: variacao_ms.unwrap_or(atual.variacao_ms),
                desligada: desligada.unwrap_or(atual.desligada),
            };
            nova.validar()?;
            d.rede.falha = (!nova.nenhuma()).then_some(nova);
            let msg = if nova.nenhuma() {
                format!("{dispositivo}: sem falha de rede")
            } else if nova.desligada {
                format!("{dispositivo}: ligação de rede caída (nada passa)")
            } else {
                format!(
                    "{dispositivo}: perde {}% e atrasa {} ms (± {} ms) do que manda",
                    nova.perda_pct, nova.latencia_ms, nova.variacao_ms
                )
            };
            ok(
                msg,
                json!({ "dispositivo": dispositivo, "perda_pct": nova.perda_pct,
                        "latencia_ms": nova.latencia_ms, "variacao_ms": nova.variacao_ms,
                        "desligada": nova.desligada }),
                foco(
                    "mapa",
                    None,
                    Alvo::Dispositivo {
                        id: dispositivo.clone(),
                    },
                ),
                true,
            )
        }
        Comando::RedeWifi {
            roteador,
            ssid,
            senha,
        } => {
            let roteadores: Vec<String> = lab
                .dispositivos
                .iter()
                .filter(|d| d.tipo == "roteador-wifi")
                .map(|d| d.id.clone())
                .collect();
            let rid = match roteador {
                Some(r) if roteadores.contains(&r) => r,
                Some(r) => return Err(format!("'{r}' não é um roteador do laboratório")),
                None => match roteadores.len() {
                    1 => roteadores[0].clone(),
                    0 => {
                        return Err(
                            "não há roteador no laboratório: adicione um roteador-wifi".into()
                        )
                    }
                    _ => {
                        return Err(format!(
                            "há vários roteadores ({}): informe 'roteador'",
                            roteadores.join(", ")
                        ))
                    }
                },
            };
            let d = lab.dispositivo_mut(&rid).expect("roteador listado acima");
            let atual = d.rede.wifi.clone().unwrap_or_default();
            let novo = WifiRoteador {
                ssid: ssid.unwrap_or(atual.ssid),
                senha: senha.unwrap_or(atual.senha),
            };
            novo.validar()?;
            let wpa2 = !novo.senha.is_empty();
            let msg = format!(
                "Wi-Fi de {rid}: SSID '{}' ({}). Vale para o ESP32 que carregar ou reiniciar depois",
                novo.ssid,
                if wpa2 { "WPA2" } else { "aberta" }
            );
            let dados = json!({ "roteador": rid, "ssid": novo.ssid, "wpa2": wpa2 });
            d.rede.wifi = (novo != WifiRoteador::default()).then_some(novo);
            ok(
                msg,
                dados,
                foco("mapa", None, Alvo::Dispositivo { id: rid }),
                true,
            )
        }
        Comando::LaboratorioSalvar { .. }
        | Comando::LaboratorioAbrir { .. }
        | Comando::LaboratorioImportar { .. }
        | Comando::LaboratorioExportar { .. }
        | Comando::Desfazer => Err("comando tratado pelo servidor".into()),
        Comando::DispositivoAdicionar { tipo, nome, x, y } => {
            let t = tipo_dispositivo(&tipo).ok_or_else(|| {
                let ids: Vec<_> = catalogo::DISPOSITIVOS.iter().map(|t| t.id).collect();
                format!(
                    "tipo de dispositivo '{tipo}' não existe; tipos: {}",
                    ids.join(", ")
                )
            })?;
            let id = lab.proximo_id(t.prefixo);
            let (px, py) = posicao_livre_mapa(lab);
            let d = Dispositivo {
                id: id.clone(),
                tipo: t.id.into(),
                nome: nome.unwrap_or_else(|| id.clone()),
                x: x.unwrap_or(px),
                y: y.unwrap_or(py),
                rede: RedeDispositivo::default(),
                codigo: None,
            };
            lab.dispositivos.push(d);
            rede::atualizar(lab);
            let d = lab.dispositivo(&id).unwrap();
            ok(
                format!("{} adicionado ({})", d.nome, t.nome),
                serde_json::to_value(d).unwrap(),
                foco("mapa", None, Alvo::Dispositivo { id }),
                true,
            )
        }
        Comando::DispositivoEditar { id, nome, x, y } => {
            let d = lab
                .dispositivo_mut(&id)
                .ok_or_else(|| format!("dispositivo '{id}' não existe"))?;
            if let Some(n) = nome {
                d.nome = n;
            }
            if let Some(x) = x {
                d.x = x;
            }
            if let Some(y) = y {
                d.y = y;
            }
            let v = serde_json::to_value(&*d).unwrap();
            ok(
                format!("{} editado", id),
                v,
                foco("mapa", None, Alvo::Dispositivo { id }),
                true,
            )
        }
        Comando::DispositivoRemover { id } => {
            if lab.dispositivo(&id).is_none() {
                return Err(format!("dispositivo '{id}' não existe"));
            }
            lab.dispositivos.retain(|d| d.id != id);
            lab.pecas.retain(|p| p.dispositivo != id);
            lab.fios.retain(|f| f.dispositivo != id);
            lab.links.retain(|l| l.a != id && l.b != id);
            rede::atualizar(lab);
            ok(
                format!("{id} removido"),
                json!({ "id": id }),
                foco("mapa", None, Alvo::Dispositivo { id }),
                true,
            )
        }
        Comando::DispositivoClonar { id, quantidade } => {
            let original = lab
                .dispositivo(&id)
                .cloned()
                .ok_or_else(|| format!("dispositivo '{id}' não existe"))?;
            let t = tipo_dispositivo(&original.tipo).unwrap();
            let n = quantidade.unwrap_or(1).clamp(1, 100);
            let pecas: Vec<Peca> = lab
                .pecas
                .iter()
                .filter(|p| p.dispositivo == id)
                .cloned()
                .collect();
            let fios: Vec<Fio> = lab
                .fios
                .iter()
                .filter(|f| f.dispositivo == id)
                .cloned()
                .collect();
            let links: Vec<Link> = lab
                .links
                .iter()
                .filter(|l| l.a == id || l.b == id)
                .cloned()
                .collect();
            let mut novos = vec![];
            for i in 0..n {
                let novo_id = lab.proximo_id(t.prefixo);
                let (px, py) = posicao_livre_mapa(lab);
                lab.dispositivos.push(Dispositivo {
                    id: novo_id.clone(),
                    nome: format!("{}-{:02}", original.nome, i + 2),
                    x: px,
                    y: py,
                    rede: RedeDispositivo {
                        mac: None,
                        ip: None,
                        ip_fixo: false,
                        ..original.rede.clone()
                    },
                    ..original.clone()
                });
                let mut mapa_ids = BTreeMap::new();
                for p in &pecas {
                    let pid = lab.proximo_id(&p.tipo);
                    mapa_ids.insert(p.id.clone(), pid.clone());
                    lab.pecas.push(Peca {
                        id: pid,
                        dispositivo: novo_id.clone(),
                        ..p.clone()
                    });
                }
                let troca = |s: &str| match s.split_once(':') {
                    Some((dono, pino)) => match mapa_ids.get(dono) {
                        Some(n) => format!("{n}:{pino}"),
                        None => s.to_string(),
                    },
                    None => s.to_string(),
                };
                for f in &fios {
                    let fid = lab.proximo_id("fio");
                    let (de, para) = (troca(&f.de), troca(&f.para));
                    lab.fios.push(Fio {
                        id: fid,
                        dispositivo: novo_id.clone(),
                        de,
                        para,
                        cor: f.cor.clone(),
                    });
                }
                for l in &links {
                    let lid = lab.proximo_id("link");
                    let outro = if l.a == id { l.b.clone() } else { l.a.clone() };
                    lab.links.push(Link {
                        id: lid,
                        a: novo_id.clone(),
                        b: outro,
                        meio: l.meio,
                    });
                }
                novos.push(novo_id);
            }
            rede::atualizar(lab);
            let ultimo = novos.last().cloned().unwrap();
            ok(
                format!("{n} cópia(s) de {id}: {}", novos.join(", ")),
                json!({ "novos": novos }),
                foco("mapa", None, Alvo::Dispositivo { id: ultimo }),
                true,
            )
        }
        Comando::PecaAdicionar {
            dispositivo,
            tipo,
            x,
            y,
            rotacao,
            encaixe,
            propriedades,
        } => {
            let d = lab
                .dispositivo(&dispositivo)
                .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
            if !tipo_dispositivo(&d.tipo).is_some_and(|t| t.bancada) {
                return Err(format!(
                    "'{dispositivo}' não tem bancada; peças vão em microcontroladores"
                ));
            }
            let t = tipo_peca(&tipo).ok_or_else(|| {
                let ids: Vec<_> = catalogo::PECAS.iter().map(|t| t.id).collect();
                format!(
                    "tipo de peça '{tipo}' não existe; tipos: {}",
                    ids.join(", ")
                )
            })?;
            let encaixe = validar_encaixe(t, &encaixe.unwrap_or_default())?;
            let mut props = t
                .propriedades_padrao()
                .as_object()
                .cloned()
                .unwrap_or_default();
            for (k, v) in propriedades.unwrap_or_default() {
                props.insert(k, v);
            }
            let id = lab.proximo_id(t.id);
            let (px, py) = posicao_livre_bancada(lab, &dispositivo);
            let p = Peca {
                id: id.clone(),
                dispositivo: dispositivo.clone(),
                tipo: t.id.into(),
                x: x.unwrap_or(px),
                y: y.unwrap_or(py),
                rotacao: rotacao.unwrap_or(0),
                propriedades: props,
                encaixe,
            };
            let v = serde_json::to_value(&p).unwrap();
            lab.pecas.push(p);
            ok(
                format!("{} adicionado na bancada de {dispositivo}", t.nome),
                v,
                foco("bancada", Some(&dispositivo), Alvo::Peca { id }),
                true,
            )
        }
        Comando::PecaEditar {
            id,
            x,
            y,
            rotacao,
            encaixe,
            propriedades,
        } => {
            let tipo = lab
                .peca(&id)
                .map(|p| p.tipo.clone())
                .ok_or_else(|| format!("peça '{id}' não existe"))?;
            let t = tipo_peca(&tipo).unwrap();
            let encaixe = match encaixe {
                Some(e) => Some(validar_encaixe(t, &e)?),
                None => None,
            };
            let p = lab.peca_mut(&id).unwrap();
            if let Some(x) = x {
                p.x = x;
            }
            if let Some(y) = y {
                p.y = y;
            }
            if let Some(r) = rotacao {
                p.rotacao = r;
            }
            if let Some(e) = encaixe {
                p.encaixe = e;
            }
            for (k, v) in propriedades.unwrap_or_default() {
                p.propriedades.insert(k, v);
            }
            let disp = p.dispositivo.clone();
            let v = serde_json::to_value(&*p).unwrap();
            ok(
                format!("{id} editada"),
                v,
                foco("bancada", Some(&disp), Alvo::Peca { id }),
                true,
            )
        }
        Comando::PecaRemover { id } => {
            let disp = lab
                .peca(&id)
                .map(|p| p.dispositivo.clone())
                .ok_or_else(|| format!("peça '{id}' não existe"))?;
            lab.pecas.retain(|p| p.id != id);
            let prefixo = format!("{id}:");
            lab.fios
                .retain(|f| !f.de.starts_with(&prefixo) && !f.para.starts_with(&prefixo));
            ok(
                format!("{id} removida (e os fios ligados a ela)"),
                json!({ "id": id }),
                foco("bancada", Some(&disp), Alvo::Peca { id }),
                true,
            )
        }
        Comando::FioLigar {
            dispositivo,
            de,
            para,
            cor,
        } => {
            let d = lab
                .dispositivo(&dispositivo)
                .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
            if !tipo_dispositivo(&d.tipo).is_some_and(|t| t.bancada) {
                return Err(format!("'{dispositivo}' não tem bancada"));
            }
            let de = ponto(lab, &dispositivo, &de)?;
            let para = ponto(lab, &dispositivo, &para)?;
            if de == para {
                return Err("as duas pontas do fio são o mesmo ponto".into());
            }
            let cor = cor.unwrap_or_else(|| cor_padrao(lab, &de, &para));
            let id = lab.proximo_id("fio");
            let f = Fio {
                id: id.clone(),
                dispositivo: dispositivo.clone(),
                de: de.clone(),
                para: para.clone(),
                cor,
            };
            let v = serde_json::to_value(&f).unwrap();
            lab.fios.push(f);
            ok(
                format!("fio {de} → {para}"),
                v,
                foco("bancada", Some(&dispositivo), Alvo::Fio { id }),
                true,
            )
        }
        Comando::FioRemover { id } => {
            let disp = lab
                .fios
                .iter()
                .find(|f| f.id == id)
                .map(|f| f.dispositivo.clone())
                .ok_or_else(|| format!("fio '{id}' não existe"))?;
            lab.fios.retain(|f| f.id != id);
            ok(
                format!("{id} removido"),
                json!({ "id": id }),
                foco("bancada", Some(&disp), Alvo::Fio { id }),
                true,
            )
        }
        Comando::RedeConectar { a, b, meio } => {
            if a == b {
                return Err("não dá para ligar um dispositivo nele mesmo".into());
            }
            let ta = lab
                .dispositivo(&a)
                .map(|d| d.tipo.clone())
                .ok_or_else(|| format!("dispositivo '{a}' não existe"))?;
            let tb = lab
                .dispositivo(&b)
                .map(|d| d.tipo.clone())
                .ok_or_else(|| format!("dispositivo '{b}' não existe"))?;
            if lab
                .links
                .iter()
                .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
            {
                return Err(format!("{a} e {b} já estão ligados"));
            }
            let cat = |t: &str| tipo_dispositivo(t).map(|x| x.categoria);
            let meio = meio.unwrap_or_else(|| {
                let sem_fio =
                    |t: &str| matches!(cat(t), Some(Categoria::Microcontrolador)) || t == "celular";
                if (ta == "roteador-wifi" && sem_fio(&tb))
                    || (tb == "roteador-wifi" && sem_fio(&ta))
                {
                    Meio::Wifi
                } else {
                    Meio::Cabo
                }
            });
            let id = lab.proximo_id("link");
            lab.links.push(Link {
                id: id.clone(),
                a: a.clone(),
                b: b.clone(),
                meio,
            });
            rede::atualizar(lab);
            let ips: Value = lab
                .dispositivos
                .iter()
                .filter(|d| d.id == a || d.id == b)
                .map(|d| (d.id.clone(), json!(d.rede.ip)))
                .collect::<Map<_, _>>()
                .into();
            let m = if meio == Meio::Wifi { "Wi-Fi" } else { "cabo" };
            ok(
                format!("{a} ↔ {b} por {m}"),
                json!({ "id": id, "ips": ips }),
                foco("mapa", None, Alvo::Link { id }),
                true,
            )
        }
        Comando::RedeDesconectar { id } => {
            if !lab.links.iter().any(|l| l.id == id) {
                return Err(format!("link '{id}' não existe"));
            }
            lab.links.retain(|l| l.id != id);
            rede::atualizar(lab);
            ok(
                format!("{id} desfeito"),
                json!({ "id": id }),
                foco("mapa", None, Alvo::Link { id }),
                true,
            )
        }
        Comando::RedeConfigurar {
            dispositivo,
            modo,
            ip,
        } => {
            let d = lab
                .dispositivo_mut(&dispositivo)
                .ok_or_else(|| format!("dispositivo '{dispositivo}' não existe"))?;
            if let Some(m) = modo {
                d.rede.modo = m;
            }
            match ip.as_deref() {
                None => {}
                Some("") | Some("dhcp") => {
                    d.rede.ip_fixo = false;
                }
                Some(novo) => {
                    let partes: Vec<_> = novo.split('.').collect();
                    if partes.len() != 4 || partes.iter().any(|p| p.parse::<u8>().is_err()) {
                        return Err(format!("IP '{novo}' inválido"));
                    }
                    d.rede.ip = Some(novo.to_string());
                    d.rede.ip_fixo = true;
                }
            }
            rede::atualizar(lab);
            let d = lab.dispositivo(&dispositivo).unwrap();
            ok(
                format!(
                    "rede de {dispositivo}: {:?}, IP {}",
                    d.rede.modo,
                    d.rede.ip.clone().unwrap_or("—".into())
                ),
                serde_json::to_value(&d.rede).unwrap(),
                foco("mapa", None, Alvo::Dispositivo { id: dispositivo }),
                true,
            )
        }
        Comando::VistaMostrar { vista, dispositivo } => {
            let v: &'static str = match vista.as_str() {
                "mapa" => "mapa",
                "bancada" => "bancada",
                _ => return Err("vista deve ser 'mapa' ou 'bancada'".into()),
            };
            if v == "bancada" {
                let id = dispositivo
                    .as_deref()
                    .ok_or("informe o dispositivo da bancada")?;
                let d = lab
                    .dispositivo(id)
                    .ok_or_else(|| format!("dispositivo '{id}' não existe"))?;
                if !tipo_dispositivo(&d.tipo).is_some_and(|t| t.bancada) {
                    return Err(format!("'{id}' não tem bancada"));
                }
            }
            ok(
                format!("mostrando {v}"),
                json!({}),
                foco(v, dispositivo.as_deref(), Alvo::Nenhum),
                false,
            )
        }
        Comando::Dizer { texto } => ok(
            texto.clone(),
            json!({}),
            foco("atual", None, Alvo::Nenhum),
            false,
        ),
        // Execução do firmware: quem guarda as sessões é o servidor (crate `execucao`).
        Comando::FirmwareCarregar { .. }
        | Comando::Compilar { .. }
        | Comando::Executar { .. }
        | Comando::Pausar { .. }
        | Comando::Reiniciar { .. }
        | Comando::SerialLer { .. }
        | Comando::SerialEscrever { .. }
        | Comando::SerialEsperar { .. }
        | Comando::PinoLer { .. }
        | Comando::PinoDefinir { .. }
        | Comando::PecaAjustar { .. }
        | Comando::TelaCapturar { .. }
        | Comando::ExecucaoEstado { .. } => Err("comando de execução tratado pelo servidor".into()),
    }
}
