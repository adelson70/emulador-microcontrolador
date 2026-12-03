//! Núcleos (cores) do arduino-cli: qual instalar, em qual versão e de qual índice.
//!
//! Cada projeto fixa a versão do núcleo (E1): o padrão vem desta tabela e `--nucleo-versao` troca.
//! Cada `núcleo@versão` vive numa pasta isolada (`dados::pasta_nucleo`), então um projeto com o
//! core 2.x do ESP32 e outro com o 3.x convivem.

use std::fmt;

/// Um núcleo numa versão exata, ex.: `arduino:avr@1.8.8`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nucleo {
    /// Fabricante do pacote (`arduino`, `esp32`, `rp2040`).
    pub pacote: String,
    /// Arquitetura (`avr`, `esp32`, `rp2040`).
    pub arquitetura: String,
    pub versao: String,
}

impl Nucleo {
    /// `arduino:avr`.
    pub fn id(&self) -> String {
        format!("{}:{}", self.pacote, self.arquitetura)
    }

    /// Nome da pasta isolada: `arduino-avr-1.8.8`.
    pub fn slug(&self) -> String {
        format!("{}-{}-{}", self.pacote, self.arquitetura, self.versao)
    }

    /// Versão principal (`3` em `3.3.13`), se for numérica.
    pub fn versao_principal(&self) -> Option<u32> {
        self.versao.split('.').next()?.parse().ok()
    }

    /// Núcleo de um FQBN (`pacote:arquitetura:placa[:opções]`), com a versão pedida ou a padrão.
    pub fn do_fqbn(fqbn: &str, versao: Option<&str>) -> Result<Nucleo, String> {
        let mut partes = fqbn.split(':');
        let (Some(pacote), Some(arq), Some(placa)) = (partes.next(), partes.next(), partes.next())
        else {
            return Err(format!(
                "FQBN inválido: «{fqbn}». O formato é pacote:arquitetura:placa, ex.: arduino:avr:uno"
            ));
        };
        if [pacote, arq, placa].iter().any(|p| p.is_empty()) {
            return Err(format!("FQBN inválido: «{fqbn}»"));
        }
        let versao = match versao {
            Some(v) => v.to_string(),
            None => versao_padrao(pacote, arq)
                .ok_or_else(|| {
                    format!(
                        "não tenho versão fixada para o núcleo {pacote}:{arq}; passe --nucleo-versao"
                    )
                })?
                .to_string(),
        };
        validar_versao(&versao)?;
        Ok(Nucleo {
            pacote: pacote.to_string(),
            arquitetura: arq.to_string(),
            versao,
        })
    }

    /// Endereço do índice de pacotes, para núcleos que não vêm do índice oficial da Arduino.
    pub fn url_indice(&self) -> Option<&'static str> {
        match (self.pacote.as_str(), self.arquitetura.as_str()) {
            ("esp32", "esp32") => {
                Some("https://espressif.github.io/arduino-esp32/package_esp32_index.json")
            }
            ("rp2040", "rp2040") => Some(
                "https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json",
            ),
            _ => None,
        }
    }

    /// Tamanho aproximado do download do núcleo com as ferramentas, em MB (para avisar antes).
    pub fn tamanho_aprox_mb(&self) -> u32 {
        match (self.pacote.as_str(), self.arquitetura.as_str()) {
            ("arduino", "avr") => 60,
            ("esp32", "esp32") => 500,
            ("rp2040", "rp2040") => 300,
            _ => 100,
        }
    }
}

impl fmt::Display for Nucleo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.id(), self.versao)
    }
}

/// Versão fixada de cada núcleo conhecido. ESP32 fica no 3.x (a base do esp32sim é ESP-IDF 5);
/// quem tem sketch do 2.x passa `--nucleo-versao 2.0.17`.
pub fn versao_padrao(pacote: &str, arquitetura: &str) -> Option<&'static str> {
    match (pacote, arquitetura) {
        ("arduino", "avr") => Some("1.8.8"),
        ("esp32", "esp32") => Some("3.3.13"),
        ("rp2040", "rp2040") => Some("6.4.0"),
        _ => None,
    }
}

/// A versão vai para linha de comando e nome de pasta: só dígitos, letras, ponto, hífen e `+`.
fn validar_versao(v: &str) -> Result<(), String> {
    if !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        Ok(())
    } else {
        Err(format!("versão de núcleo inválida: «{v}»"))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fqbn_do_uno_usa_o_nucleo_avr_fixado() {
        let n = Nucleo::do_fqbn("arduino:avr:uno", None).unwrap();
        assert_eq!(n.to_string(), "arduino:avr@1.8.8");
        assert_eq!(n.slug(), "arduino-avr-1.8.8");
    }

    #[test]
    fn versao_pedida_vale_mais_que_a_padrao() {
        let n =
            Nucleo::do_fqbn("esp32:esp32:esp32:PartitionScheme=huge_app", Some("2.0.17")).unwrap();
        assert_eq!(n.versao, "2.0.17");
        assert_eq!(n.versao_principal(), Some(2));
        assert!(n.url_indice().unwrap().contains("package_esp32_index"));
    }

    #[test]
    fn fqbn_incompleto_ou_nucleo_desconhecido_e_recusado() {
        assert!(Nucleo::do_fqbn("arduino:avr", None).is_err());
        assert!(Nucleo::do_fqbn("", None).is_err());
        assert!(Nucleo::do_fqbn("fulano:xyz:placa", None)
            .unwrap_err()
            .contains("--nucleo-versao"));
        assert!(Nucleo::do_fqbn("fulano:xyz:placa", Some("1.0.0")).is_ok());
    }

    #[test]
    fn versao_com_caracteres_perigosos_e_recusada() {
        assert!(Nucleo::do_fqbn("arduino:avr:uno", Some("1.0 && calc")).is_err());
        assert!(Nucleo::do_fqbn("arduino:avr:uno", Some("../..")).is_err());
    }
}
