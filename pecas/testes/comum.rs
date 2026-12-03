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

/// UART do lado do MCU, por software: manda bytes 8N1 dirigindo a rede.
pub fn mcu_uart_enviar(b: &mut Banco, rede: usize, baud: f64, bytes: &[u8]) {
    let bit = 1e9 / baud;
    for &byte in bytes {
        let t0 = b.agora();
        let bits = std::iter::once(false)
            .chain((0..8).map(|i| byte & (1 << i) != 0))
            .chain(std::iter::once(true));
        for (k, v) in bits.enumerate() {
            let alvo = t0 + (k as f64 * bit).round() as Ns;
            b.rodar_ate(alvo);
            b.mcu_dirigir(rede, Saida::de_bit(v));
        }
        b.rodar_ate(t0 + (10.0 * bit).round() as Ns);
    }
}

/// UART do lado do MCU, por software: decodifica o que passou na rede entre `desde` e `ate`
/// (olhando o histórico), amostrando no meio de cada bit.
pub fn mcu_uart_ler(b: &Banco, rede: usize, baud: f64, desde: Ns, ate: Ns) -> Vec<u8> {
    let bit = 1e9 / baud;
    let mut out = vec![];
    let mut t = desde;
    let h = b.historico(rede);
    // próxima descida depois de t
    while let Some(&(ini, _)) = h.iter().find(|(ht, n)| *ht >= t && *n == Nivel::Baixo) {
        if ini + (10.0 * bit) as Ns > ate {
            break;
        }
        let amostra = |k: f64| b.nivel_em(rede, ini + (k * bit).round() as Ns).alto();
        let mut v = 0u8;
        for i in 0..8 {
            v |= u8::from(amostra(1.5 + i as f64)) << i;
        }
        assert!(amostra(9.5), "stop bit baixo em {ini}");
        out.push(v);
        t = ini + (9.5 * bit) as Ns;
    }
    out
}

/// Mestre 1-Wire por software, com os tempos da nota de aplicação 126 da Maxim
/// (A = 6, B = 64, C = 60, D = 10, E = 9, F = 55, H = 480, I = 70, J = 410 µs).
pub struct MestreUmFio {
    pub fio: usize,
}

impl MestreUmFio {
    pub fn novo(b: &mut Banco, fio: usize) -> Self {
        b.mcu_dirigir(fio, Saida::Solto);
        MestreUmFio { fio }
    }

    /// Reset; devolve se alguém respondeu presença.
    pub fn reset(&self, b: &mut Banco) -> bool {
        b.mcu_dirigir(self.fio, Saida::Baixo);
        b.avancar(480 * US);
        b.mcu_dirigir(self.fio, Saida::Solto);
        b.avancar(70 * US);
        let presenca = b.nivel(self.fio) == Nivel::Baixo;
        b.avancar(410 * US);
        presenca
    }

    pub fn escrever_bit(&self, b: &mut Banco, bit: bool) {
        b.mcu_dirigir(self.fio, Saida::Baixo);
        if bit {
            b.avancar(6 * US);
            b.mcu_dirigir(self.fio, Saida::Solto);
            b.avancar(64 * US);
        } else {
            b.avancar(60 * US);
            b.mcu_dirigir(self.fio, Saida::Solto);
            b.avancar(10 * US);
        }
    }

    pub fn ler_bit(&self, b: &mut Banco) -> bool {
        b.mcu_dirigir(self.fio, Saida::Baixo);
        b.avancar(6 * US);
        b.mcu_dirigir(self.fio, Saida::Solto);
        b.avancar(9 * US);
        let v = b.nivel(self.fio).alto();
        b.avancar(55 * US);
        v
    }

    pub fn escrever(&self, b: &mut Banco, byte: u8) {
        for i in 0..8 {
            self.escrever_bit(b, byte & (1 << i) != 0);
        }
    }

    pub fn ler(&self, b: &mut Banco) -> u8 {
        (0..8).fold(0, |v, i| v | (u8::from(self.ler_bit(b)) << i))
    }
}
