//! Testes da USART0: imprimir "Ola", baud rates, recepção e interrupções.

mod comum;
use comum::*;

const UCSR0A: u16 = 0xC0;
const UCSR0B: u16 = 0xC1;
const UCSR0C: u16 = 0xC2;
const UBRR0L: u16 = 0xC4;
const UBRR0H: u16 = 0xC5;
const UDR0: u16 = 0xC6;

/// Programa que configura a UART0 e imprime o texto guardado na flash, byte a byte, esperando
/// UDRE entre um e outro. `ubrr` e `ucsr0a` escolhem o baud rate.
fn imprimir(texto: &[u8], ubrr: u16, ucsr0a: u8) -> Prog {
    let mut p = Prog::novo();
    p = escrever(p, UBRR0H, (ubrr >> 8) as u8);
    p = escrever(p, UBRR0L, ubrr as u8);
    p = escrever(p, UCSR0A, ucsr0a);
    p = escrever(p, UCSR0B, 0x08); // TXEN
    p = escrever(p, UCSR0C, 0x06); // 8N1
    let dados_pal = p.aqui() + 2 + 1 + 1 + 1 + 2 + 1 + 1 + 2 + 1 + 1;
    let end_bytes = (dados_pal * 2) as u16;
    p = p
        .p(ldi(30, end_bytes as u8))
        .p(ldi(31, (end_bytes >> 8) as u8));
    let laco = p.aqui();
    p = p.p(lpm_z_mais(16)); // laço
    p = p.p(cpi(16, 0));
    p = p.p(breq(7)); // -> fim
    let espera = p.aqui();
    p = p.lds(17, UCSR0A);
    p = p.p(sbrs(17, 5));
    p = p.p(rjmp(-4)); // volta para espera
    let _ = espera;
    p = p.sts(UDR0, 16);
    let volta = laco as i16 - (p.aqui() as i16 + 1);
    p = p.p(rjmp(volta));
    p = p.p(rjmp(-1)); // fim
    assert_eq!(p.aqui(), dados_pal, "endereço dos dados");
    let mut bytes = texto.to_vec();
    bytes.push(0);
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    for par in bytes.chunks(2) {
        p = p.p(u16::from_le_bytes([par[0], par[1]]));
    }
    p
}

#[test]
fn imprime_ola_a_9600_baud() {
    let mut m = carregar(&imprimir(b"Ola\n", 103, 0));
    m.executar_por(std::time::Duration::from_millis(10));
    assert_eq!(m.baud_serial(), 9615, "16 MHz / (16 * 104)");
    let saida = m.serial_saida();
    let texto: Vec<u8> = saida.iter().map(|b| b.byte).collect();
    assert_eq!(texto, b"Ola\n");
    // cada caractere: 10 bits * 104 * 16 = 16640 ciclos de CPU
    for par in saida.windows(2) {
        assert_eq!(par[1].ciclo - par[0].ciclo, 16_640);
    }
    // o primeiro termina 16640 ciclos depois que o firmware escreveu em UDR0 (poucos ciclos
    // depois do início do programa)
    assert!(
        saida[0].ciclo > 16_640 && saida[0].ciclo < 16_640 + 100,
        "{}",
        saida[0].ciclo
    );
    // em ns: 1,04 ms por caractere
    let dt = m.ciclo_para_ns(saida[1].ciclo) - m.ciclo_para_ns(saida[0].ciclo);
    assert_eq!(dt, 1_040_000);
}

#[test]
fn imprime_a_115200_com_u2x() {
    // Arduino: UBRR = 16 com U2X0 => (16 + 1) * 8 = 136 ciclos por bit
    let mut m = carregar(&imprimir(b"Ola", 16, 0x02));
    m.executar_por(std::time::Duration::from_millis(2));
    assert_eq!(m.serial_texto(), b"Ola");
    assert_eq!(m.baud_serial(), 117_647);
    let mut m = carregar(&imprimir(b"Ola", 16, 0x02));
    m.executar_por(std::time::Duration::from_millis(2));
    let s = m.serial_saida();
    assert_eq!(s[1].ciclo - s[0].ciclo, 17 * 8 * 10);
}

#[test]
fn sem_txen_nada_sai() {
    let mut p = Prog::novo();
    p = escrever(p, UBRR0L, 103);
    p = escrever(p, UDR0, b'X').p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(100_000);
    assert!(m.serial_saida().is_empty());
}

#[test]
fn udre_cai_com_o_buffer_cheio_e_sobe_depois() {
    let mut p = Prog::novo();
    p = escrever(p, UBRR0L, 103);
    p = escrever(p, UCSR0B, 0x08);
    p = escrever(p, UDR0, b'A'); // vai direto para o deslocamento
    p = escrever(p, UDR0, b'B'); // fica no buffer: UDRE = 0
    let p = p.lds(18, UCSR0A).p(rjmp(-1));
    let mut m = carregar(&p);
    m.executar_ciclos(100);
    assert_eq!(m.registrador(18) & 0x20, 0, "UDRE = 0 com o buffer ocupado");
    m.executar_ciclos(40_000);
    assert_eq!(m.espiar_dados(UCSR0A) & 0x20, 0x20, "UDRE = 1 de novo");
    assert_eq!(m.serial_texto(), b"AB");
}

#[test]
fn recebe_pela_serial_e_faz_eco() {
    // Lê UDR0 quando RXC sobe e devolve o mesmo byte.
    let mut p = Prog::novo();
    p = escrever(p, UBRR0L, 103);
    p = escrever(p, UCSR0B, 0x18); // RXEN | TXEN
    let p = p
        .lds(17, UCSR0A) // laço: espera RXC
        .p(sbrs(17, 7))
        .p(rjmp(-4))
        .lds(16, UDR0)
        .lds(17, UCSR0A) // espera UDRE
        .p(sbrs(17, 5))
        .p(rjmp(-4))
        .sts(UDR0, 16)
        .p(rjmp(-14)); // volta ao início do laço
    let mut m = carregar(&p);
    m.executar_ciclos(1000);
    m.serial_receber(b"oi!");
    m.executar_ciclos(200_000);
    assert_eq!(m.serial_texto(), b"oi!");
}

#[test]
fn interrupcao_de_recepcao_guarda_na_sram() {
    // ISR USART_RX: st X+, UDR0. X aponta para 0x0300.
    let mut principal = Prog::novo().p(ldi(26, 0x00)).p(ldi(27, 0x03));
    principal = escrever(principal, UBRR0L, 103);
    principal = escrever(principal, UCSR0B, 0x90); // RXCIE | RXEN
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo().lds(16, UDR0).p(st_x_mais(16)).p(RETI);
    let p = com_vetores(&[(18, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(1000);
    m.serial_receber(b"abc");
    m.executar_ciclos(100_000);
    assert_eq!(
        &[
            m.espiar_dados(0x300),
            m.espiar_dados(0x301),
            m.espiar_dados(0x302)
        ],
        b"abc"
    );
    assert_eq!(m.espiar_dados(0x303), 0);
}

#[test]
fn interrupcao_de_fim_de_transmissao() {
    let mut principal = Prog::novo();
    principal = escrever(principal, UBRR0L, 103);
    principal = escrever(principal, UCSR0B, 0x48); // TXCIE | TXEN
    principal = escrever(principal, UDR0, b'Z');
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo().p(inc(20)).p(RETI);
    let p = com_vetores(&[(20, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(50_000);
    assert_eq!(m.registrador(20), 1, "TXC chamou a interrupção uma vez");
    assert_eq!(m.serial_texto(), b"Z");
}

#[test]
fn interrupcao_de_udre_alimenta_a_transmissao() {
    // ISR UDRE: manda o próximo byte de uma mensagem em SRAM (0x0300..), parando no zero.
    let mut principal = Prog::novo().p(ldi(26, 0x00)).p(ldi(27, 0x03));
    for (i, b) in b"ok\0".iter().enumerate() {
        principal = principal.p(ldi(16, *b)).sts(0x300 + i as u16, 16);
    }
    principal = escrever(principal, UBRR0L, 103);
    principal = escrever(principal, UCSR0B, 0x28); // UDRIE | TXEN
    let principal = principal.p(SEI).p(rjmp(-1));
    let isr = Prog::novo()
        .p(ld_x_mais(16))
        .p(cpi(16, 0))
        .p(brne(4)) // tem byte: manda
        .p(ldi(17, 0x08)) // acabou: desliga UDRIE (UCSR0B = TXEN)
        .sts(UCSR0B, 17)
        .p(RETI)
        .sts(UDR0, 16)
        .p(RETI);
    let p = com_vetores(&[(19, isr)], &principal);
    let mut m = carregar(&p);
    m.executar_ciclos(200_000);
    assert_eq!(m.serial_texto(), b"ok");
}
