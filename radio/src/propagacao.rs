//! Propagação: perda de percurso pela distância (modelo log-distância) e ruído térmico.

/// Perda no espaço livre a 1 m (dB) para a frequência dada.
/// FSPL(d, f) = 20·log10(d) + 20·log10(f) − 147,55 (d em m, f em Hz).
pub fn perda_1m_db(frequencia_hz: u64) -> f64 {
    20.0 * (frequencia_hz.max(1) as f64).log10() - 147.55
}

/// Perda de percurso (dB) a `distancia_m`: espaço livre até 1 m e, dali em diante, expoente
/// `n` (2 = espaço livre, 2,7–3,5 = dentro de casa). Abaixo de 1 m conta como 1 m.
pub fn perda_percurso_db(distancia_m: f64, frequencia_hz: u64, expoente: f64) -> f64 {
    let d = if distancia_m.is_finite() {
        distancia_m.max(1.0)
    } else {
        f64::MAX
    };
    perda_1m_db(frequencia_hz) + 10.0 * expoente * d.log10()
}

/// Piso de ruído térmico (dBm) para a largura de banda dada, com figura de ruído de 6 dB.
pub fn ruido_dbm(largura_hz: f64) -> f64 {
    -174.0 + 10.0 * largura_hz.max(1.0).log10() + 6.0
}

/// Distância (m) em que o sinal cai até a sensibilidade: o "alcance" de um enlace.
pub fn alcance_m(
    potencia_dbm: f64,
    sensibilidade_dbm: f64,
    frequencia_hz: u64,
    expoente: f64,
) -> f64 {
    let margem = potencia_dbm - sensibilidade_dbm - perda_1m_db(frequencia_hz);
    if margem <= 0.0 {
        return 1.0;
    }
    10f64.powf(margem / (10.0 * expoente))
}
