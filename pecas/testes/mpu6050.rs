use crate::comum::MestreI2c;
use pecas::{criar, Banco, Mpu6050};

fn montar() -> (Banco, MestreI2c, usize, usize) {
    let mut b = Banco::novo();
    let d = b.adicionar_peca(criar("mpu6050").unwrap());
    let scl = b.criar_rede(true);
    let sda = b.criar_rede(true);
    let ad0 = b.criar_rede(false);
    b.ligar(scl, d, "SCL");
    b.ligar(sda, d, "SDA");
    b.ligar(ad0, d, "AD0");
    let m = MestreI2c::novo(&mut b, scl, sda);
    (b, m, d, ad0)
}

fn i16_be(v: &[u8], i: usize) -> i16 {
    i16::from_be_bytes([v[i * 2], v[i * 2 + 1]])
}

#[test]
fn who_am_i_e_acordar() {
    let (mut b, m, d, _) = montar();
    assert_eq!(m.escrever_e_ler(&mut b, 0x68, &[0x75], 1), vec![0x68]);
    assert!(
        b.peca_como::<Mpu6050>(d).unwrap().dormindo(),
        "começa dormindo"
    );
    assert!(m.escrever_tudo(&mut b, 0x68, &[0x6B, 0x00]));
    assert!(!b.peca_como::<Mpu6050>(d).unwrap().dormindo());
    assert_eq!(m.escrever_e_ler(&mut b, 0x68, &[0x6B], 1), vec![0x00]);
}

#[test]
fn le_aceleracao_giro_e_temperatura_em_rajada() {
    let (mut b, m, d, _) = montar();
    m.escrever_tudo(&mut b, 0x68, &[0x6B, 0x00]);
    b.definir_propriedade(d, "ax", 0.5).unwrap();
    b.definir_propriedade(d, "ay", -0.25).unwrap();
    b.definir_propriedade(d, "gz", 100.0).unwrap();
    // como a biblioteca: aponta para 0x3B e lê 14 bytes (accel, temp, gyro)
    let v = m.escrever_e_ler(&mut b, 0x68, &[0x3B], 14);
    assert_eq!(i16_be(&v, 0), 8192, "ax = 0,5 g");
    assert_eq!(i16_be(&v, 1), -4096, "ay = -0,25 g");
    assert_eq!(i16_be(&v, 2), 16384, "az = 1 g (padrão)");
    let temp = f64::from(i16_be(&v, 3)) / 340.0 + 36.53;
    assert!((temp - 25.0).abs() < 0.01, "temperatura {temp}");
    assert_eq!(i16_be(&v, 4), 0);
    assert_eq!(i16_be(&v, 5), 0);
    assert_eq!(i16_be(&v, 6), 13100, "gz = 100 °/s a 131 LSB/(°/s)");
}

#[test]
fn escala_muda_com_accel_config_e_gyro_config() {
    let (mut b, m, d, _) = montar();
    m.escrever_tudo(&mut b, 0x68, &[0x6B, 0x00]);
    b.definir_propriedade(d, "gx", 250.0).unwrap();
    assert_eq!(
        i16_be(&m.escrever_e_ler(&mut b, 0x68, &[0x43], 2), 0),
        32750
    );
    // ±2000 °/s: 16,4 LSB por °/s
    m.escrever_tudo(&mut b, 0x68, &[0x1B, 0x18]);
    assert_eq!(i16_be(&m.escrever_e_ler(&mut b, 0x68, &[0x43], 2), 0), 4100);
    // ±8 g: 4096 LSB/g
    m.escrever_tudo(&mut b, 0x68, &[0x1C, 0x10]);
    assert_eq!(i16_be(&m.escrever_e_ler(&mut b, 0x68, &[0x3F], 2), 0), 4096);
    // o que o firmware escreveu volta igual
    assert_eq!(m.escrever_e_ler(&mut b, 0x68, &[0x1C], 1), vec![0x10]);
}

#[test]
fn saturacao_e_temperatura_negativa() {
    let (mut b, m, d, _) = montar();
    b.definir_propriedade(d, "ax", 16.0).unwrap(); // além de ±2 g: satura
    b.definir_propriedade(d, "temperatura", -10.0).unwrap();
    let v = m.escrever_e_ler(&mut b, 0x68, &[0x3B], 8);
    assert_eq!(i16_be(&v, 0), i16::MAX);
    let temp = f64::from(i16_be(&v, 3)) / 340.0 + 36.53;
    assert!((temp + 10.0).abs() < 0.01);
}

#[test]
fn ad0_alto_muda_o_endereco_para_0x69() {
    let (mut b, m, _d, ad0) = montar();
    assert!(!m.escrever_tudo(&mut b, 0x69, &[0x75]));
    b.mcu_dirigir(ad0, pecas::Saida::Alto);
    assert!(m.escrever_tudo(&mut b, 0x69, &[0x75]));
    assert!(!m.escrever_tudo(&mut b, 0x68, &[0x75]));
}

#[test]
fn reinicio_pelo_bit_7_volta_ao_padrao() {
    let (mut b, m, _d, _) = montar();
    m.escrever_tudo(&mut b, 0x68, &[0x6B, 0x00, 0x1C, 0x18]);
    m.escrever_tudo(&mut b, 0x68, &[0x6B, 0x80]);
    assert_eq!(m.escrever_e_ler(&mut b, 0x68, &[0x6B], 1), vec![0x40]);
    assert_eq!(m.escrever_e_ler(&mut b, 0x68, &[0x1C], 1), vec![0x00]);
}
