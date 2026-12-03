//! Decodificadores passivos de I2C e SPI, alimentados com o histórico dos fios do `Banco`.

use crate::comum::{MestreI2c, MestreSpi};
use pecas::i2c::{agrupar, DecodificadorI2c, EventoI2c, LinhaI2c};
use pecas::spi::{DecodificadorSpi, LinhaSpi};
use pecas::{criar, Banco, Nivel, Ns, Saida, SdCard};

/// Junta as transições de dois fios na ordem do tempo.
fn mesclar(b: &Banco, a: usize, c: usize) -> Vec<(Ns, bool, Nivel)> {
    let mut v: Vec<(Ns, bool, Nivel)> = b
        .historico(a)
        .iter()
        .skip(1)
        .map(|(t, n)| (*t, true, *n))
        .collect();
    v.extend(b.historico(c).iter().skip(1).map(|(t, n)| (*t, false, *n)));
    v.sort_by_key(|x| x.0);
    v
}

fn decodificar_i2c(b: &Banco, scl: usize, sda: usize) -> Vec<EventoI2c> {
    let mut d = DecodificadorI2c::novo();
    let mut ev = vec![];
    for (t, e_scl, n) in mesclar(b, scl, sda) {
        d.ao_mudar(
            t,
            if e_scl { LinhaI2c::Scl } else { LinhaI2c::Sda },
            n,
            &mut ev,
        );
    }
    ev
}

#[test]
fn i2c_decodifica_escrita_com_ack_e_stop() {
    let mut b = Banco::novo();
    let lcd = b.adicionar_peca(criar("lcd1602-i2c").unwrap());
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    b.ligar(scl, lcd, "SCL");
    b.ligar(sda, lcd, "SDA");
    let m = MestreI2c::novo(&mut b, scl, sda);
    assert!(m.escrever_tudo(&mut b, 0x27, &[0xA5, 0x08]));
    let ev = decodificar_i2c(&b, scl, sda);
    assert!(matches!(ev[0], EventoI2c::Start { .. }));
    assert!(matches!(
        ev[1],
        EventoI2c::Endereco {
            endereco: 0x27,
            leitura: false,
            ack: true,
            ..
        }
    ));
    assert!(matches!(
        ev[2],
        EventoI2c::Dado {
            valor: 0xA5,
            ack: true,
            ..
        }
    ));
    assert!(matches!(
        ev[3],
        EventoI2c::Dado {
            valor: 0x08,
            ack: true,
            ..
        }
    ));
    assert!(matches!(ev[4], EventoI2c::Stop { .. }));
    assert_eq!(ev.len(), 5);
}

#[test]
fn i2c_marca_nack_quando_ninguem_responde() {
    let mut b = Banco::novo();
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    let m = MestreI2c::novo(&mut b, scl, sda);
    assert!(!m.escrever_tudo(&mut b, 0x50, &[0x01]));
    let t = agrupar(&decodificar_i2c(&b, scl, sda));
    assert_eq!(t.len(), 1);
    assert_eq!(
        (t[0].endereco, t[0].leitura, t[0].ack),
        (0x50, false, false)
    );
}

#[test]
fn i2c_leitura_com_start_repetido_vira_duas_transacoes() {
    let mut b = Banco::novo();
    let mpu = b.adicionar_peca(criar("mpu6050").unwrap());
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    b.ligar(scl, mpu, "SCL");
    b.ligar(sda, mpu, "SDA");
    let m = MestreI2c::novo(&mut b, scl, sda);
    let lido = m.escrever_e_ler(&mut b, 0x68, &[0x75], 1);
    assert_eq!(lido, vec![0x68]);
    let t = agrupar(&decodificar_i2c(&b, scl, sda));
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[0].endereco, t[0].leitura, t[0].dados.clone()),
        (0x68, false, vec![0x75])
    );
    assert_eq!(
        (t[1].endereco, t[1].leitura, t[1].dados.clone()),
        (0x68, true, vec![0x68])
    );
}

#[test]
fn i2c_a_mao_apenas_com_bordas() {
    // START, 0x3C+W, ACK, 0xAF, NACK, STOP, montados na mão (sem Banco)
    let mut d = DecodificadorI2c::novo();
    let mut ev = vec![];
    let mut t = 0;
    let mut mudar = |d: &mut DecodificadorI2c, l, n| {
        t += 1000;
        d.ao_mudar(t, l, n, &mut ev);
    };
    mudar(&mut d, LinhaI2c::Sda, Nivel::Baixo); // START
    mudar(&mut d, LinhaI2c::Scl, Nivel::Baixo);
    for byte in [0x3Cu8 << 1, 0xAF] {
        for i in (0..8).rev() {
            mudar(&mut d, LinhaI2c::Sda, Nivel::from(byte >> i & 1 != 0));
            mudar(&mut d, LinhaI2c::Scl, Nivel::Alto);
            mudar(&mut d, LinhaI2c::Scl, Nivel::Baixo);
        }
        let ack = byte != 0xAF; // o segundo byte leva NACK
        mudar(&mut d, LinhaI2c::Sda, Nivel::from(!ack));
        mudar(&mut d, LinhaI2c::Scl, Nivel::Alto);
        mudar(&mut d, LinhaI2c::Scl, Nivel::Baixo);
    }
    mudar(&mut d, LinhaI2c::Sda, Nivel::Baixo);
    mudar(&mut d, LinhaI2c::Scl, Nivel::Alto);
    mudar(&mut d, LinhaI2c::Sda, Nivel::Alto); // STOP
    assert!(matches!(
        ev[1],
        EventoI2c::Endereco {
            endereco: 0x3C,
            leitura: false,
            ack: true,
            ..
        }
    ));
    assert!(matches!(
        ev[2],
        EventoI2c::Dado {
            valor: 0xAF,
            ack: false,
            ..
        }
    ));
    assert!(matches!(ev[3], EventoI2c::Stop { .. }));
    assert_eq!(d.ultimo_endereco(), Some((0x3C, false)));
}

#[test]
fn spi_decodifica_mosi_e_miso_do_cartao() {
    let mut b = Banco::novo();
    let sd = b.adicionar_peca(Box::new(SdCard::novo(64)));
    let cs = b.criar_rede(true);
    let sck = b.criar_rede(false);
    let di = b.criar_rede(false);
    let d_o = b.criar_rede(false);
    for (r, p) in [(cs, "CS"), (sck, "SCK"), (di, "DI"), (d_o, "DO")] {
        b.ligar(r, sd, p);
    }
    let m = MestreSpi::novo(&mut b, cs, sck, di, d_o);
    m.selecionar(&mut b);
    let enviados = [0x40u8, 0, 0, 0, 0, 0x95, 0xFF, 0xFF];
    let recebidos: Vec<u8> = enviados.iter().map(|v| m.trocar(&mut b, *v)).collect();
    m.liberar(&mut b);
    assert_eq!(recebidos[7], 0x01, "R1 do CMD0 depois de 1 byte de espera");

    // reproduz os fios no decodificador
    let mut todas: Vec<(Ns, LinhaSpi, Nivel)> = vec![];
    for (rede, l) in [
        (cs, LinhaSpi::Cs),
        (sck, LinhaSpi::Sck),
        (di, LinhaSpi::Mosi),
        (d_o, LinhaSpi::Miso),
    ] {
        todas.extend(b.historico(rede).iter().skip(1).map(|(t, n)| (*t, l, *n)));
    }
    // empates: dados antes do relógio, relógio antes de CS
    let prioridade = |l: &LinhaSpi| match l {
        LinhaSpi::Mosi | LinhaSpi::Miso => 0,
        LinhaSpi::Sck => 1,
        LinhaSpi::Cs => 2,
    };
    todas.sort_by_key(|(t, l, _)| (*t, prioridade(l)));
    let mut dec = DecodificadorSpi::novo(0);
    let bytes: Vec<_> = todas
        .into_iter()
        .filter_map(|(t, l, n)| dec.ao_mudar(t, l, n))
        .collect();
    assert_eq!(bytes.len(), 8);
    assert_eq!(bytes.iter().map(|x| x.mosi).collect::<Vec<_>>(), enviados);
    assert_eq!(bytes.iter().map(|x| x.miso).collect::<Vec<_>>(), recebidos);
    let _ = Saida::Solto;
}

#[test]
fn spi_modo_3_amostra_na_subida_com_relogio_em_repouso_alto() {
    let mut d = DecodificadorSpi::novo(3);
    let mut t = 0;
    let mut mudar = |d: &mut DecodificadorSpi, l, n| {
        t += 100;
        d.ao_mudar(t, l, n)
    };
    mudar(&mut d, LinhaSpi::Cs, Nivel::Baixo);
    let mut saida = None;
    for i in (0..8).rev() {
        mudar(&mut d, LinhaSpi::Sck, Nivel::Baixo);
        mudar(&mut d, LinhaSpi::Mosi, Nivel::from(0xA5u8 >> i & 1 != 0));
        mudar(&mut d, LinhaSpi::Miso, Nivel::from(0x3Cu8 >> i & 1 != 0));
        saida = mudar(&mut d, LinhaSpi::Sck, Nivel::Alto);
    }
    let byte = saida.expect("um byte completo");
    assert_eq!((byte.mosi, byte.miso), (0xA5, 0x3C));
}
