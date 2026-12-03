//! Arquivo de projeto `.zip`: o laboratório inteiro num arquivo só, fácil de mandar por e-mail ou
//! entregar numa aula. Dentro:
//!
//! - `laboratorio.json` — o mesmo conteúdo do `.json` salvo pelo app (fonte da verdade);
//! - `codigo/<id>/<id>.ino` — o código do editor de cada microcontrolador, numa pasta que o
//!   Arduino IDE abre direto. Ao abrir o `.zip`, um `.ino` editado fora do app vale mais que o
//!   código guardado no JSON;
//! - `LEIAME.txt` — o que é cada coisa.
//!
//! Nada é extraído para o disco: o zip é lido em memória, com limite por entrada.

use laboratorio::comandos::MAXIMO_CODIGO;
use laboratorio::Laboratorio;

use crate::zip;

/// Nome do laboratório dentro do zip.
pub const ARQUIVO_LAB: &str = "laboratorio.json";
/// Limite do `laboratorio.json` descomprimido.
const MAXIMO_LAB: usize = 16 * 1024 * 1024;
/// Limite do `.zip` inteiro.
pub const MAXIMO_ZIP: usize = 64 * 1024 * 1024;

/// O id vira nome de pasta: só letras, números, `-` e `_`.
fn id_seguro(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn caminho_codigo(id: &str) -> String {
    format!("codigo/{id}/{id}.ino")
}

/// Monta o `.zip` do projeto.
pub fn empacotar(lab: &Laboratorio) -> Result<Vec<u8>, String> {
    let json = serde_json::to_string_pretty(lab).map_err(|e| e.to_string())?;
    let mut arquivos = vec![(ARQUIVO_LAB.to_string(), json.into_bytes())];
    let mut lista = String::new();
    for d in &lab.dispositivos {
        let Some(codigo) = d.codigo.as_deref().filter(|c| !c.is_empty()) else {
            continue;
        };
        if !id_seguro(&d.id) {
            continue;
        }
        arquivos.push((caminho_codigo(&d.id), codigo.as_bytes().to_vec()));
        lista.push_str(&format!(
            "- {} — {} ({})\n",
            caminho_codigo(&d.id),
            d.nome,
            d.tipo
        ));
    }
    let leiame = format!(
        "Projeto do Emulador de Microcontroladores: {nome}\r\n\r\n\
         Abra este .zip no app (Arquivo > Abrir) para ver a montagem inteira.\r\n\r\n\
         - {ARQUIVO_LAB} — microcontroladores, peças, fios e rede.\r\n\
         {lista}\r\n\
         Os .ino abrem no Arduino IDE. Se editar um deles aqui dentro, o app usa a versão\r\n\
         editada ao abrir o projeto.\r\n",
        nome = lab.nome,
        lista = lista.replace('\n', "\r\n"),
    );
    arquivos.push(("LEIAME.txt".to_string(), leiame.into_bytes()));
    zip::montar(&arquivos)
}

/// Lê o `.zip` do projeto.
pub fn desempacotar(bytes: &[u8]) -> Result<Laboratorio, String> {
    if bytes.len() > MAXIMO_ZIP {
        return Err(format!(
            "o .zip tem {} MiB (limite {} MiB)",
            bytes.len() >> 20,
            MAXIMO_ZIP >> 20
        ));
    }
    let (_, json) = zip::extrair(bytes, |n| n == ARQUIVO_LAB, MAXIMO_LAB)?
        .ok_or_else(|| format!("o .zip não tem o {ARQUIVO_LAB} (não é um projeto do app)"))?;
    let mut lab: Laboratorio = serde_json::from_slice(&json)
        .map_err(|e| format!("{ARQUIVO_LAB} não é um laboratório válido: {e}"))?;
    lab.validar_arquivo()
        .map_err(|e| format!("{ARQUIVO_LAB}: {e}"))?;
    let codigos = zip::extrair_todas(
        bytes,
        |n| n.starts_with("codigo/") && n.ends_with(".ino"),
        MAXIMO_CODIGO,
        256,
    )?;
    for d in &mut lab.dispositivos {
        if !id_seguro(&d.id) {
            continue;
        }
        let alvo = caminho_codigo(&d.id);
        if let Some((_, c)) = codigos.iter().find(|(n, _)| *n == alvo) {
            let texto =
                String::from_utf8(c.clone()).map_err(|_| format!("{alvo} não é texto UTF-8"))?;
            d.codigo = (!texto.is_empty()).then_some(texto);
        }
    }
    Ok(lab)
}

#[cfg(test)]
mod testes {
    use super::*;
    use laboratorio::{aplicar, Comando};

    fn lab_com_codigo() -> Laboratorio {
        let mut lab = Laboratorio::novo("Aula 1");
        let r = aplicar(
            &mut lab,
            Comando::DispositivoAdicionar {
                tipo: "arduino-uno".into(),
                nome: None,
                x: None,
                y: None,
            },
        )
        .unwrap();
        let id = r.dados["id"].as_str().unwrap().to_string();
        aplicar(
            &mut lab,
            Comando::CodigoDefinir {
                dispositivo: id,
                codigo: "void setup() {}\nvoid loop() {}\n".into(),
            },
        )
        .unwrap();
        lab
    }

    #[test]
    fn ida_e_volta_preserva_o_laboratorio() {
        let lab = lab_com_codigo();
        let z = empacotar(&lab).unwrap();
        assert_eq!(&z[..4], b"PK\x03\x04");
        let volta = desempacotar(&z).unwrap();
        assert_eq!(
            serde_json::to_value(&volta).unwrap(),
            serde_json::to_value(&lab).unwrap()
        );
        let nomes: Vec<String> = zip::extrair_todas(&z, |_| true, 1 << 20, 10)
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        let id = &lab.dispositivos[0].id;
        assert!(
            nomes.contains(&format!("codigo/{id}/{id}.ino")),
            "{nomes:?}"
        );
        assert!(nomes.contains(&"LEIAME.txt".to_string()));
        if let Ok(destino) = std::env::var("EMU_ZIP_AMOSTRA") {
            std::fs::write(destino, &z).unwrap();
        }
    }

    #[test]
    fn ino_editado_dentro_do_zip_vale_mais() {
        let lab = lab_com_codigo();
        let id = lab.dispositivos[0].id.clone();
        let json = serde_json::to_vec(&lab).unwrap();
        let z = zip::montar(&[
            (ARQUIVO_LAB.into(), json),
            (caminho_codigo(&id), b"// novo\n".to_vec()),
        ])
        .unwrap();
        assert_eq!(
            desempacotar(&z).unwrap().dispositivos[0].codigo.as_deref(),
            Some("// novo\n")
        );
    }

    #[test]
    fn zip_que_nao_e_projeto_e_recusado() {
        let z = zip::montar(&[("outro.txt".into(), b"oi".to_vec())]).unwrap();
        assert!(desempacotar(&z).unwrap_err().contains(ARQUIVO_LAB));
        assert!(desempacotar(b"nada").is_err());
    }

    #[test]
    fn crc_do_zip_bate_com_o_padrao() {
        // valor de referência do CRC-32 de "123456789"
        assert_eq!(zip::crc32(b"123456789"), 0xCBF4_3926);
    }
}
