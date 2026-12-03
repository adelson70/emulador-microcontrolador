//! Modo aula: o roteiro de exemplo (`exemplos/aulas/pisca-led-gpio2`) corrigido com uma
//! resposta certa e com respostas erradas.

mod comum;

use comum::fabrica_pisca;
use laboratorio::Laboratorio;
use serde_json::json;
use sessao::{corrigir, corrigir_executando, corrigir_gravacao, reproduzir, Relatorio, Roteiro};

const ROTEIRO: &str = include_str!("../../exemplos/aulas/pisca-led-gpio2/roteiro.json");
const CERTA: &str = include_str!("../../exemplos/aulas/pisca-led-gpio2/montagem-certa.json");
const ERRADA: &str = include_str!("../../exemplos/aulas/pisca-led-gpio2/montagem-errada.json");

fn roteiro() -> Roteiro {
    Roteiro::de_json(ROTEIRO).expect("roteiro de exemplo válido")
}

fn lab(texto: &str) -> Laboratorio {
    serde_json::from_str(texto).expect("laboratório de exemplo válido")
}

fn item<'a>(r: &'a Relatorio, id: &str) -> &'a sessao::ItemRelatorio {
    r.itens
        .iter()
        .find(|i| i.id == id)
        .unwrap_or_else(|| panic!("sem item {id}"))
}

#[test]
fn resposta_certa_e_aprovada() {
    let (r, g) = corrigir_executando(
        &roteiro(),
        &lab(CERTA),
        fabrica_pisca(2, 1.0, "Olá, aula!"),
        json!({"nome": "pisca"}),
    );
    assert!(r.aprovado, "{}", r.texto());
    assert_eq!(r.nota, 100);
    assert_eq!(r.dispositivo.as_deref(), Some("esp32-1"));
    assert!(
        item(&r, "pisca").detalhe.contains("1,00 Hz"),
        "{}",
        r.texto()
    );
    assert!(item(&r, "led-resistor").detalhe.contains("resistor-1"));
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);

    // a correção é uma sessão gravada: reproduz igual e corrige igual
    let rep = reproduzir(&g, fabrica_pisca(2, 1.0, "Olá, aula!"));
    assert!(rep.igual(), "{:?}", rep.divergencia);
    assert_eq!(corrigir_gravacao(&roteiro(), &rep.gravacao), r);
}

#[test]
fn resposta_errada_reprova_e_diz_o_motivo() {
    // LED sem resistor, firmware piscando a 2 Hz e escrevendo outra coisa
    let (r, _) = corrigir_executando(
        &roteiro(),
        &lab(ERRADA),
        fabrica_pisca(2, 2.0, "Hello"),
        json!({"nome": "pisca"}),
    );
    assert!(!r.aprovado);
    assert!(item(&r, "placa").ok);
    let lig = item(&r, "led-resistor");
    assert!(!lig.ok);
    assert!(lig.detalhe.contains("led-1"), "{}", lig.detalhe);
    let av = item(&r, "sem-alertas");
    assert!(
        !av.ok && av.detalhe.contains("sem resistor"),
        "{}",
        av.detalhe
    );
    let s = item(&r, "serial");
    assert!(!s.ok && s.detalhe.contains("Hello"), "{}", s.detalhe);
    let p = item(&r, "pisca");
    assert!(!p.ok && p.detalhe.contains("2,00 Hz"), "{}", p.detalhe);
    // só a placa (peso 1) passou: 1 de 10
    assert_eq!((r.pontos, r.total, r.nota), (1, 10, 10));
    let texto = r.texto();
    assert!(texto.contains("não aprovado") && texto.contains("[falhou]"));
}

#[test]
fn montagem_certa_com_firmware_errado_tem_nota_parcial() {
    let (r, _) = corrigir_executando(
        &roteiro(),
        &lab(CERTA),
        fabrica_pisca(2, 1.05, "Ola, aula!"),
        json!({}),
    );
    // 1,05 Hz está dentro dos 10%; sem o acento a serial falha
    assert!(item(&r, "pisca").ok);
    assert!(!item(&r, "serial").ok);
    assert_eq!(r.nota, 80);
    assert!(!r.aprovado);
}

#[test]
fn so_montagem_sem_firmware() {
    let r = corrigir(&roteiro(), &lab(CERTA), &[]);
    assert!(item(&r, "led-resistor").ok);
    assert!(item(&r, "sem-alertas").ok, "{}", r.texto());
    assert!(!item(&r, "serial").ok);
    assert!(item(&r, "pisca").detalhe.contains("não pisca"));
}

#[test]
fn led_invertido_e_led_no_pino_errado() {
    let mut l = lab(CERTA);
    // inverte o LED
    for f in &mut l.fios {
        f.de = f.de.replace("led-1:A", "led-1:X");
        f.para = f.para.replace("led-1:A", "led-1:X");
    }
    for f in &mut l.fios {
        f.de =
            f.de.replace("led-1:K", "led-1:A")
                .replace("led-1:X", "led-1:K");
        f.para = f
            .para
            .replace("led-1:K", "led-1:A")
            .replace("led-1:X", "led-1:K");
    }
    let r = corrigir(&roteiro(), &l, &[]);
    let d = &item(&r, "led-resistor").detalhe;
    assert!(d.contains("invertido"), "{d}");

    let mut l = lab(CERTA);
    l.fios[0].de = "placa:GPIO4".into();
    let r = corrigir(&roteiro(), &l, &[]);
    let d = &item(&r, "led-resistor").detalhe;
    assert!(d.contains("não há caminho"), "{d}");
}

#[test]
fn roteiro_invalido_e_recusado() {
    assert!(Roteiro::de_json(
        r#"{"formato":"outro","versao":1,"titulo":"t","enunciado":"e","checagens":[]}"#
    )
    .is_err());
    let repetido = r#"{"formato":"emulador-microcontrolador/aula","versao":1,"titulo":"t","enunciado":"e",
        "checagens":[{"id":"a","descricao":"x","regra":"sem_avisos"},{"id":"a","descricao":"y","regra":"sem_avisos"}]}"#;
    assert!(Roteiro::de_json(repetido).unwrap_err().contains("repetida"));
    let sem_placa = Roteiro::de_json(
        r#"{"formato":"emulador-microcontrolador/aula","versao":1,"titulo":"t","enunciado":"e",
        "placa":"arduino-uno","checagens":[{"id":"a","descricao":"x","regra":"sem_avisos"}]}"#,
    )
    .unwrap();
    let r = corrigir(&sem_placa, &lab(CERTA), &[]);
    assert!(!r.aprovado);
    assert!(r.itens[0].detalhe.contains("arduino-uno"));
}
