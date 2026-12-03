//! Família RP2040 (Raspberry Pi Pico).
//!
//! Port para Rust do rp2040js (MIT, https://github.com/wokwi/rp2040js, Copyright (c) 2021 Uri
//! Shaked), com atribuição em cada arquivo portado, em `THIRD_PARTY_LICENSES` e no `docs/07`.
//!
//! O que existe: núcleo Cortex-M0+ (ARMv6-M completo), NVIC, SysTick, SIO (GPIO, divisor,
//! interpoladores), IO_BANK0/PADS, UART0/UART1, TIMER, RESETS, CLOCKS/PLL/XOSC, watchdog e o
//! bastante de XIP para o boot2 passar. Faltam o segundo núcleo, PIO, DMA, PWM, ADC, I2C, SPI,
//! RTC e USB (ver `mcus/rp2040/README.md`).
//!
//! Uso básico:
//! ```
//! let mut pico = mcu_rp2040::Rp2040::novo();
//! // pico.carregar_uf2(&bytes)?;  ou  pico.carregar_binario(&bytes)?;
//! // pico.reiniciar()?;
//! // pico.executar_ate_ps(1_000_000_000)?;   // 1 ms
//! ```

pub mod barramento;
pub mod cpu;
pub mod gpio;
pub mod interpolador;
pub mod nvic;
pub mod relogios;
pub mod sio;
pub mod sistema;
pub mod timer;
pub mod uart;
pub mod uf2;

use barramento::{
    Barramento, MotivoParada, FLASH_INICIO, FLASH_TAMANHO, SRAM_INICIO, SRAM_TAMANHO,
};
use cpu::Cpu;
use gpio::{EstadoPino, EventoPino};
use sha2::{Digest, Sha256};

/// Onde o boot2 (256 bytes) termina e a tabela de vetores do aplicativo começa.
pub const OFFSET_VETORES: u32 = 0x100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erro {
    Uf2(uf2::ErroUf2),
    /// O trecho não cabe na flash nem na SRAM.
    EnderecoFora {
        endereco: u32,
        tamanho: usize,
    },
    /// Binário maior que a flash de 16 MiB.
    BinarioGrande(usize),
    /// A tabela de vetores em `FLASH+0x100` não tem uma pilha válida: faltou carregar o firmware?
    SemFirmware,
    /// SHA-256 da bootrom diferente do esperado.
    BootromInvalida {
        obtido: String,
    },
    /// A bootrom tem 16 KiB.
    BootromTamanho(usize),
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erro::Uf2(e) => write!(f, "{e}"),
            Erro::EnderecoFora { endereco, tamanho } => {
                write!(
                    f,
                    "{tamanho} bytes em {endereco:#010x} não cabem na flash nem na SRAM"
                )
            }
            Erro::BinarioGrande(n) => write!(f, "binário de {n} bytes não cabe na flash de 16 MiB"),
            Erro::SemFirmware => write!(
                f,
                "sem firmware: a tabela de vetores em 0x10000100 é inválida"
            ),
            Erro::BootromInvalida { obtido } => {
                write!(f, "bootrom com SHA-256 {obtido}, diferente do esperado")
            }
            Erro::BootromTamanho(n) => write!(f, "bootrom com {n} bytes (esperado 16384)"),
        }
    }
}

impl std::error::Error for Erro {}

impl From<uf2::ErroUf2> for Erro {
    fn from(e: uf2::ErroUf2) -> Self {
        Erro::Uf2(e)
    }
}

/// Por que `executar_ate_ps` voltou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parada {
    /// Chegou ao instante pedido.
    Tempo,
    /// Instrução `BKPT`.
    Breakpoint(u8),
    /// HardFault dentro do HardFault: o núcleo travou.
    Lockup,
}

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(dados: &[u8]) -> String {
    Sha256::digest(dados)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Um Raspberry Pi Pico: núcleo 0 + barramento com os periféricos.
#[derive(Debug, Clone)]
pub struct Rp2040 {
    pub cpu: Cpu,
    pub bus: Barramento,
    /// Quantas vezes o watchdog reiniciou o chip.
    pub resets_watchdog: u32,
}

impl Default for Rp2040 {
    fn default() -> Self {
        Self::novo()
    }
}

impl Rp2040 {
    pub fn novo() -> Self {
        Rp2040 {
            cpu: Cpu::novo(),
            bus: Barramento::novo(),
            resets_watchdog: 0,
        }
    }

    // ------------------------------------------------------------- carregar

    /// Copia `dados` para um endereço da flash (XIP) ou da SRAM.
    pub fn carregar_em(&mut self, endereco: u32, dados: &[u8]) -> Result<(), Erro> {
        let fora = Erro::EnderecoFora {
            endereco,
            tamanho: dados.len(),
        };
        if (FLASH_INICIO..FLASH_INICIO + 0x0400_0000).contains(&endereco) {
            let o = (endereco & 0x00ff_ffff) as usize;
            if o + dados.len() > FLASH_TAMANHO {
                return Err(fora);
            }
            self.bus.flash[o..o + dados.len()].copy_from_slice(dados);
            Ok(())
        } else if endereco >= SRAM_INICIO {
            let o = (endereco - SRAM_INICIO) as usize;
            if o + dados.len() > SRAM_TAMANHO {
                return Err(fora);
            }
            self.bus.sram[o..o + dados.len()].copy_from_slice(dados);
            Ok(())
        } else {
            Err(fora)
        }
    }

    /// Carrega um `.bin` do Pico (boot2 + aplicativo) no início da flash.
    pub fn carregar_binario(&mut self, bytes: &[u8]) -> Result<(), Erro> {
        if bytes.len() > FLASH_TAMANHO {
            return Err(Erro::BinarioGrande(bytes.len()));
        }
        self.bus.flash.fill(0xff);
        self.carregar_em(FLASH_INICIO, bytes)
    }

    /// Carrega um `.uf2`. Devolve quantos blocos de dados foram gravados.
    pub fn carregar_uf2(&mut self, bytes: &[u8]) -> Result<usize, Erro> {
        let trechos = uf2::ler(bytes)?;
        self.bus.flash.fill(0xff);
        for t in &trechos {
            self.carregar_em(t.endereco, &t.dados)?;
        }
        Ok(trechos.len())
    }

    /// Instala a bootrom oficial (16 KiB). Se `sha256_esperado` vier, confere antes de usar:
    /// o arquivo é BSD-3 e não vem embutido (o emulador baixa sob demanda).
    pub fn carregar_bootrom(
        &mut self,
        bytes: &[u8],
        sha256_esperado: Option<&str>,
    ) -> Result<(), Erro> {
        if bytes.len() != barramento::BOOTROM_TAMANHO {
            return Err(Erro::BootromTamanho(bytes.len()));
        }
        if let Some(esperado) = sha256_esperado {
            let obtido = sha256_hex(bytes);
            if !obtido.eq_ignore_ascii_case(esperado) {
                return Err(Erro::BootromInvalida { obtido });
            }
        }
        self.bus.bootrom.copy_from_slice(bytes);
        self.bus.bootrom_carregada = true;
        Ok(())
    }

    // ---------------------------------------------------------------- reset

    /// Liga o chip: sem bootrom, pula o boot2 e começa na tabela de vetores em `FLASH+0x100`
    /// (o boot2 só configura o XIP, que aqui já é lido direto da memória). Com bootrom, começa
    /// nela, como o hardware.
    pub fn reiniciar(&mut self) -> Result<(), Erro> {
        self.bus.reiniciar_perifericos(false);
        self.iniciar_nucleo()
    }

    fn iniciar_nucleo(&mut self) -> Result<(), Erro> {
        let vtor = if self.bus.bootrom_carregada {
            0
        } else {
            let vtor = FLASH_INICIO + OFFSET_VETORES;
            let sp = self.bus.ler32(vtor);
            let pc = self.bus.ler32(vtor + 4);
            let sp_ok = (SRAM_INICIO..=SRAM_INICIO + SRAM_TAMANHO as u32).contains(&sp);
            let pc_ok = (FLASH_INICIO..FLASH_INICIO + 0x0400_0000).contains(&pc)
                || (SRAM_INICIO..SRAM_INICIO + SRAM_TAMANHO as u32).contains(&pc);
            if !sp_ok || !pc_ok {
                return Err(Erro::SemFirmware);
            }
            vtor
        };
        self.cpu.reiniciar(&mut self.bus, vtor);
        Ok(())
    }

    /// Reset por watchdog: a SRAM e os registradores SCRATCH sobrevivem.
    fn reset_watchdog(&mut self) {
        self.resets_watchdog += 1;
        let tempo = self.bus.tempo_ps;
        let ciclos = self.bus.ciclos_total;
        let mut eventos = std::mem::take(&mut self.bus.eventos_pino);
        self.bus.reiniciar_perifericos(true);
        // a hora do simulador não volta atrás
        self.bus.tempo_ps = tempo;
        self.bus.ciclos_total = ciclos;
        self.bus.eventos_pino.append(&mut eventos);
        let _ = self.iniciar_nucleo();
        self.bus.nvic.atualizado = true;
    }

    // ------------------------------------------------------------ execução

    /// Executa uma instrução (ou deixa o núcleo dormir até o próximo evento, no máximo até
    /// `limite_ps`). Devolve os ciclos gastos; zero se parou.
    fn passo_ate(&mut self, limite_ps: u64) -> u32 {
        if let Some(_m) = self.bus.pedido_reset.take() {
            self.reset_watchdog();
            return 1;
        }
        if self.cpu.espera {
            if self.cpu.deve_acordar(&self.bus) {
                self.cpu.espera = false;
            } else {
                let alvo = self
                    .bus
                    .proximo_evento_ps()
                    .map_or(limite_ps, |p| p.min(limite_ps));
                self.bus.avancar_ate(alvo.max(self.bus.tempo_ps + 1));
                return 1;
            }
        }
        let ciclos = self.cpu.passo(&mut self.bus);
        self.bus.avancar_ciclos(u64::from(ciclos));
        ciclos
    }

    /// Roda até o instante `ate_ps` (hora do simulador, em ps) ou até uma parada.
    pub fn executar_ate_ps(&mut self, ate_ps: u64) -> Parada {
        while self.bus.tempo_ps < ate_ps {
            if let Some(p) = self.cpu.parada {
                return Self::converter(p);
            }
            self.passo_ate(ate_ps);
        }
        self.cpu.parada.map_or(Parada::Tempo, Self::converter)
    }

    /// Roda no máximo `n` instruções (o `WFI` conta como uma).
    pub fn executar_passos(&mut self, n: u64) -> Parada {
        for _ in 0..n {
            if let Some(p) = self.cpu.parada {
                return Self::converter(p);
            }
            self.passo_ate(u64::MAX);
        }
        self.cpu.parada.map_or(Parada::Tempo, Self::converter)
    }

    fn converter(p: MotivoParada) -> Parada {
        match p {
            MotivoParada::Breakpoint(n) => Parada::Breakpoint(n),
            MotivoParada::Lockup => Parada::Lockup,
        }
    }

    /// Continua depois de um `BKPT`.
    pub fn continuar(&mut self) {
        if matches!(self.cpu.parada, Some(MotivoParada::Breakpoint(_))) {
            self.cpu.parada = None;
        }
    }

    // --------------------------------------------------------------- pinos

    /// O circuito aplica um nível lógico no GPIO `pino` (0 a 29).
    pub fn aplicar_pino(&mut self, pino: usize, alto: bool) {
        self.bus.definir_entrada_gpio(pino, alto);
        self.cpu.espera &= !self.cpu.deve_acordar(&self.bus);
    }

    /// O que o circuito vê no GPIO `pino`.
    pub fn estado_pino(&self, pino: usize) -> Option<EstadoPino> {
        self.bus
            .gpio
            .pinos
            .get(pino)
            .map(|p| p.estado(self.bus.sio.gpio_saida, self.bus.sio.gpio_oe))
    }

    /// Mudanças de pino desde a última chamada.
    pub fn tomar_eventos_pino(&mut self) -> Vec<EventoPino> {
        std::mem::take(&mut self.bus.eventos_pino)
    }

    // --------------------------------------------------------------- UART

    /// Bytes que o firmware enviou pela UART `n` (0 ou 1) desde a última chamada.
    pub fn uart_saida(&mut self, n: usize) -> Vec<u8> {
        std::mem::take(&mut self.bus.uart[n].saida)
    }

    /// Entrega um byte ao receptor da UART `n`.
    pub fn uart_receber(&mut self, n: usize, byte: u8) {
        self.bus.uart[n].receber(byte);
        self.bus.atualizar_irqs();
    }

    /// Hora do simulador em ps.
    pub fn tempo_ps(&self) -> u64 {
        self.bus.tempo_ps
    }
}
