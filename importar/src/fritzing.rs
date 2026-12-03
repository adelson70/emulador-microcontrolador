//! Fritzing (`.fzz` = zip com o `.fz` em XML). **Ainda não converte.**
//!
//! O que já existe: abrir o `.fzz`, ler o XML e listar as peças (`instance`) e os fios
//! (`WireModuleID`) da vista protoboard. O erro devolvido traz esse inventário para o agente ou o
//! usuário recriar a montagem com `peca_adicionar`/`fio_ligar`.
//!
//! O que falta (D19): mapear os `moduleIdRef` do núcleo do Fritzing (LED, resistor, botão…) para
//! o catálogo, reconhecer o ESP32 (peças de terceiros vêm como `.fzp` dentro do `.fzz`), traduzir
//! os conectores da protoboard do Fritzing (`pinNX`, trilhas) para os nossos furos e seguir os
//! fios (`connects` de `connector0`/`connector1`) até os pinos. Precisa de arquivos `.fzz` reais
//! com licença livre para os testes.

use crate::Relatorio;
use laboratorio::Laboratorio;

/// Peça ou fio lido da vista protoboard.
#[derive(Clone, Debug, PartialEq)]
pub struct Instancia {
    pub modulo: String,
    pub titulo: String,
}

/// Lista as instâncias do `.fz` (peças e fios).
pub fn inventario(fz: &str) -> Result<Vec<Instancia>, String> {
    let doc =
        roxmltree::Document::parse(fz).map_err(|e| format!("o .fz não é um XML válido: {e}"))?;
    let raiz = doc.root_element();
    if raiz.tag_name().name() != "module" {
        return Err("o XML não é um projeto do Fritzing (falta <module>)".into());
    }
    Ok(raiz
        .descendants()
        .filter(|n| n.has_tag_name("instance"))
        .map(|n| Instancia {
            modulo: n.attribute("moduleIdRef").unwrap_or("?").to_string(),
            titulo: n
                .children()
                .find(|c| c.has_tag_name("title"))
                .and_then(|t| t.text())
                .unwrap_or("")
                .trim()
                .to_string(),
        })
        .collect())
}

pub fn importar(
    _lab: &mut Laboratorio,
    fz: &str,
    _nome: Option<&str>,
) -> Result<Relatorio, String> {
    let todas = inventario(fz)?;
    let (fios, pecas): (Vec<_>, Vec<_>) = todas.iter().partition(|i| i.modulo == "WireModuleID");
    let lista: Vec<String> = pecas
        .iter()
        .map(|i| {
            if i.titulo.is_empty() {
                i.modulo.clone()
            } else {
                format!("{} ({})", i.titulo, i.modulo)
            }
        })
        .collect();
    Err(format!(
        "importar do Fritzing ainda não é suportado: o arquivo foi lido ({} peça(s): {}; {} fio(s)), \
         mas a conversão da vista protoboard ainda não existe (D19). Recrie com peca_adicionar e \
         fio_ligar, ou use um diagram.json do Wokwi.",
        pecas.len(),
        if lista.is_empty() {
            "nenhuma".to_string()
        } else {
            lista.join(", ")
        },
        fios.len()
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    const FZ: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<module fritzingVersion="0.9.3" >
  <instances>
    <instance moduleIdRef="ResistorModuleID" modelIndex="1" path=":/resources/parts/core/resistor.fzp">
      <title>R1</title>
    </instance>
    <instance moduleIdRef="5mmColorLEDModuleID" modelIndex="2"><title>LED1</title></instance>
    <instance moduleIdRef="WireModuleID" modelIndex="3"><title>Wire1</title></instance>
  </instances>
</module>"#;

    #[test]
    fn lista_pecas_e_da_erro_claro() {
        let inv = inventario(FZ).unwrap();
        assert_eq!(inv.len(), 3);
        assert_eq!(inv[1].titulo, "LED1");
        let mut lab = Laboratorio::novo("t");
        let e = importar(&mut lab, FZ, None).unwrap_err();
        assert!(e.contains("ainda não é suportado"), "{e}");
        assert!(e.contains("R1 (ResistorModuleID)"), "{e}");
        assert!(e.contains("1 fio(s)"), "{e}");
        assert!(lab.dispositivos.is_empty());
    }

    #[test]
    fn le_fz_de_dentro_do_fzz() {
        let dir = std::env::temp_dir().join(format!("importar-fzz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("teste.fzz");
        let z = crate::zip::montar_sem_compressao(&[("teste.fz", FZ.as_bytes())]);
        std::fs::write(&arq, z).unwrap();
        let fonte = crate::ler("auto", Some(&arq), None).unwrap();
        let mut lab = Laboratorio::novo("t");
        let e = crate::importar(&mut lab, fonte).unwrap_err();
        assert!(e.contains("LED1"), "{e}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn xml_que_nao_e_fritzing() {
        assert!(inventario("<html/>").is_err());
        assert!(inventario("não é xml").is_err());
    }
}
