//! O ESP32 (crate `mcu-esp32`) com a direção dos pinos inferida pelos eventos.
//!
//! O trait não diz se um pino é saída ou entrada. Aqui, um pino que o firmware escreveu (evento
//! que não veio de uma aplicação nossa) é tratado como **saída** no nível escrito, até o reset;
//! o que o firmware nunca escreveu é **entrada**. Limite conhecido: um pino que o firmware
//! escreve e depois volta a ler (a linha do DHT22, I2C por software) continua "saída". O ajuste
//! pede `Esp32::gpio_estado` no crate `mcu-esp32` (pendente, fora desta fase).

use crate::mcu::{so_saidas, EventoModo, McuLigado, ModoMcu};
use mcu_esp32::{rom, Esp32, Placa};
use nucleo::{
    Erro, Estado, EventoPino, Firmware, FormatoFirmware, InfoMcu, Instante, Microcontrolador,
    Nivel, PinoId,
};
use std::collections::HashMap;

pub struct Esp32Ligado {
    esp: Esp32,
    pendentes: Vec<EventoModo>,
    /// Último nível que o firmware escreveu em cada pino.
    escritos: HashMap<u16, bool>,
}

impl Esp32Ligado {
    /// Cria o chip da placa (`devkit-v1`…), carrega a ROM (procura; baixa se faltar) e liga o
    /// trace de GPIO.
    pub fn novo(placa: &'static Placa, baixar_rom: bool) -> Result<Self, String> {
        Self::com_mac(placa, None, baixar_rom)
    }

    /// Como `novo`, com o MAC dos eFuses (o MAC do dispositivo no Mapa). `None` = MAC padrão.
    pub fn com_mac(
        placa: &'static Placa,
        mac: Option<[u8; 6]>,
        baixar_rom: bool,
    ) -> Result<Self, String> {
        let mut esp = match mac {
            Some(m) => Esp32::da_placa_com_mac(placa, m),
            None => Esp32::da_placa(placa),
        };
        let chip = placa.chip;
        let caminho = match rom::localizar(chip) {
            Some(p) => p,
            None if baixar_rom => {
                let pasta = rom::pasta_padrao().ok_or("não sei onde fica a pasta de dados")?;
                rom::baixar(&pasta)?;
                pasta.join(chip.arquivo_rom())
            }
            None => {
                return Err(format!(
                    "ROM {} não encontrada (defina EMULADOR_ROM_DIR ou rode `emulador-mcu rodar` uma vez)",
                    chip.arquivo_rom()
                ))
            }
        };
        esp.carregar_rom(&rom::ler_verificada(chip, &caminho)?)?;
        esp.observar_gpio(true);
        Ok(Esp32Ligado {
            esp,
            pendentes: Vec::new(),
            escritos: HashMap::new(),
        })
    }

    /// O chip por baixo.
    pub fn chip(&mut self) -> &mut Esp32 {
        &mut self.esp
    }

    fn coletar(&mut self) {
        for e in self.esp.eventos_gpio() {
            let alto = e.nivel == Nivel::Alto;
            self.escritos.insert(e.pino.0, alto);
            self.pendentes.push(EventoModo {
                t: e.t,
                pino: e.pino,
                modo: ModoMcu::Saida(alto),
            });
        }
    }
}

impl Microcontrolador for Esp32Ligado {
    fn info(&self) -> InfoMcu {
        self.esp.info()
    }

    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        self.esp.carregar(firmware)
    }

    fn reset(&mut self) {
        self.esp.reset();
        self.pendentes.clear();
        self.escritos.clear();
    }

    fn agora(&self) -> Instante {
        self.esp.agora()
    }

    fn executar_ate(&mut self, ate: Instante) -> Estado {
        let e = self.esp.executar_ate(ate);
        self.coletar();
        e
    }

    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        self.esp.uart_ler(porta)
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        Microcontrolador::uart_escrever(&mut self.esp, porta, dados)
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        self.esp.pino_ler(pino)
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        // Guarda o que o firmware já escreveu e descarta o eco da nossa própria aplicação.
        self.coletar();
        self.esp.pino_definir(pino, nivel)?;
        let _ = self.esp.eventos_gpio();
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        self.coletar();
        self.esp.pino_soltar(pino)?;
        let _ = self.esp.eventos_gpio();
        Ok(())
    }

    fn observar_pinos(&mut self, _ligado: bool) {}

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        self.coletar();
        so_saidas(std::mem::take(&mut self.pendentes))
    }

    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro> {
        self.esp.analogico_definir(pino, milivolts)
    }

    fn analogico_ler(&self, pino: PinoId) -> Option<u16> {
        self.esp.analogico_ler(pino)
    }

    fn persistir(&mut self) -> Result<(), Erro> {
        self.esp.persistir()
    }
}

impl McuLigado for Esp32Ligado {
    fn eventos_modo(&mut self) -> Vec<EventoModo> {
        self.coletar();
        std::mem::take(&mut self.pendentes)
    }

    fn modo_atual(&self, pino: PinoId) -> ModoMcu {
        match self.escritos.get(&pino.0) {
            Some(alto) => ModoMcu::Saida(*alto),
            None => ModoMcu::Entrada,
        }
    }

    fn vdd(&self) -> f64 {
        3.3
    }

    fn tem_wifi(&self) -> bool {
        true
    }

    fn rede_ligar(&mut self, config: &str) -> Result<(), String> {
        self.esp.rede_ligar_com(config)
    }

    fn rede_quadros_enviados(&mut self) -> Vec<Vec<u8>> {
        self.esp.rede_quadros_enviados()
    }

    fn rede_receber_quadro(&mut self, quadro: &[u8]) -> Result<(), String> {
        self.esp.rede_receber_quadro(quadro)
    }

    fn quadros_ws2812(&mut self) -> Vec<(PinoId, Vec<[u8; 3]>)> {
        self.esp
            .quadros_rmt()
            .into_iter()
            .map(|(pino, bits)| (PinoId(u16::from(pino)), mcu_esp32::cores_ws2812(&bits)))
            .collect()
    }
}
