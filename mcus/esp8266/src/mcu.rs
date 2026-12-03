//! O ESP8266 pelo trait comum `nucleo::Microcontrolador` (o que laboratório e CLI usam).

use crate::{imagem, Esp8266, Estado as EstadoLocal, CICLOS_POR_SEGUNDO, DESLOCAMENTO_APP_ARDUINO};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId, Relogio,
};

fn relogio() -> Relogio {
    Relogio::novo(CICLOS_POR_SEGUNDO)
}

impl Esp8266 {
    fn gpio_valido(pino: PinoId) -> Result<u8, Erro> {
        u8::try_from(pino.0)
            .ok()
            .filter(|&p| p < crate::perifericos::PINOS)
            .ok_or(Erro::PinoInexistente(pino))
    }
}

impl Microcontrolador for Esp8266 {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "esp8266",
            chip: "esp8266",
            placa: self.placa.info(),
            frequencia_hz: CICLOS_POR_SEGUNDO,
            nucleos: 1,
            uarts: 2,
        }
    }

    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        if self.ciclos > 0 {
            return Err(Erro::Estado(
                "o firmware só pode ser trocado antes de começar a rodar".into(),
            ));
        }
        let Firmware::Arquivo(dados) = firmware else {
            return Err(Erro::NaoSuportado(
                "o ESP8266 carrega um arquivo só (imagem do esptool ou ELF)".into(),
            ));
        };
        let erro = |e: crate::ErroMcu| Erro::Firmware(e.to_string());
        if nucleo::firmware::eh_elf(dados) {
            self.carregar_elf(dados).map_err(erro)?;
            return Ok(FormatoFirmware::Elf);
        }
        if dados.first() != Some(&imagem::MAGIC) {
            return Err(Erro::Firmware(
                "formato não reconhecido: o ESP8266 aceita imagem 0xE9 (esptool/Arduino) ou ELF"
                    .into(),
            ));
        }
        if dados.get(DESLOCAMENTO_APP_ARDUINO) == Some(&imagem::MAGIC) {
            self.carregar_imagem_flash(dados).map_err(erro)?;
            Ok(FormatoFirmware::ImagemFlash)
        } else {
            self.carregar_imagem(dados).map_err(erro)?;
            Ok(FormatoFirmware::App)
        }
    }

    fn reset(&mut self) {
        self.apertar_reset();
    }

    fn agora(&self) -> Instante {
        relogio().instante(self.ciclos)
    }

    fn executar_ate(&mut self, ate: Instante) -> Estado {
        let alvo = relogio().ciclos(ate);
        let estado = if alvo > self.ciclos {
            self.rodar_ciclos(alvo - self.ciclos)
        } else {
            match self.parada() {
                Some(p) => EstadoLocal::Parado(p.clone()),
                None => EstadoLocal::Rodando,
            }
        };
        match estado {
            EstadoLocal::Rodando => Estado::Rodando,
            EstadoLocal::Parado(p) => Estado::Parado(p.to_string()),
        }
    }

    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        match porta {
            0 => Ok(self.uart_saida()),
            1 => Ok(self.uart1_saida()),
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        match porta {
            0 => {
                self.uart0_receber(dados);
                Ok(())
            }
            1 => Err(Erro::NaoSuportado(
                "a UART1 do ESP8266 só transmite (o RX dela é pino da flash)".into(),
            )),
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        let p = Self::gpio_valido(pino).ok()?;
        self.gpio_ler(p).map(Nivel::from)
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        let p = Self::gpio_valido(pino)?;
        self.gpio_definir(p, nivel.into());
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        let p = Self::gpio_valido(pino)?;
        self.gpio_soltar(p);
        Ok(())
    }

    fn observar_pinos(&mut self, ligado: bool) {
        self.gpio_observar(ligado);
    }

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        let r = relogio();
        self.gpio_eventos()
            .into_iter()
            .map(|e| EventoPino {
                pino: PinoId(u16::from(e.pino)),
                nivel: Nivel::from(e.nivel),
                t: r.instante(e.ciclo),
            })
            .collect()
    }

    fn analogico_definir(&mut self, pino: PinoId, _milivolts: u32) -> Result<(), Erro> {
        Err(Erro::NaoSuportado(format!(
            "o ADC (A0/TOUT) do ESP8266 ainda não é emulado ({pino})"
        )))
    }

    fn analogico_ler(&self, _pino: PinoId) -> Option<u16> {
        None
    }
}
