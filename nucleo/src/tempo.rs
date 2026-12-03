//! O relógio emulado único (D13).
//!
//! Um só relógio governa CPU, periféricos, peças e rede virtual. O tempo emulado é medido em
//! nanossegundos inteiros desde o início do dispositivo; nada aqui lê o relógio do PC, então a
//! mesma entrada dá sempre a mesma saída.

use std::fmt;
use std::ops::{Add, Sub};
use std::time::Duration;

const NS_POR_S: u128 = 1_000_000_000;

/// Um ponto no tempo emulado, em nanossegundos desde o boot do dispositivo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instante(pub u64);

impl Instante {
    pub const ZERO: Instante = Instante(0);

    pub fn de_ns(ns: u64) -> Self {
        Instante(ns)
    }

    pub fn de_ms(ms: u64) -> Self {
        Instante(ms.saturating_mul(1_000_000))
    }

    /// Instante a `s` segundos do início; valor negativo ou NaN vira zero.
    pub fn de_segundos(s: f64) -> Self {
        if s.is_finite() && s > 0.0 {
            Instante((s * 1e9).min(u64::MAX as f64) as u64)
        } else {
            Instante::ZERO
        }
    }

    pub fn ns(self) -> u64 {
        self.0
    }

    pub fn segundos(self) -> f64 {
        self.0 as f64 / 1e9
    }

    /// Tempo decorrido desde o início, como `Duration`.
    pub fn desde_inicio(self) -> Duration {
        Duration::from_nanos(self.0)
    }
}

impl Add<Duration> for Instante {
    type Output = Instante;
    fn add(self, d: Duration) -> Instante {
        Instante(
            self.0
                .saturating_add(u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)),
        )
    }
}

impl Sub for Instante {
    type Output = Duration;
    /// Distância entre dois instantes (zero se `rhs` é posterior).
    fn sub(self, rhs: Instante) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(rhs.0))
    }
}

impl fmt::Display for Instante {
    /// `1.234567890 s`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{:09} s",
            self.0 / 1_000_000_000,
            self.0 % 1_000_000_000
        )
    }
}

/// Converte entre ciclos de CPU e [`Instante`] para uma frequência fixa.
///
/// A conta é inteira (sem `f64`), então a conversão é exata e reprodutível. `instante` arredonda
/// para baixo e `ciclos` para cima, de modo que
/// `instante(ciclos(t)) >= t`: quem pede "rode até `t`" nunca fica um nanossegundo antes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relogio {
    hz: u64,
}

impl Relogio {
    /// `hz` precisa ser maior que zero.
    pub fn novo(hz: u64) -> Self {
        assert!(hz > 0, "frequência do relógio precisa ser maior que zero");
        Relogio { hz }
    }

    pub fn hz(&self) -> u64 {
        self.hz
    }

    /// Instante (arredondado para baixo) em que a contagem chega a `ciclos`.
    pub fn instante(&self, ciclos: u64) -> Instante {
        let ns = u128::from(ciclos) * NS_POR_S / u128::from(self.hz);
        Instante(u64::try_from(ns).unwrap_or(u64::MAX))
    }

    /// Menor contagem de ciclos que alcança o instante `t` (arredondada para cima).
    pub fn ciclos(&self, t: Instante) -> u64 {
        let c = (u128::from(t.0) * u128::from(self.hz)).div_ceil(NS_POR_S);
        u64::try_from(c).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn conversao_e_exata_em_frequencia_redonda() {
        let r = Relogio::novo(240_000_000);
        assert_eq!(r.instante(240_000_000), Instante(1_000_000_000));
        assert_eq!(r.ciclos(Instante(1_000_000_000)), 240_000_000);
        assert_eq!(r.ciclos(Instante::ZERO), 0);
    }

    #[test]
    fn ir_ate_t_nunca_fica_antes_de_t() {
        let r = Relogio::novo(240_000_000);
        for ns in [1u64, 3, 4, 5, 7, 999, 1_000_001, 123_456_789_123] {
            let t = Instante(ns);
            assert!(r.instante(r.ciclos(t)) >= t, "ns={ns}");
        }
    }

    #[test]
    fn nao_estoura_com_tempos_enormes() {
        let r = Relogio::novo(240_000_000);
        let t = Instante(u64::MAX);
        assert!(r.ciclos(t) < u64::MAX);
        assert!(r.instante(r.ciclos(t)) >= Instante(u64::MAX - 5));
        assert_eq!(r.instante(u64::MAX), Instante(u64::MAX), "satura");
    }

    #[test]
    fn instante_em_texto_e_aritmetica() {
        assert_eq!(Instante(1_234_567_890).to_string(), "1.234567890 s");
        assert_eq!(
            Instante::de_ms(2) + Duration::from_micros(500),
            Instante(2_500_000)
        );
        assert_eq!(Instante(5) - Instante(9), Duration::ZERO);
        assert_eq!(Instante::de_segundos(-1.0), Instante::ZERO);
        assert_eq!(Instante::de_segundos(0.5), Instante(500_000_000));
    }
}
