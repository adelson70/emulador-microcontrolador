//! Botão com rebote (bounce) configurável e determinístico.

/// Rebote mecânico: ao pressionar/soltar, o contato oscila antes de assentar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rebote {
    /// Duração total da oscilação, em microssegundos.
    pub duracao_us: u64,
    /// Quantas vezes o contato "volta" antes de assentar (cada uma são 2 trocas extras).
    pub repeticoes: u32,
}

impl Rebote {
    /// Contato ideal: troca uma vez, sem oscilar.
    pub const NENHUM: Rebote = Rebote {
        duracao_us: 0,
        repeticoes: 0,
    };
    /// Botão táctil comum: ~2 ms e 2 retornos.
    pub const TIPICO: Rebote = Rebote {
        duracao_us: 2000,
        repeticoes: 2,
    };
}

#[derive(Clone, Debug)]
pub(crate) struct Botao {
    pub a: usize,
    pub b: usize,
    pub rebote: Rebote,
    /// Contato fechado agora (já considera o rebote até o último `avancar`).
    pub contato: bool,
    /// Posição final desejada (pressionado = fechado).
    pub alvo: bool,
    /// Instantes (µs) das trocas de contato ainda por acontecer, em ordem.
    fila: Vec<u64>,
    prox: usize,
    contador: u64,
}

impl Botao {
    pub fn novo(a: usize, b: usize, rebote: Rebote) -> Self {
        Botao {
            a,
            b,
            rebote,
            contato: false,
            alvo: false,
            fila: Vec::new(),
            prox: 0,
            contador: 0,
        }
    }

    /// Pede nova posição no instante `t_us`; devolve se o contato mudou já neste instante.
    pub fn mover(&mut self, alvo: bool, t_us: u64, semente: u64) -> bool {
        if self.alvo == alvo {
            return false;
        }
        self.alvo = alvo;
        self.contador += 1;
        self.agendar(t_us, semente);
        self.avancar(t_us)
    }

    fn agendar(&mut self, t0: u64, semente: u64) {
        self.fila.clear();
        self.prox = 0;
        let extras = if self.rebote.duracao_us == 0 {
            0
        } else {
            self.rebote.repeticoes
        };
        let n = 2 * extras + u32::from(self.contato != self.alvo);
        if n == 0 {
            return;
        }
        let fatia = (self.rebote.duracao_us / u64::from(n)).max(2);
        let mut estado = semente ^ self.contador.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ t0 | 1;
        for i in 0..u64::from(n) {
            if i == 0 {
                self.fila.push(t0);
                continue;
            }
            // xorshift64: jitter reprodutível dentro da fatia.
            estado ^= estado << 13;
            estado ^= estado >> 7;
            estado ^= estado << 17;
            self.fila.push(t0 + i * fatia + estado % (fatia / 2 + 1));
        }
    }

    /// Aplica as trocas vencidas até `t_us`; devolve se o contato mudou.
    pub fn avancar(&mut self, t_us: u64) -> bool {
        let mut mudou = false;
        while self.prox < self.fila.len() && self.fila[self.prox] <= t_us {
            self.contato = !self.contato;
            self.prox += 1;
            mudou = true;
        }
        mudou
    }

    pub fn proxima_troca(&self) -> Option<u64> {
        self.fila.get(self.prox).copied()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sem_rebote_troca_uma_vez() {
        let mut b = Botao::novo(1, 2, Rebote::NENHUM);
        assert!(b.mover(true, 100, 7));
        assert!(b.contato);
        assert_eq!(b.proxima_troca(), None);
    }

    #[test]
    fn rebote_oscila_e_assenta_no_alvo() {
        let mut b = Botao::novo(1, 2, Rebote::TIPICO);
        assert!(b.mover(true, 1000, 7));
        let mut trocas = 1;
        let mut t = 1000;
        while let Some(p) = b.proxima_troca() {
            assert!(p >= t && p <= 1000 + 2000 + 2);
            t = p;
            assert!(b.avancar(p));
            trocas += 1;
        }
        assert_eq!(trocas, 5); // 1 + 2 repetições x 2
        assert!(b.contato, "assenta fechado");
        // soltar: assenta aberto
        assert!(b.mover(false, 50_000, 7));
        while let Some(p) = b.proxima_troca() {
            b.avancar(p);
        }
        assert!(!b.contato);
    }

    #[test]
    fn mesma_semente_mesmos_instantes() {
        let mut a = Botao::novo(1, 2, Rebote::TIPICO);
        let mut b = Botao::novo(1, 2, Rebote::TIPICO);
        a.mover(true, 10, 3);
        b.mover(true, 10, 3);
        assert_eq!(a.fila, b.fila);
    }
}
