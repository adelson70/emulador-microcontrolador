//! Família RP2040 (Raspberry Pi Pico).
//!
//! Port para Rust do rp2040js (MIT, https://github.com/wokwi/rp2040js, Copyright (c) 2021 Uri
//! Shaked), com atribuição em cada arquivo portado, em `THIRD_PARTY_LICENSES` e no `docs/07`.
//!
//! O que existe: os dois núcleos Cortex-M0+ (ARMv6-M completo), NVIC, SysTick, SIO (GPIO,
//! divisor, interpoladores, FIFOs entre núcleos), IO_BANK0/PADS, UART0/UART1, TIMER, RESETS,
//! CLOCKS/PLL/XOSC, watchdog, PWM, ADC, PIO, DMA, SPI, I2C, RTC, o bastante de XIP para o boot2
//! passar e a bootrom oficial (baixada sob demanda). Falta o USB (ver `mcus/rp2040/README.md`).
//!
//! Uso básico:
//! ```
//! let mut pico = mcu_rp2040::Rp2040::novo();
//! // pico.carregar_uf2(&bytes)?;  ou  pico.carregar_binario(&bytes)?;
//! // pico.reiniciar()?;
//! // pico.executar_ate_ps(1_000_000_000)?;   // 1 ms
//! ```

pub mod adc;
pub mod barramento;
pub mod bootrom;
pub mod cpu;
pub mod dma;
pub mod elf;
pub mod gpio;
pub mod i2c;
pub mod interpolador;
pub mod nvic;
pub mod pio;
pub mod pwm;
pub mod relogios;
pub mod rtc;
pub mod sio;
pub mod sistema;
pub mod spi;
pub mod timer;
pub mod uart;
pub mod uf2;

use barramento::{
    Barramento, Ligado, MotivoParada, FLASH_INICIO, FLASH_TAMANHO, SRAM_INICIO, SRAM_TAMANHO,
};
use cpu::Cpu;
use gpio::{EstadoPino, EventoPino};
pub use pio::Pio;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// Onde o boot2 (256 bytes) termina e a tabela de vetores do aplicativo começa.
pub const OFFSET_VETORES: u32 = 0x100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erro {
    Uf2(uf2::ErroUf2),
    Elf(elf::ErroElf),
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
            Erro::Elf(e) => write!(f, "{e}"),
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

impl From<elf::ErroElf> for Erro {
    fn from(e: elf::ErroElf) -> Self {
        Erro::Elf(e)
    }
}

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

/// Situação do núcleo 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoNucleo1 {
    /// Desligado pelo PSM (`FRCE_OFF.proc1`).
    Desligado,
    /// Na espera da bootrom: sem bootrom real, quem responde o FIFO é o lançador emulado.
    Esperando,
    /// Executando instruções.
    Rodando,
}

/// Ciclos que o núcleo 0 adianta antes de o núcleo 1 ter a vez (troca de NVIC custa).
const QUANTUM_NUCLEO1: i64 = 16;

/// Um Raspberry Pi Pico: dois núcleos + barramento com os periféricos.
#[derive(Debug, Clone)]
pub struct Rp2040 {
    /// Núcleo 0.
    pub cpu: Cpu,
    /// Núcleo 1.
    pub cpu1: Cpu,
    pub nucleo1: EstadoNucleo1,
    /// Ciclos que o núcleo 1 ainda tem para gastar (o tempo do simulador anda com o núcleo 0).
    credito1: i64,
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
            cpu1: Cpu::novo(),
            nucleo1: EstadoNucleo1::Esperando,
            credito1: 0,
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

    /// Carrega um ELF (ARM): os segmentos `PT_LOAD` vão para a flash ou a SRAM pelo endereço
    /// físico. Devolve quantos segmentos foram gravados.
    pub fn carregar_elf(&mut self, bytes: &[u8]) -> Result<usize, Erro> {
        let segs = elf::segmentos(bytes)?;
        self.bus.flash.fill(0xff);
        for s in &segs {
            self.carregar_em(s.endereco, &s.dados)?;
        }
        Ok(segs.len())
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
        self.reiniciar_nucleo1();
        Ok(())
    }

    /// Núcleo 1 no estado de reset: com bootrom, roda a bootrom (que espera no FIFO); sem
    /// ela, fica com o lançador emulado.
    fn reiniciar_nucleo1(&mut self) {
        self.credito1 = 0;
        self.cpu1 = Cpu::novo();
        self.bus.sio.fifo[1].clear();
        if self.bus.bootrom_carregada {
            self.bus.sio.lancador = None;
            self.nucleo1 = EstadoNucleo1::Rodando;
            self.com_nucleo1(|cpu, bus| cpu.reiniciar(bus, 0));
        } else {
            self.bus.sio.lancador = Some(sio::Lancador::default());
            self.nucleo1 = EstadoNucleo1::Esperando;
        }
    }

    /// Roda `f` com o barramento visto pelo núcleo 1 (NVIC e CPUID dele).
    fn com_nucleo1<R>(&mut self, f: impl FnOnce(&mut Cpu, &mut Barramento) -> R) -> R {
        std::mem::swap(&mut self.bus.nvic, &mut self.bus.nvic_outro);
        self.bus.nucleo = 1;
        let r = f(&mut self.cpu1, &mut self.bus);
        self.bus.nucleo = 0;
        std::mem::swap(&mut self.bus.nvic, &mut self.bus.nvic_outro);
        r
    }

    /// PSM e lançador: liga, desliga ou lança o núcleo 1.
    fn tratar_nucleo1(&mut self) {
        if let Some(ligar) = self.bus.pedido_nucleo1.take() {
            if ligar {
                self.reiniciar_nucleo1();
            } else {
                self.nucleo1 = EstadoNucleo1::Desligado;
                self.bus.sio.lancador = None;
            }
        }
        if let Some((vtor, sp, pc)) = self.bus.sio.lancamento.take() {
            if self.nucleo1 == EstadoNucleo1::Esperando {
                self.cpu1 = Cpu::novo();
                self.cpu1.r[13] = sp & !3;
                self.cpu1.definir_pc(pc);
                self.bus.nvic_outro.vtor = vtor;
                self.nucleo1 = EstadoNucleo1::Rodando;
                self.credito1 = 0;
            }
        }
    }

    /// `SEV` no núcleo `n`: o outro acorda (ou guarda o evento).
    fn tratar_sev(&mut self, n: usize) {
        if !std::mem::take(&mut self.bus.sev) {
            return;
        }
        let outro = if n == 0 {
            &mut self.cpu1
        } else {
            &mut self.cpu
        };
        if outro.espera {
            outro.espera = false;
        } else {
            outro.evento = true;
        }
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
        self.bus.nvic_outro.atualizado = true;
    }

    // ------------------------------------------------------------ execução

    /// Executa uma instrução (ou deixa o núcleo dormir até o próximo evento, no máximo até
    /// `limite_ps`). Devolve os ciclos gastos; zero se parou.
    fn passo_ate(&mut self, limite_ps: u64) -> u32 {
        if let Some(_m) = self.bus.pedido_reset.take() {
            self.reset_watchdog();
            return 1;
        }
        if self.bus.pedido_nucleo1.is_some() || self.bus.sio.lancamento.is_some() {
            self.tratar_nucleo1();
        }
        if self.nucleo1 == EstadoNucleo1::Rodando {
            return self.passo_dois_nucleos(limite_ps);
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
        self.bus.sev = false;
        ciclos
    }

    /// Um passo com os dois núcleos ligados. O núcleo 0 manda no tempo; o 1 gasta o crédito de
    /// ciclos que o 0 acumulou (em blocos de `QUANTUM_NUCLEO1`). Se o 0 dorme, o 1 anda o tempo.
    fn passo_dois_nucleos(&mut self, limite_ps: u64) -> u32 {
        let dorme0 =
            self.cpu.parada.is_some() || (self.cpu.espera && !self.cpu.deve_acordar(&self.bus));
        let dorme1 = self.cpu1.parada.is_some()
            || (self.cpu1.espera && !self.cpu1.deve_acordar_com(&self.bus.nvic_outro));
        if self.cpu.espera && !dorme0 {
            self.cpu.espera = false;
        }
        if self.cpu1.espera && !dorme1 {
            self.cpu1.espera = false;
        }
        if dorme0 && dorme1 {
            self.credito1 = 0;
            let alvo = self
                .bus
                .proximo_evento_ps()
                .map_or(limite_ps, |p| p.min(limite_ps));
            self.bus.avancar_ate(alvo.max(self.bus.tempo_ps + 1));
            return 1;
        }
        if dorme0 {
            let c = self.com_nucleo1(|cpu, bus| cpu.passo(bus));
            self.bus.avancar_ciclos(u64::from(c));
            self.tratar_sev(1);
            return c;
        }
        let c = self.cpu.passo(&mut self.bus);
        self.bus.avancar_ciclos(u64::from(c));
        self.tratar_sev(0);
        if dorme1 {
            self.credito1 = 0;
            return c;
        }
        self.credito1 += i64::from(c);
        if self.credito1 >= QUANTUM_NUCLEO1 {
            self.rodar_nucleo1();
        }
        c
    }

    /// O núcleo 1 gasta o crédito.
    fn rodar_nucleo1(&mut self) {
        let mut credito = self.credito1;
        let mut sev = false;
        self.com_nucleo1(|cpu, bus| {
            while credito > 0 && cpu.parada.is_none() {
                if cpu.espera {
                    if cpu.deve_acordar(bus) {
                        cpu.espera = false;
                    } else {
                        credito = 0;
                        break;
                    }
                }
                credito -= i64::from(cpu.passo(bus));
                if std::mem::take(&mut bus.sev) {
                    sev = true;
                    break;
                }
            }
        });
        self.credito1 = credito.max(0);
        if sev {
            self.bus.sev = true;
            self.tratar_sev(1);
        }
    }

    /// Roda até o instante `ate_ps` (hora do simulador, em ps) ou até uma parada.
    pub fn executar_ate_ps(&mut self, ate_ps: u64) -> Parada {
        while self.bus.tempo_ps < ate_ps {
            if let Some(p) = self.parada() {
                return Self::converter(p);
            }
            self.passo_ate(ate_ps);
        }
        self.parada().map_or(Parada::Tempo, Self::converter)
    }

    /// Roda no máximo `n` instruções (o `WFI` conta como uma).
    pub fn executar_passos(&mut self, n: u64) -> Parada {
        for _ in 0..n {
            if let Some(p) = self.parada() {
                return Self::converter(p);
            }
            self.passo_ate(u64::MAX);
        }
        self.parada().map_or(Parada::Tempo, Self::converter)
    }

    /// Parada de algum dos núcleos (o 1 só conta se estiver rodando).
    fn parada(&self) -> Option<MotivoParada> {
        self.cpu
            .parada
            .or(if self.nucleo1 == EstadoNucleo1::Rodando {
                self.cpu1.parada
            } else {
                None
            })
    }

    fn converter(p: MotivoParada) -> Parada {
        match p {
            MotivoParada::Breakpoint(n) => Parada::Breakpoint(n),
            MotivoParada::Lockup => Parada::Lockup,
        }
    }

    /// Continua depois de um `BKPT`.
    pub fn continuar(&mut self) {
        for cpu in [&mut self.cpu, &mut self.cpu1] {
            if matches!(cpu.parada, Some(MotivoParada::Breakpoint(_))) {
                cpu.parada = None;
            }
        }
    }

    // --------------------------------------------------------------- pinos

    /// O circuito aplica um nível lógico no GPIO `pino` (0 a 29).
    pub fn aplicar_pino(&mut self, pino: usize, alto: bool) {
        self.bus.definir_entrada_gpio(pino, alto);
        self.cpu.espera &= !self.cpu.deve_acordar(&self.bus);
        self.cpu1.espera &= !self.cpu1.deve_acordar_com(&self.bus.nvic_outro);
    }

    /// O que o circuito vê no GPIO `pino`.
    pub fn estado_pino(&self, pino: usize) -> Option<EstadoPino> {
        self.bus
            .gpio
            .pinos
            .get(pino)
            .map(|p| p.estado(&self.bus.saidas))
    }

    // ------------------------------------------------------------------ ADC

    /// O circuito põe `milivolts` no canal `canal` do ADC (0 a 3 = GPIO 26 a 29; 4 = sensor de
    /// temperatura, 706 mV a 27 °C). Acima de 3,3 V satura.
    pub fn adc_definir_mv(&mut self, canal: usize, milivolts: u32) {
        if let Some(c) = self.bus.adc.canais_mv.get_mut(canal) {
            *c = milivolts;
        }
    }

    // ------------------------------------------------------- peças ligadas direto

    /// Liga uma peça I2C no controlador `n` (0 ou 1). Ela responde pelo endereço dela.
    pub fn conectar_i2c(&mut self, n: usize, peca: Arc<Mutex<dyn i2c::DispositivoI2c>>) {
        self.bus.dispositivos_i2c.push((n.min(1), Ligado(peca)));
    }

    /// Liga uma peça SPI no controlador `n` (0 ou 1).
    pub fn conectar_spi(&mut self, n: usize, peca: Arc<Mutex<dyn spi::DispositivoSpi>>) {
        self.bus.dispositivos_spi[n.min(1)] = Some(Ligado(peca));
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
