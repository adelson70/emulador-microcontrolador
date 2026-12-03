//! O catálogo do crate tem que combinar com o catálogo do laboratório (ids e nomes de pino).

use laboratorio::catalogo::{tipo_peca, PECAS};
use pecas::{criar, info, tipos};
use std::collections::HashSet;

#[test]
fn ids_unicos_e_pinos_sem_repeticao() {
    let mut ids = HashSet::new();
    for t in tipos() {
        assert!(ids.insert(t.id), "id repetido: {}", t.id);
        let pinos: HashSet<_> = t.pinos.iter().collect();
        assert_eq!(pinos.len(), t.pinos.len(), "{}: pino repetido", t.id);
        assert!(!t.pinos.is_empty());
    }
}

#[test]
fn toda_peca_nasce_com_as_propriedades_padrao() {
    for t in tipos() {
        let p = criar(t.id).expect(t.id);
        assert_eq!(p.tipo(), t.id);
        assert_eq!(p.pinos(), t.pinos);
        for prop in t.propriedades {
            assert!(
                prop.min <= prop.padrao && prop.padrao <= prop.max,
                "{}.{}: padrão fora da faixa",
                t.id,
                prop.nome
            );
            let v = p
                .propriedade(prop.nome)
                .unwrap_or_else(|| panic!("{}.{} sem valor", t.id, prop.nome));
            assert!(
                (v - prop.padrao).abs() < 1e-9,
                "{}.{}: {v} ≠ padrão {}",
                t.id,
                prop.nome,
                prop.padrao
            );
        }
        // limites da faixa são aceitos, fora dela é recusado
        for prop in t.propriedades {
            let mut p = criar(t.id).unwrap();
            assert!(
                p.definir_propriedade(0, prop.nome, prop.min, &mut vec![])
                    .is_ok(),
                "{}.{} min",
                t.id,
                prop.nome
            );
            assert!(
                p.definir_propriedade(0, prop.nome, prop.max, &mut vec![])
                    .is_ok(),
                "{}.{} max",
                t.id,
                prop.nome
            );
            assert!(
                p.definir_propriedade(0, prop.nome, prop.max + 1.0, &mut vec![])
                    .is_err(),
                "{}.{} acima",
                t.id,
                prop.nome
            );
            assert!(p
                .definir_propriedade(0, prop.nome, f64::NAN, &mut vec![])
                .is_err());
        }
    }
}

#[test]
fn pinos_batem_com_o_catalogo_do_laboratorio() {
    let mut comparadas = 0;
    for t in tipos() {
        if let Some(l) = tipo_peca(t.id) {
            // o laboratório pode ter menos pinos (o relé de lá não tem os contatos), mas os que
            // existem têm o mesmo nome e a mesma ordem
            assert!(
                t.pinos.starts_with(l.pinos),
                "{}: pinos diferentes do catálogo do laboratório",
                t.id
            );
            comparadas += 1;
        }
    }
    assert!(
        comparadas >= 8,
        "só {comparadas} peças em comum com o laboratório"
    );
}

#[test]
fn pecas_do_laboratorio_sem_modelo_aqui_sao_so_passivas() {
    // LED, resistor, LED RGB: sem protocolo, o circuito resolve sozinho
    let sem_modelo: Vec<_> = PECAS
        .iter()
        .filter(|p| info(p.id).is_none())
        .map(|p| p.id)
        .collect();
    for id in &sem_modelo {
        assert!(
            ["led", "resistor", "led-rgb"].contains(id),
            "falta modelo para {id}"
        );
    }
}
