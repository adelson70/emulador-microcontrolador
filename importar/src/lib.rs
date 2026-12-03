//! Importadores de projetos de outros serviços (D19).
//!
//! - **Wokwi** (`diagram.json`, pasta do projeto com `sketch.ino` e `libraries.txt`): placa
//!   ESP32, peças, encaixes na protoboard, fios e cores. Implementado.
//! - **Fritzing** (`.fzz`/`.fz`): o arquivo é lido e as peças são listadas, mas a conversão
//!   ainda não existe (erro claro com o inventário).
//!
//! A importação **adiciona** um ESP32 novo ao laboratório com a bancada importada; o que já
//! existia fica. Tudo é criado pelos mesmos comandos da interface e do MCP
//! (`laboratorio::aplicar`), então a validação é a mesma. Se algo der errado no meio, o
//! laboratório não muda.

pub mod fritzing;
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
    Auto,
}

fn ler_formato(f: &str) -> Result<Formato, String> {
    match f.trim().to_lowercase().as_str() {
        "wokwi" => Ok(Formato::Wokwi),
        "fritzing" => Ok(Formato::Fritzing),
        "auto" | "" => Ok(Formato::Auto),
        outro => Err(format!(
            "formato '{outro}' não suportado; use wokwi, fritzing ou auto"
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
    let (_, fz) = zip::extrair(
        &bytes,
        |n| n.to_lowercase().ends_with(".fz"),
        LIMITE_BYTES as usize,
    )?
    .ok_or_else(|| {
        format!(
            "{} não tem um .fz dentro (é mesmo um .fzz do Fritzing?)",
            c.display()
        )
    })?;
    Ok(Fonte::Fritzing {
        fz: String::from_utf8(fz).map_err(|_| "o .fz não é texto UTF-8".to_string())?,
        nome: nome_de(c),
    })
}

/// Lê a origem da importação. Informe `caminho` (arquivo ou pasta) **ou** `conteudo` (o texto
/// do `diagram.json` ou do `.fz`).
pub fn ler(formato: &str, caminho: Option<&Path>, conteudo: Option<&str>) -> Result<Fonte, String> {
    let formato = ler_formato(formato)?;
    match (caminho, conteudo) {
        (Some(_), Some(_)) => Err("informe caminho ou conteudo, não os dois".into()),
        (None, None) => Err("informe caminho (arquivo ou pasta) ou conteudo (texto)".into()),
        (None, Some(texto)) => {
            if texto.len() as u64 > LIMITE_BYTES {
                return Err(format!("conteúdo maior que {LIMITE_BYTES} bytes"));
            }
            let t = texto.trim_start();
            let f = match formato {
                Formato::Auto if t.starts_with('{') => Formato::Wokwi,
                Formato::Auto if t.starts_with('<') => Formato::Fritzing,
                Formato::Auto => {
                    return Err(
                        "não reconheci o conteúdo: diagram.json do Wokwi começa com '{', .fz do Fritzing com '<'"
                            .into(),
                    )
                }
                f => f,
            };
            Ok(match f {
                Formato::Fritzing => Fonte::Fritzing {
                    fz: texto.to_string(),
                    nome: None,
                },
                _ => Fonte::Wokwi {
                    diagrama: texto.to_string(),
                    codigo: vec![],
                    bibliotecas: vec![],
                    nome: None,
                },
            })
        }
        (Some(c), None) => {
            if c.is_dir() {
                return match formato {
                    Formato::Fritzing => Err(format!(
                        "{} é uma pasta; para o Fritzing informe o arquivo .fzz",
                        c.display()
                    )),
                    _ => ler_pasta_wokwi(c),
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
            match (formato, ext.as_str()) {
                (Formato::Wokwi | Formato::Auto, _) if nome_arquivo == "diagram.json" => {
                    // diagram.json dentro da pasta do projeto: traz o código junto.
                    match c.parent().filter(|p| !p.as_os_str().is_empty()) {
                        Some(pasta) => ler_pasta_wokwi(pasta),
                        None => ler_pasta_wokwi(Path::new(".")),
                    }
                }
                (Formato::Wokwi | Formato::Auto, "json") => Ok(Fonte::Wokwi {
                    diagrama: ler_texto(c)?,
                    codigo: vec![],
                    bibliotecas: vec![],
                    nome: nome_de(c),
                }),
                (Formato::Fritzing | Formato::Auto, "fzz") => ler_fzz(c),
                (Formato::Fritzing | Formato::Auto, "fz") => Ok(Fonte::Fritzing {
                    fz: ler_texto(c)?,
                    nome: nome_de(c),
                }),
                (Formato::Wokwi, _) => Err(format!(
                    "{}: para o Wokwi informe o diagram.json (ou a pasta do projeto)",
                    c.display()
                )),
                (Formato::Fritzing, _) => Err(format!(
                    "{}: para o Fritzing informe o arquivo .fzz (ou .fz)",
                    c.display()
                )),
                (Formato::Auto, _) => Err(format!(
                    "não sei importar {}: use diagram.json/pasta do Wokwi ou .fzz do Fritzing",
                    c.display()
                )),
            }
        }
    }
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
            r.codigo = codigo
                .iter()
                .map(|(arquivo, texto)| ArquivoCodigo {
                    arquivo: arquivo.clone(),
                    linhas: texto.lines().count(),
                    bytes: texto.len(),
                })
                .collect();
            r.bibliotecas = bibliotecas;
            r
        }
        Fonte::Fritzing { fz, nome } => fritzing::importar(&mut novo, &fz, nome.as_deref())?,
    };
    *lab = novo;
    Ok(rel)
}
