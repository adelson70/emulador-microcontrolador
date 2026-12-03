//! Traduz a saída do compilador em dicas em pt-BR (E1, E2, E3 de docs/10).
//!
//! Tudo aqui é função pura sobre texto: `dicas` recebe a saída do arduino-cli e devolve o que
//! fazer. As saídas reais usadas nos testes ficam em `compilar/testes/saidas/`.

use crate::nucleo::Nucleo;
use std::path::Path;

/// Gravidade de uma linha do compilador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravidade {
    Erro,
    Aviso,
    Nota,
}

/// Uma mensagem `arquivo:linha:coluna: erro: texto` do g++.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensagem {
    pub gravidade: Gravidade,
    pub arquivo: String,
    pub linha: u32,
    pub coluna: Option<u32>,
    pub texto: String,
}

/// Uma dica: o que aconteceu e o que fazer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dica {
    /// Identificador estável (testes, interface, MCP).
    pub codigo: &'static str,
    pub titulo: String,
    pub explicacao: String,
    /// Trecho de código ou comando que resolve.
    pub correcao: Option<String>,
    pub arquivo: Option<String>,
    pub linha: Option<u32>,
}

impl Dica {
    /// Texto para o terminal.
    pub fn formatar(&self) -> String {
        let mut s = String::new();
        if let (Some(a), Some(l)) = (&self.arquivo, self.linha) {
            s.push_str(&format!("{a}:{l}: "));
        }
        s.push_str(&self.titulo);
        s.push('\n');
        s.push_str("  ");
        s.push_str(&self.explicacao);
        if let Some(c) = &self.correcao {
            for linha in c.lines() {
                s.push_str("\n    ");
                s.push_str(linha);
            }
        }
        s
    }
}

/// O que as regras precisam saber além do texto.
#[derive(Default, Clone, Copy)]
pub struct Contexto<'a> {
    /// Núcleo usado na compilação.
    pub nucleo: Option<&'a Nucleo>,
    /// Pasta do sketch, para procurar arquivos com outra caixa.
    pub pasta_sketch: Option<&'a Path>,
}

/// Extrai as mensagens do g++ (`arquivo:linha:coluna: error: texto`). Aceita caminhos do Windows
/// (`C:\...`), cujo `:` não é separador.
pub fn extrair_mensagens(saida: &str) -> Vec<Mensagem> {
    saida.lines().filter_map(mensagem_da_linha).collect()
}

fn mensagem_da_linha(linha: &str) -> Option<Mensagem> {
    const MARCAS: [(&str, Gravidade); 4] = [
        (": fatal error: ", Gravidade::Erro),
        (": error: ", Gravidade::Erro),
        (": warning: ", Gravidade::Aviso),
        (": note: ", Gravidade::Nota),
    ];
    let (pos, marca, gravidade) = MARCAS
        .iter()
        .filter_map(|(m, g)| linha.find(m).map(|p| (p, *m, *g)))
        .min_by_key(|(p, _, _)| *p)?;
    let prefixo = &linha[..pos];
    let texto = linha[pos + marca.len()..].trim().to_string();
    // `caminho:linha:coluna` ou `caminho:linha`; separa da direita.
    let mut partes = prefixo.rsplitn(3, ':');
    let ultimo = partes.next()?;
    let penultimo = partes.next();
    let resto = partes.next();
    let (arquivo, num_linha, coluna) = match (resto, penultimo) {
        (Some(arq), Some(l)) => (arq, l.parse::<u32>().ok()?, ultimo.parse::<u32>().ok()),
        _ => (penultimo?, ultimo.parse::<u32>().ok()?, None),
    };
    // `C:\x.ino:3` : sem `resto`, `penultimo` é só "C" ou o caminho inteiro; exige caminho útil.
    if arquivo.trim().is_empty() {
        return None;
    }
    Some(Mensagem {
        gravidade,
        arquivo: arquivo.trim().to_string(),
        linha: num_linha,
        coluna,
        texto,
    })
}

/// Cabeçalhos do núcleo e de bibliotecas que vêm com ele; servem para achar `<arduino.h>`.
const CABECALHOS_CONHECIDOS: &[&str] = &[
    "Arduino.h",
    "Wire.h",
    "SPI.h",
    "Servo.h",
    "EEPROM.h",
    "SoftwareSerial.h",
    "Stepper.h",
    "LiquidCrystal.h",
    "SD.h",
    "WiFi.h",
    "WiFiClient.h",
    "WiFiClientSecure.h",
    "WiFiUdp.h",
    "WebServer.h",
    "HTTPClient.h",
    "FS.h",
    "SPIFFS.h",
    "LittleFS.h",
    "Preferences.h",
    "BluetoothSerial.h",
    "ESPmDNS.h",
    "DNSServer.h",
    "ArduinoOTA.h",
    "Update.h",
];

/// Cabeçalho de biblioteca de terceiros → nome no gerenciador de bibliotecas do Arduino.
const BIBLIOTECAS: &[(&str, &str)] = &[
    ("DHT.h", "DHT sensor library"),
    ("Adafruit_Sensor.h", "Adafruit Unified Sensor"),
    ("Adafruit_GFX.h", "Adafruit GFX Library"),
    ("Adafruit_SSD1306.h", "Adafruit SSD1306"),
    ("Adafruit_NeoPixel.h", "Adafruit NeoPixel"),
    ("Adafruit_MPU6050.h", "Adafruit MPU6050"),
    ("ArduinoJson.h", "ArduinoJson"),
    ("PubSubClient.h", "PubSubClient"),
    ("LiquidCrystal_I2C.h", "LiquidCrystal I2C"),
    ("NTPClient.h", "NTPClient"),
    ("OneWire.h", "OneWire"),
    ("DallasTemperature.h", "DallasTemperature"),
    ("ESP32Servo.h", "ESP32Servo"),
    ("FastLED.h", "FastLED"),
    ("IRremote.h", "IRremote"),
    ("TFT_eSPI.h", "TFT_eSPI"),
];

fn mesma_caixa_errada<'a>(
    cabecalho: &str,
    lista: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    lista
        .into_iter()
        .find(|c| c.eq_ignore_ascii_case(cabecalho) && *c != cabecalho)
}

/// Dicas para a saída de uma compilação que falhou (ou avisos de uma que passou).
pub fn dicas(saida: &str, ctx: &Contexto) -> Vec<Dica> {
    let mut dicas: Vec<Dica> = Vec::new();
    let ja = |d: Dica, dicas: &mut Vec<Dica>| {
        // Um mesmo problema aparece em várias linhas; mostra uma vez por (código, título).
        if !dicas
            .iter()
            .any(|x| x.codigo == d.codigo && x.titulo == d.titulo)
        {
            dicas.push(d);
        }
    };
    let migracao_vale = ctx.nucleo.is_none_or(|n| n.arquitetura == "esp32");

    for m in extrair_mensagens(saida) {
        if m.gravidade != Gravidade::Erro {
            continue;
        }
        let local = (Some(m.arquivo.clone()), Some(m.linha));
        if let Some(h) = m
            .texto
            .strip_suffix(": No such file or directory")
            .map(str::trim)
        {
            ja(dica_include(h, ctx, local.clone()), &mut dicas);
            continue;
        }
        if migracao_vale {
            if let Some(d) = dica_migracao(&m.texto, ctx, local.clone()) {
                ja(d, &mut dicas);
                continue;
            }
        }
        if let Some(d) = dica_geral(&m.texto, local) {
            ja(d, &mut dicas);
        }
    }

    if saida.contains("will not fit in region")
        || saida.contains("overflowed by")
        || saida.contains("Sketch too big")
        || saida.contains("text section exceeds available space")
    {
        ja(
            Dica {
                codigo: "memoria-estourou",
                titulo: "O programa não cabe na memória da placa".into(),
                explicacao:
                    "O ligador estourou a flash ou a RAM. Reduza o código, as strings e as \
                    bibliotecas; no ESP32, escolha um esquema de partição maior."
                        .into(),
                correcao: Some("esp32: --fqbn esp32:esp32:esp32:PartitionScheme=huge_app".into()),
                arquivo: None,
                linha: None,
            },
            &mut dicas,
        );
    }
    if saida.contains("Invalid FQBN")
        || saida.contains("Unknown FQBN")
        || saida.contains("Error resolving FQBN")
    {
        ja(
            Dica {
                codigo: "fqbn-invalido",
                titulo: "Placa (FQBN) desconhecida".into(),
                explicacao: "O FQBN tem a forma pacote:arquitetura:placa e a placa precisa existir \
                    no núcleo instalado."
                    .into(),
                correcao: Some(
                    "exemplos: arduino:avr:uno, arduino:avr:nano, esp32:esp32:esp32, esp32:esp32:esp32s3, rp2040:rp2040:rpipico"
                        .into(),
                ),
                arquivo: None,
                linha: None,
            },
            &mut dicas,
        );
    }
    if saida.contains("main file missing from sketch") || saida.contains("no valid sketch found") {
        ja(
            Dica {
                codigo: "sketch-sem-arquivo-principal",
                titulo: "Não achei o arquivo principal do sketch".into(),
                explicacao: "O arduino-cli exige que o .ino tenha o mesmo nome da pasta (pasta \
                    `blink/` com `blink.ino`)."
                    .into(),
                correcao: None,
                arquivo: None,
                linha: None,
            },
            &mut dicas,
        );
    }
    dicas
}

fn dica_include(
    cabecalho: &str,
    ctx: &Contexto,
    (arquivo, linha): (Option<String>, Option<u32>),
) -> Dica {
    let nome = cabecalho;
    // 1. Caixa errada num cabeçalho conhecido (núcleo ou biblioteca famosa).
    let conhecidos = CABECALHOS_CONHECIDOS
        .iter()
        .copied()
        .chain(BIBLIOTECAS.iter().map(|(h, _)| *h));
    if let Some(certo) = mesma_caixa_errada(nome, conhecidos) {
        return dica_caixa(nome, certo, arquivo, linha);
    }
    // 2. Caixa errada num arquivo da própria pasta do sketch.
    if let Some(certo) = ctx
        .pasta_sketch
        .and_then(|p| achar_ignorando_caixa(p, nome))
    {
        if certo != nome {
            return dica_caixa(nome, &certo, arquivo, linha);
        }
    }
    // 3. Biblioteca de terceiros conhecida.
    if let Some((_, lib)) = BIBLIOTECAS.iter().find(|(h, _)| *h == nome) {
        return Dica {
            codigo: "biblioteca-faltando",
            titulo: format!("Falta a biblioteca «{lib}» (#include <{nome}>)"),
            explicacao:
                "A biblioteca não está instalada no ambiente isolado deste núcleo. Instale \
                pelo gerenciador (o emulador baixa só o que você pedir) ou coloque a pasta dela em \
                `libraries/` ao lado do sketch."
                    .into(),
            correcao: Some(format!(
                "emulador-mcu compilar <pasta> --biblioteca \"{lib}\""
            )),
            arquivo,
            linha,
        };
    }
    // 4. Desconhecido: pode ser biblioteca ou arquivo seu que faltou.
    Dica {
        codigo: "include-nao-encontrado",
        titulo: format!("Não achei «{nome}»"),
        explicacao: format!(
            "Se for um arquivo seu, ele precisa estar na pasta do sketch (ou em `src/`) com o \
             nome exato, respeitando maiúsculas e minúsculas. Se for de uma biblioteca, descubra \
             o nome dela no gerenciador de bibliotecas do Arduino e passe em --biblioteca. \
             Procure por «{}».",
            nome.trim_end_matches(".h")
        ),
        correcao: Some(
            "emulador-mcu compilar <pasta> --biblioteca \"<nome da biblioteca>\"".into(),
        ),
        arquivo,
        linha,
    }
}

fn dica_caixa(escrito: &str, certo: &str, arquivo: Option<String>, linha: Option<u32>) -> Dica {
    Dica {
        codigo: "include-caixa-errada",
        titulo: format!("Maiúsculas e minúsculas: «{escrito}» deveria ser «{certo}»"),
        explicacao: "Linux e macOS diferenciam maiúsculas de minúsculas em nomes de arquivo; o \
            Windows não, então o erro só aparece em outros sistemas. Corrija o #include para o \
            projeto funcionar em qualquer lugar."
            .into(),
        correcao: Some(format!("#include <{certo}>")),
        arquivo,
        linha,
    }
}

/// Procura (até 3 níveis) um arquivo cujo caminho relativo bate com `cabecalho` ignorando a caixa.
/// Devolve o caminho como está no disco, relativo à pasta do sketch, com `/`.
fn achar_ignorando_caixa(pasta: &Path, cabecalho: &str) -> Option<String> {
    fn varrer(raiz: &Path, atual: &Path, nivel: u8, alvo: &str, achou: &mut Option<String>) {
        let Ok(entradas) = std::fs::read_dir(atual) else {
            return;
        };
        for e in entradas.flatten() {
            let p = e.path();
            if p.is_dir() {
                if nivel < 3 && e.file_name() != "build" && e.file_name() != ".git" {
                    varrer(raiz, &p, nivel + 1, alvo, achou);
                }
            } else if let Ok(rel) = p.strip_prefix(raiz) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                // O cabeçalho pode vir com subpasta ("util/x.h") ou só o nome ("x.h").
                if rel.eq_ignore_ascii_case(alvo)
                    || rel
                        .to_ascii_lowercase()
                        .ends_with(&format!("/{}", alvo.to_ascii_lowercase()))
                {
                    let certo = rel
                        .get(rel.len() - alvo.len()..)
                        .unwrap_or(&rel)
                        .to_string();
                    if achou.is_none() {
                        *achou = Some(certo);
                    }
                }
            }
        }
    }
    let mut achou = None;
    varrer(pasta, pasta, 0, &cabecalho.replace('\\', "/"), &mut achou);
    achou
}

/// Erros comuns de C++ em linguagem de gente (E3).
fn dica_geral(texto: &str, (arquivo, linha): (Option<String>, Option<u32>)) -> Option<Dica> {
    let (codigo, titulo, explicacao) = if texto.starts_with("expected ';' before") {
        (
            "falta-ponto-e-virgula",
            "Falta um ponto e vírgula (;)".to_string(),
            "O compilador só percebe no início do que vem depois. Olhe o fim desta linha e o da \
             linha de cima."
                .to_string(),
        )
    } else if let Some(nome) = texto
        .strip_prefix('\'')
        .and_then(|r| r.split_once("' was not declared in this scope"))
        .map(|(n, _)| n)
    {
        let sugestao = texto
            .split_once("did you mean '")
            .and_then(|(_, r)| r.split_once('\''))
            .map(|(s, _)| format!(" Quis dizer «{s}»?"))
            .unwrap_or_default();
        (
            "nao-declarado",
            format!("«{nome}» não existe neste ponto"),
            format!(
                "Erro de digitação (maiúsculas e minúsculas contam: `Serial`, não `serial`), \
                 falta um #include ou a declaração está depois do uso.{sugestao}"
            ),
        )
    } else if let Some(nome) = texto
        .strip_prefix('\'')
        .and_then(|r| r.split_once("' does not name a type"))
        .map(|(n, _)| n)
    {
        (
            "tipo-desconhecido",
            format!("«{nome}» não é um tipo conhecido"),
            "Provavelmente falta o #include da biblioteca que define esse tipo, ou o nome está \
             escrito diferente."
                .to_string(),
        )
    } else {
        return None;
    };
    Some(Dica {
        codigo,
        titulo,
        explicacao,
        correcao: None,
        arquivo,
        linha,
    })
}

/// Dicas de migração do núcleo ESP32 2.x → 3.x (E1).
fn dica_migracao(
    texto: &str,
    ctx: &Contexto,
    (arquivo, linha): (Option<String>, Option<u32>),
) -> Option<Dica> {
    let nao_declarada = texto
        .strip_prefix('\'')
        .and_then(|r| r.split_once("' was not declared"))
        .map(|(nome, _)| nome);
    let versao_antiga = "emulador-mcu compilar <pasta> --nucleo-versao 2.0.17".to_string();
    let aviso_versao = match ctx.nucleo {
        Some(n) => format!(" (núcleo em uso: {n})"),
        None => String::new(),
    };
    let (codigo, titulo, correcao): (&'static str, &str, String) = match nao_declarada {
        Some("ledcSetup") | Some("ledcAttachPin") => (
            "esp32-3x-ledc",
            "ledcSetup/ledcAttachPin não existem no núcleo ESP32 3.x",
            "// antes (2.x):\nledcSetup(canal, freq, bits);\nledcAttachPin(pino, canal);\nledcWrite(canal, duty);\n// depois (3.x):\nledcAttach(pino, freq, bits);\nledcWrite(pino, duty);   // agora recebe o PINO".into(),
        ),
        Some("ledcDetachPin") => (
            "esp32-3x-ledc",
            "ledcDetachPin não existe no núcleo ESP32 3.x",
            "ledcDetach(pino);".into(),
        ),
        Some("timerAlarmWrite") | Some("timerAlarmEnable") | Some("timerAlarmDisable") => (
            "esp32-3x-timer",
            "timerAlarmWrite/timerAlarmEnable foram trocadas no núcleo ESP32 3.x",
            "timerAlarm(timer, ticks, true /*repetir*/, 0);".into(),
        ),
        _ if texto.contains("too many arguments to function") && texto.contains("timerBegin(") => (
            "esp32-3x-timer",
            "timerBegin mudou no núcleo ESP32 3.x",
            "// antes: timerBegin(0, 80, true);\n// depois: só a frequência do contador, em Hz\nhw_timer_t *timer = timerBegin(1000000);   // 1 MHz".into(),
        ),
        _ if texto.contains("too many arguments to function")
            && texto.contains("timerAttachInterrupt(") =>
        {
            (
                "esp32-3x-timer",
                "timerAttachInterrupt perdeu o último argumento no núcleo ESP32 3.x",
                "// antes: timerAttachInterrupt(timer, &onTimer, true);\ntimerAttachInterrupt(timer, &onTimer);".into(),
            )
        }
        _ if texto.contains("esp_task_wdt_config_t") => (
            "esp32-3x-watchdog",
            "esp_task_wdt_init passou a receber uma estrutura no núcleo ESP32 3.x",
            "esp_task_wdt_config_t cfg = { .timeout_ms = 5000, .idle_core_mask = 0, .trigger_panic = true };\nesp_task_wdt_init(&cfg);".into(),
        ),
        _ => return None,
    };
    Some(Dica {
        codigo,
        titulo: format!("{titulo}{aviso_versao}"),
        explicacao:
            "Este sketch usa a API do núcleo ESP32 2.x. Ou você adapta o código, ou fixa o \
            núcleo antigo para este projeto."
                .into(),
        correcao: Some(format!(
            "{correcao}\n// ou manter o código: {versao_antiga}"
        )),
        arquivo,
        linha,
    })
}

/// Confere os `#include` dos arquivos do sketch **antes** de compilar e avisa de caixa errada, que
/// funciona no Windows e quebra no Linux (docs/11). Não precisa do compilador.
pub fn verificar_includes(pasta: &Path) -> Vec<Dica> {
    let mut avisos = Vec::new();
    let mut arquivos = Vec::new();
    listar_fontes(pasta, 0, &mut arquivos);
    for arq in arquivos {
        let Ok(texto) = std::fs::read_to_string(&arq) else {
            continue;
        };
        let nome_arq = arq
            .strip_prefix(pasta)
            .unwrap_or(&arq)
            .to_string_lossy()
            .replace('\\', "/");
        for (i, l) in texto.lines().enumerate() {
            let Some(resto) = l.trim_start().strip_prefix('#') else {
                continue;
            };
            let Some(resto) = resto.trim_start().strip_prefix("include") else {
                continue;
            };
            let resto = resto.trim_start();
            let (abre, fecha) = match resto.chars().next() {
                Some('<') => ('<', '>'),
                Some('"') => ('"', '"'),
                _ => continue,
            };
            let Some(fim) = resto[1..].find(fecha) else {
                continue;
            };
            let cab = &resto[1..1 + fim];
            let certo = if abre == '<' {
                mesma_caixa_errada(
                    cab,
                    CABECALHOS_CONHECIDOS
                        .iter()
                        .copied()
                        .chain(BIBLIOTECAS.iter().map(|(h, _)| *h)),
                )
                .map(str::to_string)
            } else {
                // Local: existe exatamente com essa caixa? Se não, existe com outra?
                let existe_exato = arq
                    .parent()
                    .map(|p| p.join(cab))
                    .is_some_and(|p| existe_com_caixa_exata(&p))
                    || existe_com_caixa_exata(&pasta.join(cab))
                    || existe_com_caixa_exata(&pasta.join("src").join(cab));
                if existe_exato {
                    None
                } else {
                    achar_ignorando_caixa(pasta, cab)
                }
            };
            if let Some(certo) = certo.filter(|c| c != cab) {
                let mut d = dica_caixa(cab, &certo, Some(nome_arq.clone()), Some(i as u32 + 1));
                d.correcao = Some(format!("#include {abre}{certo}{fecha}"));
                avisos.push(d);
            }
        }
    }
    avisos
}

/// `true` se o arquivo existe **com a mesma caixa** no disco (o Windows acharia qualquer uma).
fn existe_com_caixa_exata(caminho: &Path) -> bool {
    let (Some(pai), Some(nome)) = (caminho.parent(), caminho.file_name()) else {
        return false;
    };
    std::fs::read_dir(pai)
        .map(|it| it.flatten().any(|e| e.file_name() == nome))
        .unwrap_or(false)
}

fn listar_fontes(pasta: &Path, nivel: u8, saida: &mut Vec<std::path::PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return;
    };
    for e in entradas.flatten() {
        let p = e.path();
        if p.is_dir() {
            let nome = e.file_name();
            if nivel < 3 && nome != "build" && nome != ".git" && nome != "libraries" {
                listar_fontes(&p, nivel + 1, saida);
            }
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("ino" | "cpp" | "c" | "h" | "hpp" | "pde")
        ) {
            saida.push(p);
        }
    }
}
