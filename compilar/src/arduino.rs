//! Chamadas ao `arduino-cli` num ambiente isolado por núcleo e versão.
//!
//! Tudo o que o arduino-cli grava (índices, ferramentas, bibliotecas, cache) fica em
//! `<dados>/arduino/<pacote>-<arquitetura>-<versão>/`, e nunca em `~/.arduino15`,
//! `~/Documents/Arduino` ou na pasta temporária, para não misturar com a IDE do usuário.

use crate::{dados, nucleo::Nucleo};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Saída de uma chamada ao arduino-cli.
pub struct Saida {
    pub sucesso: bool,
    /// `stdout` seguido de `stderr`.
    pub texto: String,
}

/// O arduino-cli e as pastas isoladas de um núcleo.
pub struct Arduino {
    cli: PathBuf,
    nucleo: Nucleo,
    raiz: PathBuf,
}

impl Arduino {
    pub fn novo(cli: PathBuf, nucleo: Nucleo) -> Result<Self, String> {
        let raiz = dados::pasta_nucleo(&nucleo.slug())?;
        Ok(Self { cli, nucleo, raiz })
    }

    pub fn nucleo(&self) -> &Nucleo {
        &self.nucleo
    }

    /// Pasta isolada deste núcleo.
    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    fn marca(&self) -> PathBuf {
        self.raiz.join("instalado.txt")
    }

    /// `true` se o núcleo já foi instalado por completo (a marca só é gravada no fim).
    pub fn nucleo_instalado(&self) -> bool {
        self.marca().is_file()
    }

    /// Comando do arduino-cli com o ambiente isolado.
    fn comando(&self) -> Command {
        let mut c = Command::new(&self.cli);
        // Temporários do arduino-cli (pasta de build do sketch) na pasta de dados do usuário, não
        // no /tmp comum a todos os usuários do Linux (EMU-SA-11).
        let tmp = self.raiz.join("tmp");
        let _ = std::fs::create_dir_all(&tmp);
        c.env("TMPDIR", &tmp).env("TMP", &tmp).env("TEMP", &tmp);
        c.env("ARDUINO_DIRECTORIES_DATA", self.raiz.join("dados"))
            .env("ARDUINO_DIRECTORIES_DOWNLOADS", self.raiz.join("downloads"))
            .env("ARDUINO_DIRECTORIES_USER", self.raiz.join("usuario"))
            .env("ARDUINO_BUILD_CACHE_PATH", self.raiz.join("cache"))
            .env("ARDUINO_UPDATER_ENABLE_NOTIFICATION", "false")
            .env("ARDUINO_METRICS_ENABLED", "false")
            .env("NO_COLOR", "1");
        if let Some(url) = self.nucleo.url_indice() {
            c.env("ARDUINO_BOARD_MANAGER_ADDITIONAL_URLS", url);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Sem janela de console piscando quando o app tem interface.
            c.creation_flags(0x0800_0000);
        }
        c
    }

    pub fn rodar(&self, args: &[&std::ffi::OsStr]) -> Result<Saida, String> {
        let mut c = self.comando();
        c.arg("--no-color").args(args);
        let o = c
            .output()
            .map_err(|e| format!("não consegui executar {}: {e}", self.cli.display()))?;
        let mut texto = String::from_utf8_lossy(&o.stdout).into_owned();
        let err = String::from_utf8_lossy(&o.stderr);
        if !texto.is_empty() && !err.is_empty() && !texto.ends_with('\n') {
            texto.push('\n');
        }
        texto.push_str(&err);
        Ok(Saida {
            sucesso: o.status.success(),
            texto,
        })
    }

    fn rodar_str(&self, args: &[&str]) -> Result<Saida, String> {
        let a: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
        self.rodar(&a)
    }

    /// Instala o núcleo na versão fixada, se ainda não estiver.
    pub fn garantir_nucleo(
        &self,
        permitir_download: bool,
        avisar: &dyn Fn(&str),
    ) -> Result<(), String> {
        if self.nucleo_instalado() {
            return Ok(());
        }
        if !permitir_download {
            return Err(format!(
                "o núcleo {} não está instalado e o download foi desligado (--sem-baixar)",
                self.nucleo
            ));
        }
        for sub in ["dados", "downloads", "usuario", "cache"] {
            std::fs::create_dir_all(self.raiz.join(sub))
                .map_err(|e| format!("não consegui criar {}: {e}", self.raiz.display()))?;
        }
        avisar(&format!(
            "instalando o núcleo {} (≈ {} MB, só na primeira vez) em {}",
            self.nucleo,
            self.nucleo.tamanho_aprox_mb(),
            self.raiz.display()
        ));
        let s = self.rodar_str(&["core", "update-index"])?;
        if !s.sucesso {
            return Err(format!(
                "falhou ao atualizar o índice de pacotes:\n{}",
                s.texto
            ));
        }
        let spec = self.nucleo.to_string();
        let s = self.rodar_str(&["core", "install", &spec])?;
        if !s.sucesso {
            return Err(format!("falhou ao instalar {spec}:\n{}", s.texto));
        }
        std::fs::write(self.marca(), format!("{spec}\n"))
            .map_err(|e| format!("não consegui gravar a marca de instalação: {e}"))
    }

    /// Instala uma biblioteca do gerenciador do Arduino neste ambiente.
    pub fn instalar_biblioteca(&self, nome: &str) -> Result<Saida, String> {
        if nome.starts_with('-') || nome.contains(['\n', '\r']) {
            return Err(format!("nome de biblioteca inválido: «{nome}»"));
        }
        std::fs::create_dir_all(self.raiz.join("usuario"))
            .map_err(|e| format!("não consegui criar a pasta de bibliotecas: {e}"))?;
        // Índice de bibliotecas: baixado na primeira vez que alguém pede uma.
        self.rodar_str(&["lib", "update-index"])?;
        self.rodar_str(&["lib", "install", nome])
    }
}
