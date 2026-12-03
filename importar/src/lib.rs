//! Importadores e exportadores de projetos de outros serviços (D19, O12).
//!
//! Importar:
//! - **Wokwi** (`diagram.json`, pasta do projeto com `sketch.ino` e `libraries.txt`): placa
//!   ESP32, peças, encaixes na protoboard, fios e cores.
//! - **Fritzing** (`.fzz`/`.fz`): vista protoboard — peças do núcleo e de terceiros, furos, fios
//!   (com pontos de dobra), ESP32 pelos nomes do `.fzp`.
//! - **SimulIDE** (`.sim1`/`.simu`): componentes e ligações do circuito (só o formato).
//! - **Arduino IDE** (pasta do sketch, `sketch.yaml`) e **PlatformIO** (`platformio.ini` +
//!   `src/`): placa, framework, bibliotecas e código. Não descrevem circuito: criam um ESP32 vazio.
//! - **Velxio**: pendente (não há formato de projeto documentado publicamente).
//!
//! Exportar ([`exportar`]): `diagram.json` do Wokwi (ida e volta com o importador) e netlist do
//! KiCad.
//!
//! A importação **adiciona** um ESP32 novo ao laboratório com a bancada importada; o que já
//! existia fica. Tudo é criado pelos mesmos comandos da interface e do MCP
//! (`laboratorio::aplicar`), então a validação é a mesma. Se algo der errado no meio, o
//! laboratório não muda.

pub mod arduino;
mod construtor;
pub mod exportar;
pub mod fritzing;
pub mod placas;
pub mod platformio;
pub mod projeto;
pub mod simulide;
pub mod wokwi;
mod zip;

use laboratorio::Laboratorio;
use serde::Serialize;
use std::path::Path;

/// Maior arquivo aceito (diagram.json, sketch, .fzz).
pub const LIMITE_BYTES: u64 = 10 * 1024 * 1024;

/// O que foi lido do disco ou recebido como texto, pronto para converter.
#[derive(Clone, Debug)]
pub enum Fonte {
    Wokwi {
        diagrama: String,
        /// Arquivos de código da pasta (`sketch.ino`, `.cpp`, `.h`): (nome, conteúdo).
        codigo: Vec<(String, String)>,
        /// Linhas do `libraries.txt`.
        bibliotecas: Vec<String>,
        nome: Option<String>,
    },
    Fritzing {
        /// XML do `.fz` (já extraído do `.fzz`).
        fz: String,
        /// XML dos `.fzp` de dentro do `.fzz` (nomes dos pinos das peças de terceiros).
        fzps: Vec<String>,
        nome: Option<String>,
    },
    SimulIde {
        xml: String,
        nome: Option<String>,
    },
    Arduino {
        /// Arquivos do sketch (`.ino` e abas): (nome, conteúdo).
        codigo: Vec<(String, String)>,
        /// Conteúdo do `sketch.yaml`, se houver.
        yaml: Option<String>,
        nome: Option<String>,
    },
    PlatformIo {
        ini: String,
        /// Arquivos de `src/` e `include/`: (caminho relativo, conteúdo).
        codigo: Vec<(String, String)>,
        nome: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PecaImportada {
    /// Id e tipo no projeto de origem (ex.: `led1 (wokwi-led)`).
    pub origem: String,
    /// Peças criadas no laboratório (normalmente uma; o módulo LDR do Wokwi vira LDR + resistor).
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ArquivoCodigo {
    pub arquivo: String,
    pub linhas: usize,
    pub bytes: usize,
}

/// Resultado de uma importação.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Relatorio {
    pub formato: &'static str,
    /// Microcontrolador criado com a bancada importada.
    pub dispositivo: String,
    pub pecas: Vec<PecaImportada>,
    pub fios: usize,
    /// Pernas de peça encaixadas em furos da protoboard.
    pub encaixes: usize,
    /// Peças da origem sem equivalente no catálogo (não entraram).
    pub nao_importadas: Vec<String>,
    /// Ligações ignoradas e outras diferenças.
    pub avisos: Vec<String>,
    /// Código que veio junto. Ainda não é guardado no laboratório (o firmware chega na fase 1).
    pub codigo: Vec<ArquivoCodigo>,
    pub bibliotecas: Vec<String>,
    /// Placa citada no projeto (Arduino IDE, PlatformIO).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placa: Option<String>,
    /// Framework citado no projeto (PlatformIO: `arduino`, `espidf`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
}

impl Relatorio {
    /// Resumo de uma linha (vai na mensagem da ferramenta e na atividade da interface).
    pub fn mensagem(&self) -> String {
        let mut m = format!(
            "{} importado em {}: {} peça(s), {} fio(s), {} encaixe(s) na protoboard",
            self.formato,
            self.dispositivo,
            self.pecas.len(),
            self.fios,
            self.encaixes
        );
        if let Some(p) = &self.placa {
            m += &format!(". Placa do projeto: {p}");
        }
        if !self.nao_importadas.is_empty() {
            m += &format!(
                ". Sem equivalente (não importadas): {}",
                self.nao_importadas.join(", ")
            );
        }
        if !self.avisos.is_empty() {
            m += &format!(". {} aviso(s) em dados.avisos", self.avisos.len());
        }
        if !self.codigo.is_empty() {
            let nomes: Vec<_> = self.codigo.iter().map(|c| c.arquivo.as_str()).collect();
            m += &format!(
                ". Código ({}) lido mas não guardado: o firmware entra na fase 1",
                nomes.join(", ")
            );
        }
        m
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Formato {
    Wokwi,
    Fritzing,
    SimulIde,
    Arduino,
    PlatformIo,
    Auto,
}

fn ler_formato(f: &str) -> Result<Formato, String> {
    match f.trim().to_lowercase().as_str() {
        "wokwi" => Ok(Formato::Wokwi),
        "fritzing" => Ok(Formato::Fritzing),
        "simulide" => Ok(Formato::SimulIde),
        "arduino" | "arduino-ide" | "arduino-cli" => Ok(Formato::Arduino),
        "platformio" | "pio" => Ok(Formato::PlatformIo),
        "auto" | "" => Ok(Formato::Auto),
        "velxio" => Err(
            "Velxio ainda não é suportado: não há formato de projeto documentado publicamente (D19)"
                .into(),
        ),
        outro => Err(format!(
            "formato '{outro}' não suportado; use wokwi, fritzing, simulide, arduino, platformio ou auto"
        )),
    }
}

fn ler_texto(c: &Path) -> Result<String, String> {
    let bytes = ler_bytes(c)?;
    String::from_utf8(bytes).map_err(|_| format!("{} não é texto UTF-8", c.display()))
}

fn ler_bytes(c: &Path) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(c).map_err(|e| format!("não consegui ler {}: {e}", c.display()))?;
    if meta.len() > LIMITE_BYTES {
        return Err(format!(
            "{} tem {} bytes (limite {LIMITE_BYTES})",
            c.display(),
            meta.len()
        ));
    }
    std::fs::read(c).map_err(|e| format!("não consegui ler {}: {e}", c.display()))
}

fn nome_de(c: &Path) -> Option<String> {
    c.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// Lê a pasta de um projeto Wokwi: `diagram.json` + código (`.ino`, `.cpp`, `.c`, `.h`) +
/// `libraries.txt`.
fn ler_pasta_wokwi(pasta: &Path) -> Result<Fonte, String> {
    let diagrama_caminho = pasta.join("diagram.json");
    if !diagrama_caminho.is_file() {
        return Err(format!(
            "a pasta {} não tem diagram.json (projeto Wokwi)",
            pasta.display()
        ));
    }
    let diagrama = ler_texto(&diagrama_caminho)?;
    let mut codigo = vec![];
    let mut bibliotecas = vec![];
    let mut entradas: Vec<_> = std::fs::read_dir(pasta)
        .map_err(|e| format!("não consegui listar {}: {e}", pasta.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    entradas.sort();
    for p in entradas {
        let nome = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if nome.eq_ignore_ascii_case("libraries.txt") {
            bibliotecas = ler_texto(&p)?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_string)
                .collect();
        } else if ["ino", "cpp", "c", "h", "hpp"].contains(&ext.as_str()) {
            codigo.push((nome, ler_texto(&p)?));
        }
    }
    Ok(Fonte::Wokwi {
        diagrama,
        codigo,
        bibliotecas,
        nome: pasta
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_string),
    })
}

fn ler_fzz(c: &Path) -> Result<Fonte, String> {
    let bytes = ler_bytes(c)?;
    let limite = LIMITE_BYTES as usize;
    let (_, fz) =
        zip::extrair(&bytes, |n| n.to_lowercase().ends_with(".fz"), limite)?.ok_or_else(|| {
            format!(
                "{} não tem um .fz dentro (é mesmo um .fzz do Fritzing?)",
                c.display()
            )
        })?;
    let fzps = zip::extrair_todas(&bytes, |n| n.to_lowercase().ends_with(".fzp"), limite, 500)?
        .into_iter()
        .filter_map(|(_, b)| String::from_utf8(b).ok())
        .collect();
    Ok(Fonte::Fritzing {
        fz: String::from_utf8(fz).map_err(|_| "o .fz não é texto UTF-8".to_string())?,
        fzps,
        nome: nome_de(c),
    })
}

const EXT_CODIGO: &[&str] = &["ino", "cpp", "c", "h", "hpp", "cc"];
const MAX_ARQUIVOS_CODIGO: usize = 300;

fn eh_codigo(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXT_CODIGO.contains(&e.to_lowercase().as_str()))
}

/// Arquivos de código de uma pasta. `profundidade` 0 = só a pasta; o nome guardado é o caminho
/// relativo a `base`, com `/`.
fn ler_codigo_pasta(
    pasta: &Path,
    base: &Path,
    profundidade: u32,
    saida: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let mut entradas: Vec<_> = std::fs::read_dir(pasta)
        .map_err(|e| format!("não consegui listar {}: {e}", pasta.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entradas.sort();
    for p in entradas {
        if saida.len() >= MAX_ARQUIVOS_CODIGO {
            break;
        }
        if p.is_dir() {
            if profundidade > 0 {
                ler_codigo_pasta(&p, base, profundidade - 1, saida)?;
            }
        } else if p.is_file() && eh_codigo(&p) {
            let rel = p
                .strip_prefix(base)
                .unwrap_or(&p)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            saida.push((rel, ler_texto(&p)?));
        }
    }
    Ok(())
}

fn tem_ino(pasta: &Path) -> bool {
    std::fs::read_dir(pasta).is_ok_and(|d| {
        d.filter_map(Result::ok).any(|e| {
            e.path().is_file()
                && e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("ino"))
        })
    })
}

/// Pasta de sketch do Arduino: `.ino` e abas na pasta, mais `sketch.yaml`.
fn ler_pasta_arduino(pasta: &Path) -> Result<Fonte, String> {
    let mut codigo = vec![];
    ler_codigo_pasta(pasta, pasta, 0, &mut codigo)?;
    if !codigo
        .iter()
        .any(|(n, _)| n.to_lowercase().ends_with(".ino"))
    {
        return Err(format!(
            "a pasta {} não tem nenhum arquivo .ino (sketch do Arduino IDE)",
            pasta.display()
        ));
    }
    let yaml_caminho = pasta.join("sketch.yaml");
    let yaml = if yaml_caminho.is_file() {
        Some(ler_texto(&yaml_caminho)?)
    } else {
        None
    };
    Ok(Fonte::Arduino {
        codigo,
        yaml,
        nome: nome_da_pasta(pasta),
    })
}

/// Projeto PlatformIO: `platformio.ini` + `src/` e `include/` (até 3 níveis).
fn ler_pasta_platformio(pasta: &Path) -> Result<Fonte, String> {
    let ini_caminho = pasta.join("platformio.ini");
    if !ini_caminho.is_file() {
        return Err(format!(
            "a pasta {} não tem platformio.ini (projeto PlatformIO)",
            pasta.display()
        ));
    }
    let mut codigo = vec![];
    for sub in ["src", "include"] {
        let d = pasta.join(sub);
        if d.is_dir() {
            ler_codigo_pasta(&d, pasta, 3, &mut codigo)?;
        }
    }
    Ok(Fonte::PlatformIo {
        ini: ler_texto(&ini_caminho)?,
        codigo,
        nome: nome_da_pasta(pasta),
    })
}

fn nome_da_pasta(pasta: &Path) -> Option<String> {
    // `Path::new(".")` e caminhos terminados em `..` não têm nome útil.
    std::fs::canonicalize(pasta)
        .ok()
        .as_deref()
        .unwrap_or(pasta)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

fn pasta_de(c: &Path) -> &Path {
    match c.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => p,
        None => Path::new("."),
    }
}

/// Lê a origem da importação. Informe `caminho` (arquivo ou pasta) **ou** `conteudo` (o texto
/// do `diagram.json`, `.fz`, `.sim1`, `platformio.ini` ou `.ino`).
pub fn ler(formato: &str, caminho: Option<&Path>, conteudo: Option<&str>) -> Result<Fonte, String> {
    let formato = ler_formato(formato)?;
    match (caminho, conteudo) {
        (Some(_), Some(_)) => Err("informe caminho ou conteudo, não os dois".into()),
        (None, None) => Err("informe caminho (arquivo ou pasta) ou conteudo (texto)".into()),
        (None, Some(texto)) => ler_texto_conteudo(formato, texto),
        (Some(c), None) => {
            if c.is_dir() {
                return match formato {
                    Formato::Fritzing | Formato::SimulIde => Err(format!(
                        "{} é uma pasta; informe o arquivo (.fzz/.fz do Fritzing, .sim1/.simu do SimulIDE)",
                        c.display()
                    )),
                    Formato::Wokwi => ler_pasta_wokwi(c),
                    Formato::Arduino => ler_pasta_arduino(c),
                    Formato::PlatformIo => ler_pasta_platformio(c),
                    Formato::Auto => {
                        if c.join("diagram.json").is_file() {
                            ler_pasta_wokwi(c)
                        } else if c.join("platformio.ini").is_file() {
                            ler_pasta_platformio(c)
                        } else if tem_ino(c) {
                            ler_pasta_arduino(c)
                        } else {
                            Err(format!(
                                "não reconheci a pasta {}: esperava diagram.json (Wokwi), platformio.ini ou um .ino (Arduino)",
                                c.display()
                            ))
                        }
                    }
                };
            }
            let ext = c
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_lowercase();
            let nome_arquivo = c
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_lowercase();
            let auto = formato == Formato::Auto;
            match (formato, ext.as_str()) {
                (Formato::Wokwi | Formato::Auto, _) if nome_arquivo == "diagram.json" => {
                    // diagram.json dentro da pasta do projeto: traz o código junto.
                    ler_pasta_wokwi(pasta_de(c))
                }
                (Formato::PlatformIo | Formato::Auto, _) if nome_arquivo == "platformio.ini" => {
                    ler_pasta_platformio(pasta_de(c))
                }
                (Formato::Arduino | Formato::Auto, _) if nome_arquivo == "sketch.yaml" => {
                    ler_pasta_arduino(pasta_de(c))
                }
                (Formato::Arduino | Formato::Auto, "ino") => ler_pasta_arduino(pasta_de(c)),
                (Formato::PlatformIo, "ini") => ler_pasta_platformio(pasta_de(c)),
                (Formato::Wokwi | Formato::Auto, "json") => Ok(Fonte::Wokwi {
                    diagrama: ler_texto(c)?,
                    codigo: vec![],
                    bibliotecas: vec![],
                    nome: nome_de(c),
                }),
                (Formato::Fritzing | Formato::Auto, "fzz") => ler_fzz(c),
                (Formato::Fritzing | Formato::Auto, "fz") => Ok(Fonte::Fritzing {
                    fz: ler_texto(c)?,
                    fzps: vec![],
                    nome: nome_de(c),
                }),
                (Formato::SimulIde | Formato::Auto, "sim1" | "simu" | "sim") => {
                    Ok(Fonte::SimulIde {
                        xml: ler_texto(c)?,
                        nome: nome_de(c),
                    })
                }
                (Formato::Wokwi, _) => Err(format!(
                    "{}: para o Wokwi informe o diagram.json (ou a pasta do projeto)",
                    c.display()
                )),
                (Formato::Fritzing, _) => Err(format!(
                    "{}: para o Fritzing informe o arquivo .fzz (ou .fz)",
                    c.display()
                )),
                (Formato::SimulIde, _) => Err(format!(
                    "{}: para o SimulIDE informe o arquivo .sim1 ou .simu",
                    c.display()
                )),
                (Formato::Arduino, _) => Err(format!(
                    "{}: para o Arduino informe a pasta do sketch (ou um .ino / sketch.yaml dela)",
                    c.display()
                )),
                (Formato::PlatformIo, _) => Err(format!(
                    "{}: para o PlatformIO informe a pasta do projeto (ou o platformio.ini)",
                    c.display()
                )),
                (Formato::Auto, _) => {
                    let _ = auto;
                    Err(format!(
                        "não sei importar {}: use diagram.json/pasta do Wokwi, .fzz do Fritzing, .sim1/.simu do SimulIDE, pasta do sketch Arduino ou platformio.ini",
                        c.display()
                    ))
                }
            }
        }
    }
}

fn ler_texto_conteudo(formato: Formato, texto: &str) -> Result<Fonte, String> {
    if texto.len() as u64 > LIMITE_BYTES {
        return Err(format!("conteúdo maior que {LIMITE_BYTES} bytes"));
    }
    let t = texto.trim_start();
    let f = match formato {
        Formato::Auto if t.starts_with('{') => Formato::Wokwi,
        Formato::Auto if t.starts_with('<') && t.contains("itemtype=") => Formato::SimulIde,
        Formato::Auto if t.starts_with('<') => Formato::Fritzing,
        Formato::Auto if t.starts_with('[') => Formato::PlatformIo,
        Formato::Auto => {
            return Err(
                "não reconheci o conteúdo: diagram.json do Wokwi começa com '{', .fz do Fritzing e .sim1 do SimulIDE com '<', platformio.ini com '['; para um sketch use formato 'arduino'"
                    .into(),
            )
        }
        f => f,
    };
    let nome = None;
    Ok(match f {
        Formato::Fritzing => Fonte::Fritzing {
            fz: texto.to_string(),
            fzps: vec![],
            nome,
        },
        Formato::SimulIde => Fonte::SimulIde {
            xml: texto.to_string(),
            nome,
        },
        Formato::PlatformIo => Fonte::PlatformIo {
            ini: texto.to_string(),
            codigo: vec![],
            nome,
        },
        Formato::Arduino => Fonte::Arduino {
            codigo: vec![("sketch.ino".to_string(), texto.to_string())],
            yaml: None,
            nome,
        },
        _ => Fonte::Wokwi {
            diagrama: texto.to_string(),
            codigo: vec![],
            bibliotecas: vec![],
            nome,
        },
    })
}

/// Converte a fonte e **adiciona** ao laboratório um ESP32 novo com a bancada importada. Se der
/// erro, o laboratório fica como estava.
pub fn importar(lab: &mut Laboratorio, fonte: Fonte) -> Result<Relatorio, String> {
    let mut novo = lab.clone();
    let rel = match fonte {
        Fonte::Wokwi {
            diagrama,
            codigo,
            bibliotecas,
            nome,
        } => {
            let mut r = wokwi::importar(&mut novo, &diagrama, nome.as_deref())?;
            r.codigo = construtor::resumo_codigo(&codigo);
            r.bibliotecas = bibliotecas;
            r
        }
        Fonte::Fritzing { fz, fzps, nome } => {
            fritzing::importar(&mut novo, &fz, &fzps, nome.as_deref())?
        }
        Fonte::SimulIde { xml, nome } => simulide::importar(&mut novo, &xml, nome.as_deref())?,
        Fonte::Arduino { codigo, yaml, nome } => {
            arduino::importar(&mut novo, &codigo, yaml.as_deref(), nome.as_deref())?
        }
        Fonte::PlatformIo { ini, codigo, nome } => {
            platformio::importar(&mut novo, &ini, &codigo, nome.as_deref())?
        }
    };
    *lab = novo;
    Ok(rel)
}
