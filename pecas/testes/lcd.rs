use crate::comum::MestreI2c;
use pecas::{criar, Banco, EstadoVisual, Lcd};

const LUZ: u8 = 0x08;
const E: u8 = 0x04;

struct Driver {
    b: Banco,
    m: MestreI2c,
    lcd: usize,
}

impl Driver {
    fn novo(id: &str) -> Self {
        let mut b = Banco::novo();
        let lcd = b.adicionar_peca(criar(id).unwrap());
        let scl = b.criar_rede(true);
        let sda = b.criar_rede(true);
        b.ligar(scl, lcd, "SCL");
        b.ligar(sda, lcd, "SDA");
        let m = MestreI2c::novo(&mut b, scl, sda);
        Driver { b, m, lcd }
    }

    /// Um byte no PCF8574 (uma transação I2C, como `Wire.write` do LiquidCrystal_I2C).
    fn expansor(&mut self, v: u8) {
        assert!(
            self.m.escrever_tudo(&mut self.b, 0x27, &[v | LUZ]),
            "sem ACK"
        );
    }

    fn nibble(&mut self, n: u8, rs: u8) {
        let v = (n << 4) | rs;
        self.expansor(v);
        self.expansor(v | E);
        self.expansor(v & !E); // E desce: o HD44780 trava o nibble
    }

    fn byte(&mut self, v: u8, rs: u8) {
        self.nibble(v >> 4, rs);
        self.nibble(v & 0x0F, rs);
    }

    fn comando(&mut self, c: u8) {
        self.byte(c, 0);
    }

    fn texto(&mut self, s: &str) {
        for c in s.bytes() {
            self.byte(c, 1);
        }
    }

    /// Inicialização do `LiquidCrystal_I2C::begin` (modo 4 bits, 2 linhas).
    fn iniciar(&mut self) {
        self.nibble(0x3, 0);
        self.nibble(0x3, 0);
        self.nibble(0x3, 0);
        self.nibble(0x2, 0);
        self.comando(0x28);
        self.comando(0x0C);
        self.comando(0x01);
        self.comando(0x06);
    }

    fn lcd(&self) -> &Lcd {
        self.b.peca_como::<Lcd>(self.lcd).unwrap()
    }
}

#[test]
fn mostra_ola_na_primeira_linha_e_oi_na_segunda() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.texto("Ola");
    d.comando(0x80 | 0x40); // setCursor(0, 1)
    d.texto("Oi, mundo!");
    assert_eq!(
        d.lcd().texto(),
        vec!["Ola             ", "Oi, mundo!      "]
    );
    assert!(d.lcd().luz() && d.lcd().tela_ligada());
    assert_eq!(
        d.b.peca(d.lcd).estado_visual(),
        EstadoVisual::Texto(d.lcd().texto())
    );
}

#[test]
fn limpar_e_home_e_cursor() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.texto("ABCDEFGHIJKLMNOPQRS"); // passa de 16 colunas: o excedente fica fora da janela
    assert_eq!(d.lcd().texto()[0], "ABCDEFGHIJKLMNOP");
    d.comando(0x01);
    assert_eq!(d.lcd().texto(), vec![" ".repeat(16), " ".repeat(16)]);
    assert_eq!(d.lcd().posicao_cursor(), Some((0, 0)));
    d.comando(0x80 | 0x45); // linha 2, coluna 5
    assert_eq!(d.lcd().posicao_cursor(), Some((1, 5)));
    d.comando(0x0F);
    assert!(d.lcd().cursor() && d.lcd().pisca());
}

#[test]
fn tela_desligada_nao_mostra_nada_mas_guarda_o_texto() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.texto("Oi");
    d.comando(0x08); // display off
    assert_eq!(d.lcd().texto()[0].trim(), "");
    d.comando(0x0C);
    assert_eq!(d.lcd().texto()[0].trim(), "Oi");
}

#[test]
fn deslocamento_da_tela_e_simbolos_da_rom() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.texto("0123456789ABCDEFGH");
    d.comando(0x18); // desloca a tela uma posição para a esquerda
    assert_eq!(d.lcd().texto()[0], "123456789ABCDEFG");
    d.comando(0x1C); // e duas para a direita: volta e sobra um espaço no início
    d.comando(0x1C);
    assert_eq!(d.lcd().texto()[0], " 0123456789ABCDE");
    d.comando(0x01);
    d.byte(0xDF, 1); // °
    d.texto("C");
    assert_eq!(d.lcd().texto()[0].chars().take(2).collect::<String>(), "°C");
}

#[test]
fn caractere_customizado_vai_para_a_cgram() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.comando(0x40); // CGRAM, caractere 0
    for linha in [0x00, 0x0A, 0x1F, 0x1F, 0x0E, 0x04, 0x00, 0x00] {
        d.byte(linha, 1);
    }
    d.comando(0x80);
    assert_eq!(
        &d.lcd().cgram()[..8],
        &[0x00, 0x0A, 0x1F, 0x1F, 0x0E, 0x04, 0x00, 0x00]
    );
}

#[test]
fn lcd_20x4_enderecos_das_quatro_linhas() {
    let mut d = Driver::novo("lcd2004-i2c");
    d.iniciar();
    for (i, base) in [0x00u8, 0x40, 0x14, 0x54].iter().enumerate() {
        d.comando(0x80 | base);
        d.texto(&format!("L{}", i + 1));
    }
    let t = d.lcd().texto();
    assert_eq!(t.len(), 4);
    for (i, l) in t.iter().enumerate() {
        assert_eq!(l.len(), 20);
        assert!(l.starts_with(&format!("L{}", i + 1)), "{l:?}");
    }
}

#[test]
fn endereco_0x3f_para_modulo_pcf8574a() {
    let mut d = Driver::novo("lcd1602-i2c");
    assert!(!d.m.escrever_tudo(&mut d.b, 0x3F, &[LUZ]));
    d.b.definir_propriedade(d.lcd, "endereco", 63.0).unwrap();
    assert!(d.m.escrever_tudo(&mut d.b, 0x3F, &[LUZ]));
    assert!(!d.m.escrever_tudo(&mut d.b, 0x27, &[LUZ]));
}

#[test]
fn autoscroll_o_texto_corre_para_a_esquerda_a_cada_caractere() {
    let mut d = Driver::novo("lcd1602-i2c");
    d.iniciar();
    d.comando(0x80 | 15); // setCursor(15, 0)
    d.comando(0x07); // entrada: incrementa + desloca a tela (autoscroll)
    d.texto("ABC");
    // cada escrita empurra a tela uma posição: A foi parar na coluna 12, C na 14
    assert_eq!(d.lcd().texto()[0], format!("{}ABC ", " ".repeat(12)));
}
