//! Chip de mentira para os testes: escreve uma mensagem na serial ao ligar, pisca um pino com
//! meio período fixo (tempo emulado exato) e devolve em maiúsculas o que chega pela serial.
//! Determinístico e rápido, sem ROM nem compilador.

#![allow(dead_code)]

use execucao::{EventoModo, McuLigado, ModoMcu};
use laboratorio::Laboratorio;
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, PlacaInfo,
};
use serde_json::Value;

pub struct Pisca {
    t: Instante,
    pino: u16,
    meio_ns: u64,
    nivel: bool,
    proxima: u64,
    configurado: bool,
    mensagem: String,
    resto: Vec<u8>,
    pendentes: Vec<EventoModo>,
    saida: Vec<u8>,
}

impl Pisca {
    /// Pisca `pino` a `hz` e escreve `mensagem` ao ligar.
    pub fn novo(pino: u16, hz: f64, mensagem: &str) -> Pisca {
        let meio_ns = (500_000_000.0 / hz) as u64;
        Pisca {
            t: Instante::ZERO,
            pino,
            meio_ns,
            nivel: false,
            proxima: meio_ns,
            configurado: false,
            mensagem: mensagem.to_string(),
            resto: vec![],
            pendentes: vec![],
            saida: vec![],
        }
    }
}

impl Microcontrolador for Pisca {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "esp32",
            chip: "pisca-falso",
            placa: PlacaInfo {
                id: "falso",
                nome: "falso",
                flash_bytes: 0,
                psram_bytes: 0,
            },
            frequencia_hz: 1_000_000,
            nucleos: 1,
            uarts: 1,
        }
    }
    fn carregar(&mut self, _: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        Ok(FormatoFirmware::App)
    }
    fn reset(&mut self) {
        self.nivel = false;
        self.configurado = false;
        self.proxima = self.t.ns() + self.meio_ns;
        self.saida.clear();
        self.resto.clear();
    }
    fn agora(&self) -> Instante {
        self.t
    }
    fn executar_ate(&mut self, ate: Instante) -> Estado {
        if !self.resto.is_empty() {
            let resto = std::mem::take(&mut self.resto);
            self.saida.extend(resto);
        }
        if !self.configurado {
            self.configurado = true;
            self.pendentes.push(EventoModo {
                t: self.t,
                pino: PinoId(self.pino),
                modo: ModoMcu::Saida(false),
            });
            // a mensagem sai em dois pedaços (o segundo no passo seguinte), cortando um
            // caractere de dois bytes ao meio quando houver ("Olá")
            let b = format!("{}\n", self.mensagem).into_bytes();
            let meio = b.len().min(3);
            self.saida.extend(&b[..meio]);
            self.resto = b[meio..].to_vec();
        }
        while self.proxima <= ate.ns() {
            self.nivel = !self.nivel;
            self.pendentes.push(EventoModo {
                t: Instante(self.proxima),
                pino: PinoId(self.pino),
                modo: ModoMcu::Saida(self.nivel),
            });
            self.proxima += self.meio_ns;
        }
        self.t = self.t.max(ate);
        Estado::Rodando
    }
    fn uart_ler(&mut self, _: u8) -> Result<Vec<u8>, Erro> {
        Ok(std::mem::take(&mut self.saida))
    }
    fn uart_escrever(&mut self, _: u8, dados: &[u8]) -> Result<(), Erro> {
        let txt = String::from_utf8_lossy(dados).to_uppercase();
        self.saida.extend(format!("ECO:{txt}\n").into_bytes());
        Ok(())
    }
    fn pino_ler(&self, p: PinoId) -> Option<Nivel> {
        (p.0 == self.pino).then_some(Nivel::from(self.nivel))
    }
    fn pino_definir(&mut self, _: PinoId, _: Nivel) -> Result<(), Erro> {
        Ok(())
    }
    fn pino_soltar(&mut self, _: PinoId) -> Result<(), Erro> {
        Ok(())
    }
    fn observar_pinos(&mut self, _: bool) {}
    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        vec![]
    }
    fn analogico_definir(&mut self, _: PinoId, _: u32) -> Result<(), Erro> {
        Ok(())
    }
    fn analogico_ler(&self, _: PinoId) -> Option<u16> {
        None
    }
}

impl McuLigado for Pisca {
    fn eventos_modo(&mut self) -> Vec<EventoModo> {
        std::mem::take(&mut self.pendentes)
    }
    fn modo_atual(&self, p: PinoId) -> ModoMcu {
        if self.configurado && p.0 == self.pino {
            ModoMcu::Saida(self.nivel)
        } else {
            ModoMcu::Entrada
        }
    }
    fn vdd(&self) -> f64 {
        3.3
    }
}

/// Fábrica que entrega sempre um `Pisca` com estes parâmetros.
pub fn fabrica_pisca(
    pino: u16,
    hz: f64,
    mensagem: &'static str,
) -> impl FnMut(&Laboratorio, &str, &Value) -> Result<Box<dyn McuLigado>, String> {
    move |_, _, _| Ok(Box::new(Pisca::novo(pino, hz, mensagem)) as Box<dyn McuLigado>)
}
