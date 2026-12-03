//! Módulo GPS por UART (tipo u-blox NEO-6M): manda frases NMEA 0183 uma vez por segundo.
//!
//! A cada segundo (1 Hz, padrão do NEO-6M) saem `$GPRMC` e `$GPGGA` em 8N1 a `baud` (padrão
//! 9600). Checksum = XOR dos caracteres entre `$` e `*`, em dois dígitos hexadecimais; cada frase
//! termina em `\r\n`. Sem fixo, `RMC` vem com status `V` e `GGA` com qualidade 0 e campos de
//! posição vazios. A hora UTC começa em 00:00:00 de 01/01/2026 no instante 0 da emulação e anda
//! com o tempo emulado.

use crate::agenda::Agenda;
use crate::tipos::*;
use crate::uart::TransmissorUart;

pub const INFO: InfoTipo = InfoTipo {
    id: "gps-neo6m",
    nome: "Módulo GPS (NEO-6M, NMEA por UART)",
    pinos: &["VCC", "GND", "TX", "RX"],
    propriedades: &[
        InfoPropriedade {
            nome: "latitude",
            padrao: -28.6775,
            min: -90.0,
            max: 90.0,
            unidade: "°",
            descricao: "Latitude em graus decimais (negativo = sul).",
        },
        InfoPropriedade {
            nome: "longitude",
            padrao: -49.3697,
            min: -180.0,
            max: 180.0,
            unidade: "°",
            descricao: "Longitude em graus decimais (negativo = oeste).",
        },
        InfoPropriedade {
            nome: "altitude",
            padrao: 46.0,
            min: -500.0,
            max: 20000.0,
            unidade: "m",
            descricao: "Altitude acima do nível do mar.",
        },
        InfoPropriedade {
            nome: "velocidade_kmh",
            padrao: 0.0,
            min: 0.0,
            max: 2000.0,
            unidade: "km/h",
            descricao: "Velocidade sobre o solo (sai em nós no RMC).",
        },
        InfoPropriedade {
            nome: "curso",
            padrao: 0.0,
            min: 0.0,
            max: 360.0,
            unidade: "°",
            descricao: "Rumo em relação ao norte verdadeiro.",
        },
        InfoPropriedade {
            nome: "satelites",
            padrao: 8.0,
            min: 0.0,
            max: 24.0,
            unidade: "",
            descricao: "Satélites em uso (campo do GGA).",
        },
        InfoPropriedade {
            nome: "fixo",
            padrao: 1.0,
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = posição válida; 0 = procurando satélites (sem posição).",
        },
        InfoPropriedade {
            nome: "baud",
            padrao: 9600.0,
            min: 4800.0,
            max: 115200.0,
            unidade: "bit/s",
            descricao: "Velocidade da UART do módulo (8N1).",
        },
    ],
    criar: || Box::new(Gps::novo()),
};

const PINO_TX: usize = 2;
const NOMES: [&str; 8] = [
    "latitude",
    "longitude",
    "altitude",
    "velocidade_kmh",
    "curso",
    "satelites",
    "fixo",
    "baud",
];

/// Checksum NMEA: XOR de tudo entre `$` e `*`.
pub fn checksum_nmea(corpo: &str) -> u8 {
    corpo.bytes().fold(0, |a, b| a ^ b)
}

/// Monta `$corpo*CS\r\n`.
pub fn frase_nmea(corpo: &str) -> String {
    format!("${corpo}*{:02X}\r\n", checksum_nmea(corpo))
}

/// Graus decimais → (`ddmm.mmmmm`, hemisfério), com `graus_digitos` dígitos de grau.
fn coordenada(v: f64, graus_digitos: usize, pos: char, neg: char) -> (String, char) {
    let a = v.abs();
    let mut graus = a.trunc();
    let mut minutos = ((a - graus) * 60.0 * 100_000.0).round() / 100_000.0;
    if minutos >= 60.0 {
        graus += 1.0;
        minutos -= 60.0;
    }
    let texto = format!("{:0w$}{:08.5}", graus as u32, minutos, w = graus_digitos);
    (texto, if v < 0.0 { neg } else { pos })
}

pub struct Gps {
    v: [f64; 8],
    tx: TransmissorUart,
    agenda: Agenda,
    proximo_segundo: Ns,
    frases: u32,
}

impl Gps {
    pub fn novo() -> Self {
        let mut agenda = Agenda::default();
        // linha ociosa em alto desde o começo
        agenda.agendar(EventoPeca::Pino {
            t: 0,
            pino: PINO_TX,
            saida: Saida::Alto,
        });
        Gps {
            v: [-28.6775, -49.3697, 46.0, 0.0, 0.0, 8.0, 1.0, 9600.0],
            tx: TransmissorUart::novo(PINO_TX, 9600.0),
            agenda,
            proximo_segundo: S,
            frases: 0,
        }
    }

    /// Quantas rajadas (RMC + GGA) já foram agendadas.
    pub fn rajadas(&self) -> u32 {
        self.frases
    }

    /// As frases que o módulo manda no segundo `segundos` (hora UTC desde 00:00:00).
    pub fn frases_em(&self, segundos: u64) -> String {
        let [lat, lon, alt, kmh, curso, sats, fixo, _] = self.v;
        let h = (segundos / 3600) % 24;
        let m = (segundos / 60) % 60;
        let s = segundos % 60;
        let dia = 1 + segundos / 86_400;
        let hora = format!("{h:02}{m:02}{s:02}.00");
        let data = format!("{:02}0126", dia.min(31));
        let fixo = fixo >= 0.5;
        let (la, ns) = coordenada(lat, 2, 'N', 'S');
        let (lo, ew) = coordenada(lon, 3, 'E', 'W');
        let rmc = if fixo {
            format!(
                "GPRMC,{hora},A,{la},{ns},{lo},{ew},{:.3},{:.2},{data},,,A",
                kmh / 1.852,
                curso
            )
        } else {
            format!("GPRMC,{hora},V,,,,,,,{data},,,N")
        };
        let gga = if fixo {
            format!(
                "GPGGA,{hora},{la},{ns},{lo},{ew},1,{:02},1.00,{alt:.1},M,0.0,M,,",
                sats as u32
            )
        } else {
            format!("GPGGA,{hora},,,,,0,{:02},99.99,,,,,,", sats as u32)
        };
        frase_nmea(&rmc) + &frase_nmea(&gga)
    }
}

impl Peca for Gps {
    fn info(&self) -> &'static InfoTipo {
        &INFO
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        NOMES.iter().position(|n| *n == nome).map(|i| self.v[i])
    }

    fn definir_propriedade(
        &mut self,
        _t: Ns,
        nome: &str,
        valor: f64,
        _s: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(&INFO, nome, valor)?;
        let i = NOMES.iter().position(|n| *n == nome).expect("validado");
        self.v[i] = v;
        if nome == "baud" {
            self.tx.definir_baud(v);
        }
        Ok(())
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        while self.proximo_segundo <= ate {
            let t = self.proximo_segundo;
            let texto = self.frases_em(t / S);
            self.tx.enviar(t, texto.as_bytes(), &mut self.agenda);
            self.frases += 1;
            self.proximo_segundo += S;
        }
        self.agenda.emitir_ate(ate, saidas);
    }

    fn proximo_evento(&self) -> Option<Ns> {
        Some(
            self.agenda
                .proximo()
                .map_or(self.proximo_segundo, |a| a.min(self.proximo_segundo)),
        )
    }
}
