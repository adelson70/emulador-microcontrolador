//! Peças analógicas sem lógica digital: potenciômetro, LDR e NTC. Elas só dizem ao circuito
//! qual resistência/razão apresentam; quem lê o ADC é o solver do circuito.

use crate::tipos::*;

// --- potenciômetro -------------------------------------------------------------------------

pub const INFO_POT: InfoTipo = InfoTipo {
    id: "potenciometro",
    nome: "Potenciômetro",
    pinos: &["GND", "SIG", "VCC"],
    propriedades: &[
        InfoPropriedade {
            nome: "ohms",
            padrao: 10000.0,
            min: 1.0,
            max: 10_000_000.0,
            unidade: "Ω",
            descricao: "Resistência total.",
        },
        InfoPropriedade {
            nome: "posicao",
            padrao: 0.5,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "Posição do cursor: 0 = GND, 1 = VCC.",
        },
    ],
    criar: || Box::new(Potenciometro::novo()),
};

pub struct Potenciometro {
    ohms: f64,
    posicao: f64,
}

impl Potenciometro {
    pub fn novo() -> Self {
        Potenciometro {
            ohms: 10_000.0,
            posicao: 0.5,
        }
    }
    /// Resistência de SIG até GND e de SIG até VCC.
    pub fn trechos(&self) -> (f64, f64) {
        (self.ohms * self.posicao, self.ohms * (1.0 - self.posicao))
    }
}

impl Peca for Potenciometro {
    fn info(&self) -> &'static InfoTipo {
        &INFO_POT
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "ohms" => Some(self.ohms),
            "posicao" => Some(self.posicao),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO_POT, nome, valor)?;
        if nome == "ohms" {
            self.ohms = v;
        } else {
            self.posicao = v;
        }
        Ok(())
    }

    fn analogico(&self) -> Option<Analogico> {
        Some(Analogico::Razao(self.posicao))
    }

    fn estado_visual(&self) -> EstadoVisual {
        EstadoVisual::Angulo(self.posicao * 270.0)
    }
}

// --- LDR -----------------------------------------------------------------------------------

pub const INFO_LDR: InfoTipo = InfoTipo {
    id: "ldr",
    nome: "LDR (fotoresistor)",
    pinos: &["1", "2"],
    propriedades: &[
        InfoPropriedade {
            nome: "lux",
            padrao: 300.0,
            min: 0.1,
            max: 100_000.0,
            unidade: "lux",
            descricao: "Iluminação.",
        },
        InfoPropriedade {
            nome: "rl10",
            padrao: 50_000.0,
            min: 100.0,
            max: 10_000_000.0,
            unidade: "Ω",
            descricao: "Resistência a 10 lux.",
        },
        InfoPropriedade {
            nome: "gama",
            padrao: 0.7,
            min: 0.1,
            max: 2.0,
            unidade: "",
            descricao: "Inclinação da curva log-log.",
        },
    ],
    criar: || Box::new(Ldr::novo()),
};

/// R = RL10 · (10 / lux)^γ — curva log-log típica de fotoresistor (GL5528: RL10 ≈ 50 kΩ, γ ≈ 0,7).
pub struct Ldr {
    lux: f64,
    rl10: f64,
    gama: f64,
}

impl Ldr {
    pub fn novo() -> Self {
        Ldr {
            lux: 300.0,
            rl10: 50_000.0,
            gama: 0.7,
        }
    }
    pub fn ohms(&self) -> f64 {
        self.rl10 * (10.0 / self.lux).powf(self.gama)
    }
}

impl Peca for Ldr {
    fn info(&self) -> &'static InfoTipo {
        &INFO_LDR
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "lux" => Some(self.lux),
            "rl10" => Some(self.rl10),
            "gama" => Some(self.gama),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO_LDR, nome, valor)?;
        match nome {
            "lux" => self.lux = v,
            "rl10" => self.rl10 = v,
            _ => self.gama = v,
        }
        Ok(())
    }

    fn analogico(&self) -> Option<Analogico> {
        Some(Analogico::Ohms(self.ohms()))
    }
}

// --- NTC -----------------------------------------------------------------------------------

pub const INFO_NTC: InfoTipo = InfoTipo {
    id: "ntc",
    nome: "Termistor NTC",
    pinos: &["1", "2"],
    propriedades: &[
        InfoPropriedade {
            nome: "temperatura",
            padrao: 25.0,
            min: -55.0,
            max: 150.0,
            unidade: "°C",
            descricao: "Temperatura do termistor.",
        },
        InfoPropriedade {
            nome: "r25",
            padrao: 10_000.0,
            min: 100.0,
            max: 10_000_000.0,
            unidade: "Ω",
            descricao: "Resistência a 25 °C.",
        },
        InfoPropriedade {
            nome: "beta",
            padrao: 3950.0,
            min: 1000.0,
            max: 6000.0,
            unidade: "K",
            descricao: "Constante beta.",
        },
    ],
    criar: || Box::new(Ntc::novo()),
};

/// Modelo beta: R = R25 · exp(β · (1/T − 1/298,15 K)).
pub struct Ntc {
    temperatura: f64,
    r25: f64,
    beta: f64,
}

impl Ntc {
    pub fn novo() -> Self {
        Ntc {
            temperatura: 25.0,
            r25: 10_000.0,
            beta: 3950.0,
        }
    }
    pub fn ohms(&self) -> f64 {
        let t = self.temperatura + 273.15;
        self.r25 * (self.beta * (1.0 / t - 1.0 / 298.15)).exp()
    }
}

impl Peca for Ntc {
    fn info(&self) -> &'static InfoTipo {
        &INFO_NTC
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        match nome {
            "temperatura" => Some(self.temperatura),
            "r25" => Some(self.r25),
            "beta" => Some(self.beta),
            _ => None,
        }
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO_NTC, nome, valor)?;
        match nome {
            "temperatura" => self.temperatura = v,
            "r25" => self.r25 = v,
            _ => self.beta = v,
        }
        Ok(())
    }

    fn analogico(&self) -> Option<Analogico> {
        Some(Analogico::Ohms(self.ohms()))
    }
}
