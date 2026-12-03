//! Curvas de sensores resistivos (LDR e NTC) para uso com [`crate::Circuito::definir_lux`]
//! e [`crate::Circuito::definir_temperatura`].

/// LDR tipo GL5528: ~10 kΩ a 10 lux, `R = R10 · (lux/10)^-γ` com γ = 0,7.
/// Fora de [0,1 ; 100 000] lux é limitado.
pub fn ldr_ohms(lux: f64) -> f64 {
    let lux = lux.clamp(0.1, 100_000.0);
    10_000.0 * (lux / 10.0).powf(-0.7)
}

/// NTC de 10 kΩ a 25 °C e β = 3950 (o "termistor de 10k" comum), equação de β.
pub fn ntc_ohms(temp_c: f64) -> f64 {
    const BETA: f64 = 3950.0;
    const T0: f64 = 298.15;
    let t = temp_c.clamp(-55.0, 150.0) + 273.15;
    10_000.0 * (BETA * (1.0 / t - 1.0 / T0)).exp()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ldr_cai_com_a_luz() {
        assert!((ldr_ohms(10.0) - 10_000.0).abs() < 1.0);
        assert!(ldr_ohms(1000.0) < ldr_ohms(100.0));
        assert!(ldr_ohms(0.0) <= ldr_ohms(0.1) + 1e-9, "limitado em 0,1 lux");
    }

    #[test]
    fn ntc_10k_a_25_graus() {
        assert!((ntc_ohms(25.0) - 10_000.0).abs() < 1.0);
        assert!(ntc_ohms(50.0) < ntc_ohms(25.0));
        assert!(ntc_ohms(0.0) > ntc_ohms(25.0));
    }
}
