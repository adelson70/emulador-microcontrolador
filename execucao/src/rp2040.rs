//! Adaptador do RP2040 (crate `mcu-rp2040`) para o trait `Microcontrolador`.
//!
//! O número do pino (`PinoId`) é o do GPIO (GP0 a GP29). Os dois núcleos são emulados. O ADC lê
//! a tensão posta pelo circuito nos GPIO 26 a 29 (canais 0 a 3).

use crate::mcu::{so_saidas, EventoModo, McuLigado, ModoMcu};
use mcu_rp2040::{bootrom, Parada, Rp2040};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, PlacaInfo,
};

const FREQUENCIA: u64 = 125_000_000;
const MAGICA_UF2: [u8; 4] = [0x55, 0x46, 0x32, 0x0A];
/// GPIO do canal 0 do ADC (os canais 0 a 3 são os GPIO 26 a 29).
const PRIMEIRO_PINO_ADC: u16 = 26;

/// Canal do ADC ligado ao pino, se houver.
fn canal_adc(pino: PinoId) -> Option<usize> {
    let c = pino.0.checked_sub(PRIMEIRO_PINO_ADC)?;
    (c < 4).then_some(usize::from(c))
}

/// O tipo `EstadoPino` do crate do chip não é exportado: lê-se pelo nome da variante.
fn modo_do_estado(estado: impl std::fmt::Debug) -> ModoMcu {
    match format!("{estado:?}").as_str() {
        "Baixo" => ModoMcu::Saida(false),
        "Alto" => ModoMcu::Saida(true),
        "EntradaPullUp" => ModoMcu::EntradaPullUp,
        "EntradaPullDown" => ModoMcu::EntradaPullDown,
        _ => ModoMcu::Entrada,
    }
}

/// Raspberry Pi Pico.
pub struct Pico {
    mcu: Rp2040,
    /// O reinício do chip zera o tempo dele; o relógio emulado não volta atrás.
    base_ns: u64,
    pendentes: Vec<EventoModo>,
    parado: Option<String>,
}

impl Default for Pico {
    fn default() -> Self {
        Self::novo()
    }
}

impl Pico {
    pub fn novo() -> Self {
        Pico {
            mcu: Rp2040::novo(),
            base_ns: 0,
            pendentes: Vec::new(),
            parado: None,
        }
    }

    /// Pico que dá a partida pela bootrom oficial (B2), como a placa. A bootrom vem da pasta de
    /// dados do app; com `permitir_download`, baixa da release da Raspberry Pi e confere o
    /// SHA-256. Sem bootrom, `novo` liga direto no boot2 da flash.
    pub fn com_bootrom(permitir_download: bool) -> Result<Self, Erro> {
        let imagem = bootrom::obter(permitir_download).map_err(Erro::Firmware)?;
        let mut p = Self::novo();
        p.mcu
            .carregar_bootrom(&imagem, Some(bootrom::SHA256_IMAGEM))
            .map_err(|e| Erro::Firmware(e.to_string()))?;
        Ok(p)
    }

    /// O chip por baixo.
    pub fn chip(&self) -> &Rp2040 {
        &self.mcu
    }

    fn coletar(&mut self) {
        for e in self.mcu.tomar_eventos_pino() {
            let modo = modo_do_estado(e.estado);
            self.pendentes.push(EventoModo {
                t: Instante(self.base_ns + e.tempo_ps / 1000),
                pino: PinoId(u16::from(e.pino)),
                modo,
            });
        }
    }

    fn reiniciar_chip(&mut self) -> Result<(), Erro> {
        self.base_ns += self.mcu.tempo_ps() / 1000;
        self.mcu
            .reiniciar()
            .map_err(|e| Erro::Firmware(e.to_string()))?;
        self.pendentes.clear();
        self.parado = None;
        Ok(())
    }
}

impl Microcontrolador for Pico {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "rp2040",
            chip: "rp2040",
            placa: PlacaInfo {
                id: "raspberry-pi-pico",
                nome: "Raspberry Pi Pico (RP2040, 2 MB de flash, 264 KB de RAM)",
                flash_bytes: 2 << 20,
                psram_bytes: 0,
            },
            frequencia_hz: FREQUENCIA,
            nucleos: 2,
            uarts: 2,
        }
    }

    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        let Firmware::Arquivo(dados) = firmware else {
            return Err(Erro::Firmware(
                "o RP2040 carrega um arquivo só (.uf2, .elf ou .bin)".into(),
            ));
        };
        if nucleo::firmware::eh_elf(dados) {
            self.mcu
                .carregar_elf(dados)
                .map_err(|e| Erro::Firmware(e.to_string()))?;
        } else if dados.starts_with(&MAGICA_UF2) {
            self.mcu
                .carregar_uf2(dados)
                .map_err(|e| Erro::Firmware(e.to_string()))?;
        } else {
            self.mcu
                .carregar_binario(dados)
                .map_err(|e| Erro::Firmware(e.to_string()))?;
        }
        self.reiniciar_chip()?;
        Ok(FormatoFirmware::App)
    }

    fn reset(&mut self) {
        if let Err(e) = self.reiniciar_chip() {
            self.parado = Some(e.to_string());
        }
    }

    fn agora(&self) -> Instante {
        Instante(self.base_ns + self.mcu.tempo_ps() / 1000)
    }

    fn executar_ate(&mut self, ate: Instante) -> Estado {
        if let Some(m) = &self.parado {
            return Estado::Parado(m.clone());
        }
        if ate.ns() > self.base_ns {
            let ps = (ate.ns() - self.base_ns).saturating_mul(1000);
            match self.mcu.executar_ate_ps(ps) {
                Parada::Tempo => {}
                Parada::Breakpoint(n) => self.parado = Some(format!("breakpoint (BKPT {n})")),
                Parada::Lockup => self.parado = Some("núcleo travado (lockup)".into()),
            }
        }
        self.coletar();
        match &self.parado {
            Some(m) => Estado::Parado(m.clone()),
            None => Estado::Rodando,
        }
    }

    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        match porta {
            0 | 1 => Ok(self.mcu.uart_saida(usize::from(porta))),
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        if porta > 1 {
            return Err(Erro::PortaInexistente(porta));
        }
        for b in dados {
            self.mcu.uart_receber(usize::from(porta), *b);
        }
        Ok(())
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        let p = usize::from(pino.0);
        let estado = self.mcu.estado_pino(p)?;
        Some(match modo_do_estado(estado) {
            ModoMcu::Saida(alto) => Nivel::from(alto),
            _ => Nivel::from(self.mcu.bus.gpio.pinos[p].nivel_entrada_bruto()),
        })
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        if self.mcu.estado_pino(usize::from(pino.0)).is_none() {
            return Err(Erro::PinoInexistente(pino));
        }
        self.mcu
            .aplicar_pino(usize::from(pino.0), nivel == Nivel::Alto);
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        // O chip não guarda o "solto": o circuito faz o pull. Aqui vale o que o pad pede.
        let alto = self
            .mcu
            .estado_pino(usize::from(pino.0))
            .is_some_and(|e| modo_do_estado(e) == ModoMcu::EntradaPullUp);
        self.pino_definir(pino, Nivel::from(alto))
    }

    fn observar_pinos(&mut self, _ligado: bool) {}

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        self.coletar();
        so_saidas(std::mem::take(&mut self.pendentes))
    }

    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro> {
        let canal = canal_adc(pino).ok_or_else(|| {
            Erro::NaoSuportado(format!("{pino} não tem ADC no RP2040 (só GP26 a GP29)"))
        })?;
        self.mcu.adc_definir_mv(canal, milivolts);
        Ok(())
    }

    fn analogico_ler(&self, pino: PinoId) -> Option<u16> {
        canal_adc(pino).map(|c| self.mcu.bus.adc.codigo(c) as u16)
    }
}

impl McuLigado for Pico {
    fn eventos_modo(&mut self) -> Vec<EventoModo> {
        self.coletar();
        std::mem::take(&mut self.pendentes)
    }

    fn modo_atual(&self, pino: PinoId) -> ModoMcu {
        self.mcu
            .estado_pino(usize::from(pino.0))
            .map_or(ModoMcu::Entrada, modo_do_estado)
    }

    fn vdd(&self) -> f64 {
        3.3
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const PISCA: &[u8] = include_bytes!("../../mcus/rp2040/dados/firmware/pisca.elf");

    #[test]
    fn carrega_elf_e_le_tensao_no_adc() {
        let mut pico = Pico::novo();
        assert_eq!(pico.info().nucleos, 2);
        pico.carregar(Firmware::Arquivo(PISCA)).unwrap();
        pico.executar_ate(Instante(30_000_000));
        let led = pico
            .eventos_pino()
            .into_iter()
            .filter(|e| e.pino == PinoId(25))
            .count();
        assert!(led >= 2, "o GP25 piscou {led} vezes");
        pico.analogico_definir(PinoId(26), 1650).unwrap();
        assert_eq!(pico.analogico_ler(PinoId(26)), Some(2048));
        assert!(pico.analogico_definir(PinoId(5), 1000).is_err());
        assert_eq!(pico.analogico_ler(PinoId(5)), None);
    }
}
