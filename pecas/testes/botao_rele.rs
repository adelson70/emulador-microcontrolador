use pecas::{criar, Banco, Nivel, Rele, Saida, MS};

#[test]
fn botao_sem_bounce_fecha_na_hora() {
    let mut b = Banco::novo();
    let p = b.adicionar_peca(criar("botao").unwrap());
    b.definir_propriedade(p, "bounce_ms", 0.0).unwrap();
    b.definir_propriedade(p, "pressionado", 1.0).unwrap();
    assert!(b.chave_fechada(p, 0, 1));
    assert_eq!(b.chaves().len(), 1);
    b.definir_propriedade(p, "pressionado", 0.0).unwrap();
    assert!(!b.chave_fechada(p, 0, 1));
}

#[test]
fn botao_com_bounce_oscila_e_assenta_dentro_do_prazo() {
    let mut b = Banco::novo();
    let p = b.adicionar_peca(criar("botao").unwrap());
    b.definir_propriedade(p, "bounce_ms", 10.0).unwrap();
    b.avancar(MS);
    let inicio = b.agora();
    b.definir_propriedade(p, "pressionado", 1.0).unwrap();
    b.avancar(20 * MS);
    let c = b.chaves();
    assert_eq!(c.len(), 5, "uma transição imediata e quatro de ricochete");
    assert!(
        c.windows(2).all(|w| w[0].fechada != w[1].fechada),
        "tem que alternar"
    );
    assert!(c.last().unwrap().fechada, "o estado final é fechado");
    assert!(
        c.last().unwrap().t - inicio <= 10 * MS,
        "assenta em bounce_ms"
    );
    assert!(c.windows(2).all(|w| w[0].t <= w[1].t));
    assert!(b.chave_fechada(p, 0, 1));
}

#[test]
fn botao_repetir_o_mesmo_estado_nao_gera_evento() {
    let mut b = Banco::novo();
    let p = b.adicionar_peca(criar("botao").unwrap());
    b.definir_propriedade(p, "pressionado", 0.0).unwrap();
    assert!(b.chaves().is_empty());
}

fn rele(ativo_em_baixo: bool) -> (Banco, usize, usize) {
    let mut b = Banco::novo();
    let r = b.adicionar_peca(criar("rele").unwrap());
    let rede = b.criar_rede(false);
    b.ligar(rede, r, "IN");
    b.definir_propriedade(r, "ativo_em_baixo", f64::from(u8::from(ativo_em_baixo)))
        .unwrap();
    (b, r, rede)
}

#[test]
fn rele_troca_o_contato_depois_do_atraso_mecanico() {
    let (mut b, r, rede) = rele(false);
    let (com, nc, no) = (4, 3, 5);
    b.avancar(MS);
    let t0 = b.agora();
    b.mcu_dirigir(rede, Saida::Alto);
    b.avancar(4 * MS);
    assert!(!b.chave_fechada(r, com, no), "ainda no atraso de 5 ms");
    b.avancar(2 * MS);
    assert!(b.chave_fechada(r, com, no));
    assert!(!b.chave_fechada(r, com, nc), "NC abre quando NO fecha");
    let troca = b.chaves().iter().find(|c| c.b == no).unwrap();
    assert_eq!(troca.t - t0, 5 * MS);
    assert!(b.peca_como::<Rele>(r).unwrap().contato_no());
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(10 * MS);
    assert!(!b.chave_fechada(r, com, no));
    assert!(!b.peca_como::<Rele>(r).unwrap().contato_no());
}

#[test]
fn rele_ativo_em_baixo_aciona_com_in_baixo() {
    let (mut b, r, rede) = rele(true);
    b.mcu_dirigir(rede, Saida::Alto);
    b.avancar(20 * MS);
    assert!(!b.peca_como::<Rele>(r).unwrap().bobina());
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(20 * MS);
    assert!(b.peca_como::<Rele>(r).unwrap().bobina());
    assert!(b.chave_fechada(r, 4, 5));
}

#[test]
fn rele_pulso_mais_curto_que_o_atraso_cancela_a_troca_pendente() {
    let (mut b, r, rede) = rele(false);
    b.mcu_dirigir(rede, Saida::Alto);
    b.avancar(2 * MS);
    b.mcu_dirigir(rede, Saida::Baixo);
    b.avancar(50 * MS);
    assert!(!b.peca_como::<Rele>(r).unwrap().contato_no());
    assert_eq!(b.nivel(rede), Nivel::Baixo);
}
