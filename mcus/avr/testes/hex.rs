//! Testes do carregador de Intel HEX.

mod comum;
use comum::*;
use mcu_avr::{ler_hex, Atmega328p, ErroCarga, ErroHex};

/// Gera uma linha Intel HEX com a soma de verificação certa.
fn linha(tipo: u8, endereco: u16, dados: &[u8]) -> String {
    let mut v = vec![
        dados.len() as u8,
        (endereco >> 8) as u8,
        endereco as u8,
        tipo,
    ];
    v.extend_from_slice(dados);
    let soma = v.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    v.push(0u8.wrapping_sub(soma));
    let hex: String = v.iter().map(|b| format!("{b:02X}")).collect();
    format!(":{hex}")
}

/// Converte bytes em um arquivo HEX com linhas de 16 bytes.
fn para_hex(bytes: &[u8]) -> String {
    let mut s = String::new();
    for (i, bloco) in bytes.chunks(16).enumerate() {
        s += &linha(0, (i * 16) as u16, bloco);
        s += "\n";
    }
    s += &linha(1, 0, &[]);
    s += "\n";
    s
}

#[test]
fn linha_de_exemplo_da_especificacao() {
    // Exemplo da Wikipédia: 3 bytes em 0x0030.
    assert_eq!(linha(0, 0x0030, &[0x02, 0x33, 0x7A]), ":0300300002337A1E");
    assert_eq!(linha(1, 0, &[]), ":00000001FF");
    assert_eq!(
        ler_hex(":0300300002337A1E\n:00000001FF\n", 0x8000).unwrap(),
        vec![(0x30, vec![0x02, 0x33, 0x7A])]
    );
}

#[test]
fn carrega_e_roda_um_programa_em_hex() {
    let p = prog(&[ldi(16, 0x2A), rjmp(-1)]);
    let hex = para_hex(&p.bytes());
    let mut m = Atmega328p::novo();
    assert_eq!(m.carregar_hex(&hex), Ok(4));
    m.executar_ciclos(20);
    assert_eq!(m.registrador(16), 0x2A);
}

#[test]
fn hex_com_varias_linhas_e_enderecos() {
    // Programa de 40 bytes: LDI r16,1 ; nops ; RJMP .-1 no fim; cai em 3 linhas de 16.
    let mut ws = vec![ldi(16, 7)];
    ws.resize(19, nop());
    ws.push(rjmp(-1));
    let bytes = Prog(ws).bytes();
    assert_eq!(bytes.len(), 40);
    let hex = para_hex(&bytes);
    assert_eq!(hex.lines().count(), 4);
    let mut m = Atmega328p::novo();
    assert_eq!(m.carregar_hex(&hex), Ok(40));
    m.executar_ciclos(100);
    assert_eq!(m.registrador(16), 7);
    assert_eq!(m.pc(), 19, "parou no laço RJMP");
}

#[test]
fn aceita_minusculas_fim_de_linha_windows_e_linhas_vazias() {
    let hex =
        (para_hex(&prog(&[ldi(16, 9), rjmp(-1)]).bytes()).to_lowercase()).replace('\n', "\r\n\r\n");
    let mut m = Atmega328p::novo();
    assert_eq!(m.carregar_hex(&hex), Ok(4));
    m.executar_ciclos(10);
    assert_eq!(m.registrador(16), 9);
}

#[test]
fn endereco_estendido_tipo_02_e_04() {
    let hex = format!(
        "{}\n{}\n{}\n",
        linha(2, 0, &[0x00, 0x10]),
        linha(0, 0x0000, &[1, 2]),
        linha(1, 0, &[])
    );
    // segmento 0x0010 => base 0x100
    let blocos = ler_hex(&hex, 0x8000).unwrap();
    assert_eq!(blocos, vec![(0x100, vec![1, 2])]);
    let hex = format!(
        "{}\n{}\n{}\n",
        linha(4, 0, &[0x00, 0x00]),
        linha(0, 0x0020, &[9]),
        linha(1, 0, &[])
    );
    assert_eq!(ler_hex(&hex, 0x8000).unwrap(), vec![(0x20, vec![9])]);
}

#[test]
fn soma_de_verificacao_errada() {
    let mut hex = para_hex(&[1, 2, 3, 4]);
    hex = hex.replacen("01020304", "01020305", 1);
    assert_eq!(ler_hex(&hex, 0x8000), Err(ErroHex::SomaErrada { linha: 1 }));
    let mut m = Atmega328p::novo();
    assert!(matches!(
        m.carregar_hex(&hex),
        Err(ErroCarga::Hex(ErroHex::SomaErrada { linha: 1 }))
    ));
}

#[test]
fn linhas_invalidas() {
    assert_eq!(
        ler_hex("00000001FF", 0x8000),
        Err(ErroHex::LinhaInvalida { linha: 1 }),
        "sem ':'"
    );
    assert_eq!(
        ler_hex(":0000000ZFF", 0x8000),
        Err(ErroHex::LinhaInvalida { linha: 1 }),
        "dígito inválido"
    );
    assert_eq!(
        ler_hex(":0000000", 0x8000),
        Err(ErroHex::LinhaInvalida { linha: 1 }),
        "curta e ímpar"
    );
    // tamanho declarado diferente do real
    let ruim = ":05000000010203";
    assert_eq!(
        ler_hex(ruim, 0x8000),
        Err(ErroHex::LinhaInvalida { linha: 1 })
    );
}

#[test]
fn tipo_desconhecido_e_fora_da_flash() {
    let t = linha(0x09, 0, &[]);
    assert_eq!(
        ler_hex(&t, 0x8000),
        Err(ErroHex::TipoDesconhecido { linha: 1, tipo: 9 })
    );
    let fora = linha(0, 0x7FFF, &[1, 2]); // termina em 0x8000 + 1
    assert!(matches!(
        ler_hex(&fora, 0x8000),
        Err(ErroHex::ForaDaFlash { linha: 1, .. })
    ));
    let limite = linha(0, 0x7FFE, &[1, 2]);
    assert!(ler_hex(&limite, 0x8000).is_ok());
}

#[test]
fn registros_de_endereco_inicial_sao_ignorados() {
    let hex = format!(
        "{}\n{}\n{}\n",
        linha(3, 0, &[0, 0, 0, 0]),
        linha(5, 0, &[0, 0, 0, 0]),
        linha(1, 0, &[])
    );
    assert_eq!(ler_hex(&hex, 0x8000), Ok(vec![]));
}

#[test]
fn binario_grande_demais_e_recusado() {
    let mut m = Atmega328p::novo();
    assert!(matches!(
        m.carregar_binario(&vec![0u8; 32 * 1024 + 1]),
        Err(ErroCarga::GrandeDemais { .. })
    ));
    assert!(m.carregar_binario(&vec![0u8; 32 * 1024]).is_ok());
}

#[test]
fn recarregar_substitui_a_flash_toda() {
    let mut m = Atmega328p::novo();
    m.carregar_hex(&para_hex(
        &prog(&[ldi(16, 1), ldi(17, 2), rjmp(-1)]).bytes(),
    ))
    .unwrap();
    m.carregar_hex(&para_hex(&prog(&[ldi(18, 3), rjmp(-1)]).bytes()))
        .unwrap();
    m.executar_ciclos(20);
    assert_eq!(
        (m.registrador(16), m.registrador(17), m.registrador(18)),
        (0, 0, 3)
    );
}
