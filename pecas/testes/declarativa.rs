//! Peças declarativas: os exemplos de `exemplos/pecas` carregam, validam e funcionam no banco.

use pecas::declarativa::{self, ler_definicao, registrar, validar_svg};
use pecas::{criar, info, Banco, Nivel, PecaDeclarativa, Saida, MS};
use std::path::PathBuf;

fn pasta_exemplos() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../exemplos/pecas")
}

fn carregar_exemplos() {
    let rel = declarativa::carregar_pasta(&pasta_exemplos()).unwrap();
    assert!(rel.erros.is_empty(), "{:?}", rel.erros);
    for id in [
        "exemplo-chave-alavanca",
        "exemplo-digito-grande",
        "exemplo-led-azul",
    ] {
        assert!(rel.carregadas.iter().any(|x| x == id), "{id}");
    }
}

#[test]
fn exemplos_carregam_e_viram_tipos() {
    carregar_exemplos();
    let i = info("exemplo-led-azul").unwrap();
    assert_eq!(i.pinos, &["A", "K"]);
    // a função de criar do InfoTipo também funciona (a bancada usa para religar a peça)
    let p = (i.criar)();
    assert_eq!(p.tipo(), "exemplo-led-azul");
    let d = declarativa::definicao("exemplo-digito-grande").unwrap();
    assert_eq!(d.pinos.len(), 9);
    assert!(d.svg.contains("seg-g"));
    assert!(declarativa::tipos()
        .iter()
        .any(|t| t.id == "exemplo-chave-alavanca"));
}

#[test]
fn led_declarativo_acende_com_anodo_alto() {
    carregar_exemplos();
    let mut b = Banco::novo();
    let l = b.adicionar_peca(criar("exemplo-led-azul").unwrap());
    let a = b.criar_rede(false);
    let k = b.criar_rede(false);
    b.ligar(a, l, "A");
    b.ligar(k, l, "K");
    b.mcu_dirigir(k, Saida::Baixo);
    b.mcu_dirigir(a, Saida::Alto);
    let led = b.peca_como::<PecaDeclarativa>(l).unwrap();
    assert!(led.aceso());
    assert_eq!(led.elementos_acesos(), vec!["luz"]);
    b.mcu_dirigir(a, Saida::Baixo);
    assert!(!b.peca_como::<PecaDeclarativa>(l).unwrap().aceso());
}

#[test]
fn chave_declarativa_liga_as_redes() {
    carregar_exemplos();
    let mut b = Banco::novo();
    let c = b.adicionar_peca(criar("exemplo-chave-alavanca").unwrap());
    let r1 = b.criar_rede(false);
    let r2 = b.criar_rede(true); // INPUT_PULLUP
    b.ligar(r1, c, "1");
    b.ligar(r2, c, "2");
    b.mcu_dirigir(r1, Saida::Baixo);
    b.avancar(MS);
    assert_eq!(b.nivel(r2), Nivel::Alto, "nasce desligada");
    b.definir_propriedade(c, "ligada", 1.0).unwrap();
    assert_eq!(b.nivel(r2), Nivel::Baixo);
    b.definir_propriedade(c, "ligada", 0.0).unwrap();
    assert_eq!(b.nivel(r2), Nivel::Alto);
    assert!(b.definir_propriedade(c, "ligada", 2.0).is_err());
}

#[test]
fn digito_declarativo_mostra_os_segmentos() {
    carregar_exemplos();
    let mut b = Banco::novo();
    let d = b.adicionar_peca(criar("exemplo-digito-grande").unwrap());
    let redes: Vec<usize> = ["A", "B", "C", "D", "E", "F", "G", "DP", "COM"]
        .iter()
        .map(|p| {
            let r = b.criar_rede(false);
            b.ligar(r, d, p);
            r
        })
        .collect();
    b.mcu_dirigir(redes[8], Saida::Baixo);
    for i in [0, 1, 2] {
        b.mcu_dirigir(redes[i], Saida::Alto); // "7"
    }
    let p = b.peca_como::<PecaDeclarativa>(d).unwrap();
    assert_eq!(p.segmentos(), 0x07);
    assert_eq!(p.elementos_acesos(), vec!["seg-a", "seg-b", "seg-c"]);
}

const SVG_OK: &str = r#"<svg viewBox="0 0 10 10"><rect id="x" width="10" height="10"/></svg>"#;

fn json(id: &str, extra: &str) -> String {
    format!(
        r#"{{"formato":1,"id":"{id}","nome":"Teste","desenho":"t.svg","largura":10,"altura":10,
        "pinos":[{{"nome":"A","x":0,"y":10}},{{"nome":"K","x":10,"y":10}}],
        "comportamento":{{"tipo":"led","anodo":"A","catodo":"K","elemento":"x"}}{extra}}}"#
    )
}

fn erros(texto: &str, svg: &str) -> Vec<String> {
    let svg = svg.to_string();
    ler_definicao(texto, |_| Ok(svg.clone()))
        .err()
        .unwrap_or_default()
}

#[test]
fn definicao_valida_passa() {
    assert!(erros(&json("teste-valido", ""), SVG_OK).is_empty());
}

#[test]
fn recusa_definicoes_erradas() {
    let casos: Vec<(String, &str)> = vec![
        (json("botao", ""), "nativa"),
        (json("Maiuscula", ""), "\"id\""),
        (json("t1", r#","extra":1"#), "desconhecido"),
        (
            json("t2", "").replace("\"formato\":1", "\"formato\":2"),
            "formato",
        ),
        (
            json("t3", "").replace("\"x\":10", "\"x\":11"),
            "dentro do desenho",
        ),
        (
            json("t4", "").replace("\"nome\":\"K\"", "\"nome\":\"A\""),
            "repetido",
        ),
        (
            json("t5", "").replace("\"elemento\":\"x\"", "\"elemento\":\"y\""),
            "id=\"y\"",
        ),
        (json("t6", "").replace("t.svg", "../t.svg"), "desenho"),
        (
            json("t7", "").replace("\"catodo\":\"K\"", "\"catodo\":\"Z\""),
            "catodo",
        ),
        (json("t8", "").replace("\"led\"", "\"motor\""), "tipo"),
        ("[1, 2]".to_string(), "objeto"),
        ("{\"formato\": 1,".to_string(), "JSON inválido"),
    ];
    for (texto, trecho) in casos {
        let e = erros(&texto, SVG_OK);
        assert!(
            e.iter().any(|x| x.contains(trecho)),
            "esperava '{trecho}' em {e:?}"
        );
    }
}

#[test]
fn recusa_svg_perigoso_ou_externo() {
    for (svg, trecho) in [
        ("<svg><script>alert(1)</script></svg>", "<script"),
        ("<svg onload=\"x()\"><rect id=\"x\"/></svg>", "evento"),
        ("<svg><rect id=\"x\" ONCLICK = 'x'/></svg>", "evento"),
        (
            "<svg><image href=\"http://exemplo.com/a.png\"/></svg>",
            "href",
        ),
        ("<svg><use xlink:href='https://x/y.svg#a'/></svg>", "href"),
        ("<svg><rect style=\"fill:url(http://x/p)\"/></svg>", "url()"),
        ("<!DOCTYPE svg [<!ENTITY x \"y\">]><svg/>", "doctype"),
        ("<svg><foreignObject/></svg>", "foreignobject"),
        ("<html>sem svg</html>", "não é SVG"),
    ] {
        let e = validar_svg(svg);
        assert!(e.iter().any(|x| x.contains(trecho)), "{svg}: {e:?}");
    }
    // referências internas são aceitas
    assert!(validar_svg(
        "<svg><defs><linearGradient id=\"g\"/></defs><rect fill=\"url(#g)\"/><use href=\"#g\"/></svg>"
    )
    .is_empty());
    assert!(!validar_svg(&format!("<svg>{}</svg>", " ".repeat(300 * 1024))).is_empty());
}

#[test]
fn registrar_de_novo_troca_a_definicao() {
    let d1 = ler_definicao(&json("teste-troca", ""), |_| Ok(SVG_OK.into())).unwrap();
    let i1 = registrar(d1).unwrap();
    let mut d2 = ler_definicao(&json("teste-troca", ""), |_| Ok(SVG_OK.into())).unwrap();
    d2.nome = "Outro nome".into();
    let i2 = registrar(d2).unwrap();
    assert_eq!(info("teste-troca").unwrap().nome, "Outro nome");
    assert_eq!(i1.criar as usize, i2.criar as usize, "mesma vaga");
    assert_eq!(criar("teste-troca").unwrap().info().nome, "Outro nome");
}

#[test]
fn propriedades_das_declarativas_seguem_o_contrato() {
    carregar_exemplos();
    for t in declarativa::tipos() {
        let mut p = criar(t.id).unwrap();
        for prop in t.propriedades {
            assert_eq!(p.propriedade(prop.nome), Some(prop.padrao));
            assert!(p
                .definir_propriedade(0, prop.nome, prop.max, &mut vec![])
                .is_ok());
            assert!(p
                .definir_propriedade(0, prop.nome, prop.max + 1.0, &mut vec![])
                .is_err());
        }
    }
}

#[test]
fn pasta_com_arquivo_ruim_carrega_os_bons_e_lista_o_erro() {
    let dir = std::env::temp_dir().join(format!("pecas-decl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.svg"), SVG_OK).unwrap();
    std::fs::write(dir.join("boa.json"), json("teste-pasta-boa", "")).unwrap();
    std::fs::write(
        dir.join("ruim.json"),
        json("teste-pasta-ruim", "").replace("t.svg", "falta.svg"),
    )
    .unwrap();
    let rel = declarativa::carregar_pasta(&dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rel.carregadas, vec!["teste-pasta-boa"]);
    assert_eq!(rel.erros.len(), 1);
    assert_eq!(rel.erros[0].0, "ruim.json");
    assert!(rel.erros[0].1[0].contains("falta.svg"));
}
