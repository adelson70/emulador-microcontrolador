//! Ajudantes dos testes: mestre I2C e SPI "bit-banging" sobre o `Banco`.
#![allow(dead_code)]

use pecas::{Banco, Nivel, Ns, Saida, US};

/// Mestre I2C a 100 kHz (meio período de 5 µs), como um `Wire` por software.
pub struct MestreI2c {
    pub scl: usize,
    pub sda: usize,
}

impl MestreI2c {
    pub fn novo(b: &mut Banco, scl: usize, sda: usize) -> Self {
        // o barramento começa livre (alto pelo pull-up)
        b.mcu_dirigir(scl, Saida::Solto);
        b.mcu_dirigir(sda, Saida::Solto);
        MestreI2c { scl, sda }
    }

    fn meio(&self, b: &mut Banco) {
        b.avancar(5 * US);
    }

    pub fn start(&self, b: &mut Banco) {
        b.mcu_dirigir(self.sda, Saida::Solto);
        b.mcu_dirigir(self.scl, Saida::Solto);
        self.meio(b);
        b.mcu_dirigir(self.sda, Saida::Baixo);
        self.meio(b);
        b.mcu_dirigir(self.scl, Saida::Baixo);
    }

    pub fn stop(&self, b: &mut Banco) {
        b.mcu_dirigir(self.sda, Saida::Baixo);
        self.meio(b);
        b.mcu_dirigir(self.scl, Saida::Solto);
        self.meio(b);
        b.mcu_dirigir(self.sda, Saida::Solto);
        self.meio(b);
    }

    fn bit(&self, b: &mut Banco, valor: bool) -> bool {
        b.mcu_dirigir(self.sda, if valor { Saida::Solto } else { Saida::Baixo });
        self.meio(b);
        b.mcu_dirigir(self.scl, Saida::Solto);
        let lido = b.nivel(self.sda).alto();
        self.meio(b);
        b.mcu_dirigir(self.scl, Saida::Baixo);
        lido
    }

    /// Envia um byte; devolve `true` se o escravo deu ACK.
    pub fn escrever(&self, b: &mut Banco, byte: u8) -> bool {
        for i in (0..8).rev() {
            self.bit(b, byte & (1 << i) != 0);
        }
        let nack = self.bit(b, true); // solta SDA no 9º pulso e lê
        !nack
    }

    /// Lê um byte; `ack` = o mestre confirma (há mais bytes).
    pub fn ler(&self, b: &mut Banco, ack: bool) -> u8 {
        let mut v = 0u8;
        for _ in 0..8 {
            v = (v << 1) | u8::from(self.bit(b, true));
        }
        self.bit(b, !ack);
        b.mcu_dirigir(self.sda, Saida::Solto);
        v
    }

    /// START + endereço + bytes + STOP. Devolve se tudo teve ACK.
    pub fn escrever_tudo(&self, b: &mut Banco, endereco: u8, dados: &[u8]) -> bool {
        self.start(b);
        let mut ok = self.escrever(b, endereco << 1);
        for d in dados {
            ok &= self.escrever(b, *d);
        }
        self.stop(b);
        ok
    }

    /// Escreve `escrita`, START repetido e lê `n` bytes.
    pub fn escrever_e_ler(&self, b: &mut Banco, endereco: u8, escrita: &[u8], n: usize) -> Vec<u8> {
        self.start(b);
        assert!(
            self.escrever(b, endereco << 1),
            "sem ACK no endereço de escrita"
        );
        for d in escrita {
            assert!(self.escrever(b, *d), "sem ACK no dado");
        }
        self.start(b); // START repetido
        assert!(
            self.escrever(b, endereco << 1 | 1),
            "sem ACK no endereço de leitura"
        );
        let v = (0..n).map(|i| self.ler(b, i + 1 < n)).collect();
        self.stop(b);
        v
    }
}

/// Mestre SPI modo 0, ~500 kHz.
pub struct MestreSpi {
    pub cs: usize,
    pub sck: usize,
    pub mosi: usize,
    pub miso: usize,
}

impl MestreSpi {
    pub fn novo(b: &mut Banco, cs: usize, sck: usize, mosi: usize, miso: usize) -> Self {
        b.mcu_dirigir(cs, Saida::Alto);
        b.mcu_dirigir(sck, Saida::Baixo);
        b.mcu_dirigir(mosi, Saida::Alto);
        MestreSpi {
            cs,
            sck,
            mosi,
            miso,
        }
    }

    pub fn selecionar(&self, b: &mut Banco) {
        b.mcu_dirigir(self.cs, Saida::Baixo);
        b.avancar(US);
    }

    pub fn liberar(&self, b: &mut Banco) {
        b.avancar(US);
        b.mcu_dirigir(self.cs, Saida::Alto);
        b.avancar(US);
    }

    pub fn trocar(&self, b: &mut Banco, byte: u8) -> u8 {
        let mut r = 0u8;
        for i in (0..8).rev() {
            b.mcu_dirigir(self.mosi, Saida::de_bit(byte & (1 << i) != 0));
            b.avancar(US);
            b.mcu_dirigir(self.sck, Saida::Alto);
            r = (r << 1) | u8::from(b.nivel(self.miso) == Nivel::Alto);
            b.avancar(US);
            b.mcu_dirigir(self.sck, Saida::Baixo);
        }
        r
    }
}

/// Espera (como um `while(digitalRead)` com passo de 1 µs) o nível na rede, olhando o passado
/// registrado do banco. Devolve o instante em que o nível aparece, até `limite_us` depois de `desde`.
pub fn esperar_nivel(
    b: &Banco,
    rede: usize,
    desde: Ns,
    nivel: Nivel,
    limite_us: u64,
) -> Option<Ns> {
    (0..=limite_us)
        .map(|i| desde + i * US)
        .find(|t| b.nivel_em(rede, *t) == nivel)
}
