//! Compilar um sketch: pedido, execução, artefatos, uso de memória e dicas.

use crate::{
    arduino::Arduino,
    dicas::{self, Contexto, Dica},
    ferramentas,
    nucleo::Nucleo,
};
use std::path::{Path, PathBuf};

/// FQBN usado quando o pedido e o `sketch.yaml` não dizem nenhum.
pub const FQBN_PADRAO: &str = "esp32:esp32:esp32";

/// O que compilar e como.
#[derive(Debug, Clone)]
pub struct Pedido {
    /// Pasta do sketch (ou um arquivo `.ino`, e então vale a pasta dele).
    pub pasta: PathBuf,
    /// Placa. Sem isto, vale o `default_fqbn` do `sketch.yaml`, ou `FQBN_PADRAO`.
    pub fqbn: Option<String>,
    /// Versão do núcleo. Sem isto, a fixada em `nucleo::versao_padrao`.
    pub nucleo_versao: Option<String>,
    /// Bibliotecas do gerenciador do Arduino para instalar antes de compilar.
    pub bibliotecas: Vec<String>,
    /// Onde gravar os artefatos. Padrão: `<pasta>/build/<fqbn com . no lugar de :>`.
    pub saida: Option<PathBuf>,
    /// `false` recusa qualquer download (só usa o que já está no disco).
    pub permitir_download: bool,
    /// Gera a imagem LittleFS de `<pasta>/data` com este tamanho em bytes (múltiplo de 4096).
    pub littlefs: Option<u32>,
}

impl Pedido {
    pub fn novo(pasta: impl Into<PathBuf>) -> Self {
        Self {
            pasta: pasta.into(),
            fqbn: None,
            nucleo_versao: None,
            bibliotecas: Vec::new(),
            saida: None,
            permitir_download: true,
            littlefs: None,
        }
    }
}

/// Tipo de um arquivo gerado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoArtefato {
    /// Intel HEX (AVR).
    Hex,
    /// Binário de gravação (ESP32 e RP2040: app, bootloader, partições, imagem mesclada).
    Bin,
    Elf,
    Mapa,
    /// UF2 do RP2040.
    Uf2,
    /// Imagem LittleFS gerada de `data/`.
    LittleFs,
    Outro,
}

#[derive(Debug, Clone)]
pub struct Artefato {
    pub tipo: TipoArtefato,
    pub caminho: PathBuf,
    pub tamanho: u64,
}

/// Uso de memória informado no fim do build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Uso {
    pub flash_usada: u64,
    pub flash_total: u64,
    pub ram_usada: Option<u64>,
    pub ram_total: Option<u64>,
}

/// Resultado de uma compilação. Falha de compilação **não** é erro da função: vem como
/// `sucesso == false`, com a saída e as dicas.
#[derive(Debug, Clone)]
pub struct Resultado {
    pub sucesso: bool,
    pub fqbn: String,
    pub nucleo: Nucleo,
    /// Saída do arduino-cli, com o caminho do sketch como o usuário o conhece.
    pub saida: String,
    pub artefatos: Vec<Artefato>,
    pub uso: Option<Uso>,
    /// Dicas de erro e avisos de portabilidade (caixa de `#include`).
    pub dicas: Vec<Dica>,
    pub pasta_saida: PathBuf,
}

impl Resultado {
    /// Primeiro artefato do tipo, se houver.
    pub fn primeiro(&self, tipo: TipoArtefato) -> Option<&Path> {
        self.artefatos
            .iter()
            .find(|a| a.tipo == tipo)
            .map(|a| a.caminho.as_path())
    }
}

/// Compila o sketch. Baixa o arduino-cli e o núcleo na primeira vez (se permitido).
pub fn compilar(pedido: &Pedido, avisar: &dyn Fn(&str)) -> Result<Resultado, String> {
    let pasta = pasta_do_sketch(&pedido.pasta)?;
    let fqbn = pedido
        .fqbn
        .clone()
        .or_else(|| fqbn_do_sketch_yaml(&pasta))
        .unwrap_or_else(|| FQBN_PADRAO.to_string());
    let nucleo = Nucleo::do_fqbn(&fqbn, pedido.nucleo_versao.as_deref())?;

    let cli = ferramentas::arduino_cli(pedido.permitir_download, avisar)?;
    let arduino = Arduino::novo(cli, nucleo.clone())?;
    arduino.garantir_nucleo(pedido.permitir_download, avisar)?;
    for lib in &pedido.bibliotecas {
        avisar(&format!("instalando a biblioteca «{lib}»"));
        let s = arduino.instalar_biblioteca(lib)?;
        if !s.sucesso {
            return Err(format!(
                "não consegui instalar a biblioteca «{lib}»:\n{}",
                s.texto
            ));
        }
    }

    let pasta_saida = pedido
        .saida
        .clone()
        .unwrap_or_else(|| pasta.join("build").join(fqbn.replace(':', ".")));
    std::fs::create_dir_all(&pasta_saida)
        .map_err(|e| format!("não consegui criar {}: {e}", pasta_saida.display()))?;
    // Apaga artefatos de uma compilação anterior: sem isso, uma falha pareceria ter saída.
    limpar_artefatos(&pasta_saida);

    let preparado = preparar_sketch(&pasta)?;
    let mut args: Vec<std::ffi::OsString> = vec![
        "compile".into(),
        "--fqbn".into(),
        fqbn.clone().into(),
        "--output-dir".into(),
        pasta_saida.clone().into(),
        "--warnings".into(),
        "default".into(),
    ];
    let libs = pasta.join("libraries");
    if libs.is_dir() {
        args.push("--libraries".into());
        args.push(libs.into());
    }
    args.push(preparado.caminho.clone().into());
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    avisar(&format!("compilando {} para {fqbn}", pasta.display()));
    let s = arduino.rodar(&refs)?;

    let mut saida = s.texto;
    if let Some(copia) = &preparado.copia {
        saida = saida.replace(
            &copia.to_string_lossy().to_string(),
            &pasta.to_string_lossy(),
        );
    }
    let mut dicas_v = dicas::dicas(
        &saida,
        &Contexto {
            nucleo: Some(&nucleo),
            pasta_sketch: Some(&pasta),
        },
    );
    for aviso in dicas::verificar_includes(&pasta) {
        // O mesmo problema pode já ter vindo do compilador (com o caminho completo do arquivo).
        if !dicas_v
            .iter()
            .any(|d| d.codigo == aviso.codigo && d.titulo == aviso.titulo)
        {
            dicas_v.push(aviso);
        }
    }
    preparado.limpar();

    let mut artefatos = if s.sucesso {
        listar_artefatos(&pasta_saida)
    } else {
        Vec::new()
    };
    if s.sucesso {
        if let Some(tamanho) = pedido.littlefs {
            let data = pasta.join("data");
            if data.is_dir() {
                let img = pasta_saida.join("littlefs.bin");
                crate::littlefs::gerar(&data, &img, tamanho, pedido.permitir_download, avisar)?;
                artefatos.push(Artefato {
                    tipo: TipoArtefato::LittleFs,
                    tamanho: std::fs::metadata(&img).map(|m| m.len()).unwrap_or(0),
                    caminho: img,
                });
            } else {
                avisar("pasta data/ não existe; nada de LittleFS para gerar");
            }
        }
    }
    Ok(Resultado {
        sucesso: s.sucesso,
        fqbn,
        nucleo,
        uso: extrair_uso(&saida),
        saida,
        artefatos,
        dicas: dicas_v,
        pasta_saida,
    })
}

/// Aceita a pasta do sketch ou um `.ino` dentro dela.
fn pasta_do_sketch(entrada: &Path) -> Result<PathBuf, String> {
    let p = if entrada.is_file() {
        entrada
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("{} não tem pasta", entrada.display()))?
    } else {
        entrada.to_path_buf()
    };
    if !p.is_dir() {
        return Err(format!("{} não é uma pasta de sketch", entrada.display()));
    }
    // Caminho absoluto: o arduino-cli roda em outra pasta de trabalho.
    std::path::absolute(&p).map_err(|e| format!("caminho inválido {}: {e}", p.display()))
}

/// Lê `default_fqbn:` do `sketch.yaml`, se houver.
pub fn fqbn_do_sketch_yaml(pasta: &Path) -> Option<String> {
    let texto = std::fs::read_to_string(pasta.join("sketch.yaml")).ok()?;
    texto.lines().find_map(|l| {
        let v = l.trim().strip_prefix("default_fqbn:")?.trim();
        let v = v.trim_matches(|c| c == '"' || c == '\'');
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// O sketch como o arduino-cli precisa vê-lo: `.ino` com o nome da pasta.
struct Preparado {
    caminho: PathBuf,
    /// Cópia temporária, quando o nome do `.ino` não bate com o da pasta.
    copia: Option<PathBuf>,
}

impl Preparado {
    fn limpar(&self) {
        if let Some(c) = &self.copia {
            if let Some(raiz) = c.parent() {
                let _ = std::fs::remove_dir_all(raiz);
            }
        }
    }
}

fn preparar_sketch(pasta: &Path) -> Result<Preparado, String> {
    let nome_pasta = pasta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if pasta.join(format!("{nome_pasta}.ino")).is_file() {
        return Ok(Preparado {
            caminho: pasta.to_path_buf(),
            copia: None,
        });
    }
    let mut inos: Vec<String> = std::fs::read_dir(pasta)
        .map_err(|e| format!("não consegui ler {}: {e}", pasta.display()))?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "ino"))
        .filter_map(|e| {
            e.path()
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    inos.sort();
    let [principal] = inos.as_slice() else {
        return Err(if inos.is_empty() {
            format!("não há nenhum .ino em {}", pasta.display())
        } else {
            format!(
                "há vários .ino em {} e nenhum se chama «{nome_pasta}.ino»; renomeie o principal",
                pasta.display()
            )
        });
    };
    // Um .ino só, com outro nome: compila uma cópia com a pasta renomeada. A cópia fica na pasta
    // de dados do usuário, não no temporário comum a todos no Linux (EMU-SA-11).
    let raiz = crate::dados::pasta_dados()?
        .join("tmp")
        .join(format!("sketch-{}", std::process::id()));
    let destino = raiz.join(principal);
    let _ = std::fs::remove_dir_all(&raiz);
    copiar_pasta(pasta, &destino, 0)?;
    Ok(Preparado {
        caminho: destino.clone(),
        copia: Some(destino),
    })
}

fn copiar_pasta(de: &Path, para: &Path, nivel: u8) -> Result<(), String> {
    std::fs::create_dir_all(para)
        .map_err(|e| format!("não consegui criar {}: {e}", para.display()))?;
    for e in std::fs::read_dir(de)
        .map_err(|e| format!("não consegui ler {}: {e}", de.display()))?
        .flatten()
    {
        let p = e.path();
        let nome = e.file_name();
        if p.is_dir() {
            if nivel < 6 && nome != "build" && nome != ".git" {
                copiar_pasta(&p, &para.join(&nome), nivel + 1)?;
            }
        } else {
            std::fs::copy(&p, para.join(&nome))
                .map_err(|e| format!("não consegui copiar {}: {e}", p.display()))?;
        }
    }
    Ok(())
}

const EXTENSOES: [&str; 7] = ["hex", "bin", "elf", "map", "uf2", "eep", "partitions"];

fn limpar_artefatos(pasta: &Path) {
    let Ok(it) = std::fs::read_dir(pasta) else {
        return;
    };
    for e in it.flatten() {
        let p = e.path();
        if p.is_file()
            && p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| EXTENSOES.contains(&x))
        {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Lista os arquivos gravados na pasta de saída, classificados.
pub fn listar_artefatos(pasta: &Path) -> Vec<Artefato> {
    let Ok(it) = std::fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut v: Vec<Artefato> = it
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let caminho = e.path();
            let tipo = match caminho.extension()?.to_str()? {
                "hex" => TipoArtefato::Hex,
                "bin" => TipoArtefato::Bin,
                "elf" => TipoArtefato::Elf,
                "map" => TipoArtefato::Mapa,
                "uf2" => TipoArtefato::Uf2,
                _ => TipoArtefato::Outro,
            };
            Some(Artefato {
                tipo,
                tamanho: e.metadata().map(|m| m.len()).unwrap_or(0),
                caminho,
            })
        })
        .collect();
    v.sort_by(|a, b| a.caminho.cmp(&b.caminho));
    v
}

/// Lê as duas linhas de uso do arduino-cli:
/// `Sketch uses 924 bytes (2%) of program storage space. Maximum is 32256 bytes.` e
/// `Global variables use 9 bytes (0%) of dynamic memory, leaving 2039 bytes for local
/// variables. Maximum is 2048 bytes.`
pub fn extrair_uso(saida: &str) -> Option<Uso> {
    fn numeros(l: &str) -> Vec<u64> {
        l.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    }
    let mut uso = Uso::default();
    let mut achou = false;
    for l in saida.lines() {
        let l = l.trim();
        if l.starts_with("Sketch uses ") {
            // usados, percentual, máximo
            let n = numeros(l);
            if n.len() >= 3 {
                uso.flash_usada = n[0];
                uso.flash_total = *n.last()?;
                achou = true;
            }
        } else if l.starts_with("Global variables use ") {
            // usados, percentual, livres, máximo
            let n = numeros(l);
            if n.len() >= 4 {
                uso.ram_usada = Some(n[0]);
                uso.ram_total = n.last().copied();
            }
        }
    }
    achou.then_some(uso)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn uso_do_avr() {
        let s = "Sketch uses 924 bytes (2%) of program storage space. Maximum is 32256 bytes.\n\
                 Global variables use 9 bytes (0%) of dynamic memory, leaving 2039 bytes for local variables. Maximum is 2048 bytes.\n";
        let u = extrair_uso(s).unwrap();
        assert_eq!((u.flash_usada, u.flash_total), (924, 32256));
        assert_eq!((u.ram_usada, u.ram_total), (Some(9), Some(2048)));
    }

    #[test]
    fn sem_linhas_de_uso_nao_ha_uso() {
        assert!(extrair_uso("Error during build: exit status 1").is_none());
    }

    #[test]
    fn fqbn_do_sketch_yaml_e_lido() {
        let d = std::env::temp_dir().join(format!("compilar-yaml-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("sketch.yaml"),
            "default_fqbn: arduino:avr:nano\ndefault_port: COM3\n",
        )
        .unwrap();
        assert_eq!(fqbn_do_sketch_yaml(&d).as_deref(), Some("arduino:avr:nano"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sketch_com_nome_diferente_da_pasta_vira_copia() {
        let d =
            std::env::temp_dir().join(format!("compilar-nome-{}/meu_projeto", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("outro.ino"), "void setup(){} void loop(){}").unwrap();
        let p = preparar_sketch(&d).unwrap();
        assert!(p.copia.is_some());
        assert!(p.caminho.join("outro.ino").is_file());
        p.limpar();
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn varios_ino_sem_principal_e_recusado() {
        let d = std::env::temp_dir().join(format!("compilar-varios-{}/x", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.ino"), "").unwrap();
        std::fs::write(d.join("b.ino"), "").unwrap();
        assert!(preparar_sketch(&d).is_err());
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
    }
}
