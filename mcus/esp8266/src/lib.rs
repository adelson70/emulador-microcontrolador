//! Família ESP8266: máquina em volta do núcleo Xtensa LX106 (ABI call0, sem janelas) do esp32sim.
//!
//! O esp32sim fixado (D2) traz o perfil `Lx106` do CPU, mas ainda não tem a máquina do chip
//! (issue #214 dele). Esta fachada monta a máquina: barramento, UART0/UART1, GPIO0..16, FRC1/FRC2,
//! SPI0 + flash (XIP pela janela `0x4020_0000`), carga de imagem `0xE9` e de ELF, e ganchos Rust
//! para as funções da ROM mais usadas ([`rom`]). Implementa o trait `nucleo::Microcontrolador`
//! (em `mcu.rs`) e as placas NodeMCU, Wemos D1 mini e ESP-01 ([`placa`]).
//!
//! A ROM de máscara do ESP8266 **não é distribuída pela Espressif** (não está no `esp-rom-elfs`)
//! e não vai no repositório. Sem ROM, o boot é direto (PC = entrada da imagem) e chamadas a
//! endereços da ROM caem nos ganchos; endereço de ROM sem gancho **para a execução** e diz qual
//! (`Parada::RomSemGancho`). O usuário pode fornecer a própria ROM com `carregar_rom`.
//!
//! ```no_run
//! use mcu_esp8266::Esp8266;
//! use std::time::Duration;
//!
//! let mut mcu = Esp8266::novo();
//! mcu.carregar_imagem(&std::fs::read("app.bin").unwrap()).unwrap();
//! mcu.rodar_por(Duration::from_millis(100));
//! print!("{}", String::from_utf8_lossy(&mcu.uart_saida()));
//! ```

pub mod barramento;
pub mod elf;
pub mod flash;
pub mod imagem;
mod mcu;
pub mod perifericos;
pub mod placa;
pub mod rom;

use barramento::{Barramento, FLASH_BASE, FLASH_JANELA, IRAM_BASE, ROM_TAMANHO};
use emu_core::{Bus, Core, StepKind, Trap};
use std::fmt;
use std::time::Duration;
use xtensa_lx7::Lx106;

pub use elf::{Elf, ErroElf};
pub use imagem::{ErroImagem, Imagem};
pub use perifericos::{EventoGpio, CICLOS_POR_SEGUNDO};
pub use placa::{Placa, PLACAS};

/// Flash padrão: 4 MB (módulos ESP-12 / NodeMCU).
pub const FLASH_PADRAO: usize = 4 << 20;

/// Endereço de reset do LX106 (a ROM começa aqui).
pub const VETOR_RESET: u32 = 0x4000_0080;

/// Onde o núcleo Arduino ESP8266 grava o app numa imagem inteira da flash (o `eboot` fica em 0).
pub const DESLOCAMENTO_APP_ARDUINO: usize = 0x1000;

/// Por que a execução parou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parada {
    /// Exceção sem tratador: o vetor aponta para memória que não executa.
    Excecao {
        causa: u32,
        pc: u32,
        endereco_dado: u32,
    },
    /// `break` sem tratador de depuração.
    Quebra { pc: u32 },
    /// Chamada a endereço da ROM que não temos como gancho (e nenhuma ROM carregada).
    RomSemGancho {
        endereco: u32,
        nome: Option<&'static str>,
    },
    /// O núcleo não implementa a instrução.
    InstrucaoNaoImplementada { pc: u32, palavra: u32 },
    /// Nada para rodar: nenhum firmware carregado e nenhuma ROM.
    SemFirmware,
}

impl fmt::Display for Parada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Parada::Excecao {
                causa,
                pc,
                endereco_dado,
            } => {
                write!(f, "exceção causa {causa} em pc={pc:#010x} (endereço {endereco_dado:#010x}) sem tratador")
            }
            Parada::Quebra { pc } => write!(f, "break em pc={pc:#010x}"),
            Parada::RomSemGancho { endereco, nome } => {
                let nome = nome.map(|n| format!(" ({n})")).unwrap_or_default();
                write!(
                    f,
                    "chamada à ROM em {endereco:#010x}{nome} sem gancho e sem ROM carregada"
                )
            }
            Parada::InstrucaoNaoImplementada { pc, palavra } => {
                write!(
                    f,
                    "instrução {palavra:#08x} em pc={pc:#010x} não implementada"
                )
            }
            Parada::SemFirmware => write!(f, "nenhum firmware carregado"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    Rodando,
    Parado(Parada),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErroMcu {
    Imagem(ErroImagem),
    Elf(ErroElf),
    /// Segmento ou programa fora de memória carregável.
    ForaDaMemoria {
        endereco: u32,
        tamanho: usize,
    },
    /// Segmento mapeado da flash que não bate com a posição dele no arquivo.
    FlashInconsistente {
        endereco: u32,
    },
    /// O arquivo não cabe na flash da placa.
    FlashPequena {
        precisa: usize,
        tem: usize,
    },
    RomGrande(usize),
    SemRom,
}

impl fmt::Display for ErroMcu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMcu::Imagem(e) => write!(f, "imagem inválida: {e}"),
            ErroMcu::Elf(e) => write!(f, "ELF inválido: {e}"),
            ErroMcu::ForaDaMemoria { endereco, tamanho } => {
                write!(
                    f,
                    "{tamanho} bytes em {endereco:#010x} não cabem em memória carregável"
                )
            }
            ErroMcu::FlashInconsistente { endereco } => write!(
                f,
                "o segmento em {endereco:#010x} é da janela da flash, mas não está na posição certa do arquivo"
            ),
            ErroMcu::FlashPequena { precisa, tem } => {
                write!(f, "o firmware precisa de {precisa} bytes de flash; a placa tem {tem}")
            }
            ErroMcu::RomGrande(n) => write!(f, "ROM de {n} bytes; o máximo é {ROM_TAMANHO}"),
            ErroMcu::SemRom => write!(
                f,
                "nenhuma ROM carregada; use carregar_rom ou carregar_imagem"
            ),
        }
    }
}

impl std::error::Error for ErroMcu {}

impl From<ErroImagem> for ErroMcu {
    fn from(e: ErroImagem) -> Self {
        ErroMcu::Imagem(e)
    }
}

impl From<ErroElf> for ErroMcu {
    fn from(e: ErroElf) -> Self {
        ErroMcu::Elf(e)
    }
}

/// O arquivo tem o layout do núcleo Arduino: uma imagem `0xE9` válida também em `0x1000`?
pub fn tem_app_arduino(bytes: &[u8]) -> bool {
    bytes.first() == Some(&imagem::MAGIC)
        && bytes
            .get(DESLOCAMENTO_APP_ARDUINO..)
            .is_some_and(|resto| Imagem::ler(resto).is_ok())
}

/// Como o chip dá boot (repetido a cada reset).
#[derive(Clone, Debug, Default)]
enum Boot {
    #[default]
    Nenhum,
    /// Pela ROM do usuário, no vetor de reset.
    Rom,
    /// Direto: copia os segmentos para a RAM e salta para a entrada (o que a ROM faria).
    Direto {
        segmentos: Vec<(u32, Vec<u8>)>,
        entrada: u32,
    },
}

/// Um ESP8266 emulado.
pub struct Esp8266 {
    nucleo: Lx106,
    barramento: Barramento,
    placa: Placa,
    ciclos: u64,
    parada: Option<Parada>,
    excecoes: u64,
    boot: Boot,
    /// Ciclo até o qual o CPU está ocupado num gancho demorado (`ets_delay_us`).
    ocupado_ate: u64,
    /// MHz que o firmware informou com `ets_update_cpu_frequency` (o relógio fica em 80 MHz).
    mhz_informado: u32,
    /// O que `rtc_get_reset_reason` devolve: 1 = ligado, 2 = reset externo.
    motivo_reset: u32,
}

impl Default for Esp8266 {
    fn default() -> Self {
        Self::novo()
    }
}

impl Esp8266 {
    /// NodeMCU com flash de 4 MB apagada. PC no vetor de reset (precisa de ROM ou de imagem).
    pub fn novo() -> Self {
        Self::com_placa(placa::NODEMCU)
    }

    pub fn com_placa(placa: Placa) -> Self {
        let mut nucleo = Lx106::new();
        nucleo.set_approximate_cpi(1);
        Esp8266 {
            nucleo,
            barramento: Barramento::novo(placa.flash_bytes),
            placa,
            ciclos: 0,
            parada: None,
            excecoes: 0,
            boot: Boot::Nenhum,
            ocupado_ate: 0,
            mhz_informado: (CICLOS_POR_SEGUNDO / 1_000_000) as u32,
            motivo_reset: 1,
        }
    }

    /// Chip com flash de `tamanho` bytes (placa NodeMCU com outra flash).
    pub fn com_flash(tamanho: usize) -> Self {
        Self::com_placa(Placa {
            flash_bytes: tamanho,
            ..placa::NODEMCU
        })
    }

    pub fn placa(&self) -> Placa {
        self.placa
    }

    // ---- carga ----

    /// ROM de máscara fornecida pelo usuário (até 64 KB), mapeada em `0x4000_0000`.
    pub fn carregar_rom(&mut self, bytes: &[u8]) -> Result<(), ErroMcu> {
        if bytes.len() > ROM_TAMANHO {
            return Err(ErroMcu::RomGrande(bytes.len()));
        }
        let mut rom = bytes.to_vec();
        rom.resize(ROM_TAMANHO, 0);
        self.barramento.rom = Some(rom);
        Ok(())
    }

    /// Conteúdo da flash a partir do deslocamento 0 (visível na janela `0x4020_0000`).
    pub fn carregar_flash(&mut self, bytes: &[u8]) {
        let tam = self.barramento.flash.len().max(bytes.len());
        self.barramento.flash.resize(tam, 0xff);
        self.barramento.flash[..bytes.len()].copy_from_slice(bytes);
    }

    /// Grava `bytes` na flash a partir de `deslocamento`, sem aumentar a flash.
    fn gravar_flash(&mut self, deslocamento: usize, bytes: &[u8]) -> Result<(), ErroMcu> {
        let tem = self.barramento.flash.len();
        let precisa = deslocamento + bytes.len();
        if precisa > tem {
            return Err(ErroMcu::FlashPequena { precisa, tem });
        }
        self.barramento.flash[deslocamento..precisa].copy_from_slice(bytes);
        Ok(())
    }

    /// Conteúdo atual da flash (com o que o firmware gravou).
    pub fn flash(&self) -> &[u8] {
        &self.barramento.flash
    }

    /// Reinicia o CPU no vetor de reset; exige ROM (o boot da flash é feito por ela).
    pub fn iniciar_pela_rom(&mut self) -> Result<(), ErroMcu> {
        if self.barramento.rom.is_none() {
            return Err(ErroMcu::SemRom);
        }
        self.boot = Boot::Rom;
        self.reiniciar();
        Ok(())
    }

    /// Boot direto de uma imagem `0xE9` de app: copia os segmentos de RAM e põe o PC na entrada,
    /// como a ROM faria. Segmentos da janela da flash (`irom0`, XIP) vão para a flash, na posição
    /// que o endereço deles pede (o arquivo inteiro é gravado ali).
    pub fn carregar_imagem(&mut self, bytes: &[u8]) -> Result<Imagem, ErroMcu> {
        let img = Imagem::ler(bytes)?;
        let mut base_flash: Option<usize> = None;
        let mut ram = Vec::new();
        for (s, desloc) in img.segmentos.iter().zip(img.deslocamentos()) {
            if s.endereco.wrapping_sub(FLASH_BASE) < FLASH_JANELA as u32 {
                let alvo = (s.endereco - FLASH_BASE) as usize;
                let base = alvo
                    .checked_sub(desloc)
                    .ok_or(ErroMcu::FlashInconsistente {
                        endereco: s.endereco,
                    })?;
                if base_flash.is_some_and(|b| b != base) {
                    return Err(ErroMcu::FlashInconsistente {
                        endereco: s.endereco,
                    });
                }
                base_flash = Some(base);
            } else {
                ram.push((s.endereco, s.dados.clone()));
            }
        }
        self.conferir_ram(&ram)?;
        match base_flash {
            Some(base) => self.gravar_flash(base, bytes)?,
            // Só RAM: a imagem fica em 0, como o esptool grava; se não couber, não faz falta.
            None => {
                let _ = self.gravar_flash(0, bytes);
            }
        }
        self.boot = Boot::Direto {
            segmentos: ram,
            entrada: img.entrada,
        };
        self.reiniciar();
        Ok(img)
    }

    /// Imagem inteira da flash. Se tiver o layout do núcleo Arduino (`eboot` em 0 e o app em
    /// `0x1000`), dá boot direto no app, sem passar pelo `eboot`. Senão, dá boot na imagem em 0.
    pub fn carregar_imagem_flash(&mut self, bytes: &[u8]) -> Result<Imagem, ErroMcu> {
        let tem = self.barramento.flash.len();
        if bytes.len() > tem {
            return Err(ErroMcu::FlashPequena {
                precisa: bytes.len(),
                tem,
            });
        }
        let inicio = if tem_app_arduino(bytes) {
            DESLOCAMENTO_APP_ARDUINO
        } else {
            0
        };
        let img = Imagem::ler(&bytes[inicio..])?;
        let mut ram = Vec::new();
        for (s, desloc) in img.segmentos.iter().zip(img.deslocamentos()) {
            if s.endereco.wrapping_sub(FLASH_BASE) < FLASH_JANELA as u32 {
                if (s.endereco - FLASH_BASE) as usize != inicio + desloc {
                    return Err(ErroMcu::FlashInconsistente {
                        endereco: s.endereco,
                    });
                }
            } else {
                ram.push((s.endereco, s.dados.clone()));
            }
        }
        self.conferir_ram(&ram)?;
        self.gravar_flash(0, bytes)?;
        self.boot = Boot::Direto {
            segmentos: ram,
            entrada: img.entrada,
        };
        self.reiniciar();
        Ok(img)
    }

    /// ELF do app: segmentos de RAM vão para a RAM (com o `.bss` zerado), os da janela da flash
    /// vão para a flash no deslocamento do endereço. Boot direto na entrada do ELF.
    pub fn carregar_elf(&mut self, bytes: &[u8]) -> Result<Elf, ErroMcu> {
        let elf = Elf::ler(bytes)?;
        let mut ram = Vec::new();
        for s in &elf.segmentos {
            if s.endereco.wrapping_sub(FLASH_BASE) < FLASH_JANELA as u32 {
                self.gravar_flash((s.endereco - FLASH_BASE) as usize, &s.dados)?;
            } else {
                let mut dados = s.dados.clone();
                dados.resize(s.tamanho_memoria as usize, 0);
                ram.push((s.endereco, dados));
            }
        }
        self.conferir_ram(&ram)?;
        self.boot = Boot::Direto {
            segmentos: ram,
            entrada: elf.entrada,
        };
        self.reiniciar();
        Ok(elf)
    }

    fn conferir_ram(&self, segmentos: &[(u32, Vec<u8>)]) -> Result<(), ErroMcu> {
        let mut b = Barramento::novo(0);
        for (endereco, dados) in segmentos {
            b.carregar(*endereco, dados)
                .map_err(|_| ErroMcu::ForaDaMemoria {
                    endereco: *endereco,
                    tamanho: dados.len(),
                })?;
        }
        Ok(())
    }

    /// Carrega código/dados crus (programa montado à mão) e começa a executar em `entrada`.
    pub fn carregar_programa(
        &mut self,
        endereco: u32,
        bytes: &[u8],
        entrada: u32,
    ) -> Result<(), ErroMcu> {
        let ram = vec![(endereco, bytes.to_vec())];
        self.conferir_ram(&ram)?;
        self.boot = Boot::Direto {
            segmentos: ram,
            entrada,
        };
        self.reiniciar();
        Ok(())
    }

    /// Volta ao início do boot: RAM e periféricos zerados, segmentos recarregados. A flash e o
    /// relógio emulado continuam.
    fn reiniciar(&mut self) {
        let observar = self.barramento.perifericos.gpio.observar;
        self.barramento.perifericos = perifericos::Perifericos::novo();
        self.barramento.perifericos.gpio.observar = observar;
        let alterada = self.barramento.spi.alterada;
        self.barramento.spi = flash::ControladorSpi::default();
        self.barramento.spi.alterada = alterada;
        self.barramento.pagina_flash = 0;
        self.barramento.cache_ligado = true;
        self.barramento.dram.fill(0);
        self.barramento.iram.fill(0);
        self.nucleo.reset();
        self.parada = None;
        self.ocupado_ate = 0;
        self.mhz_informado = (CICLOS_POR_SEGUNDO / 1_000_000) as u32;
        match &self.boot {
            Boot::Nenhum => self.parada = Some(Parada::SemFirmware),
            Boot::Rom => {}
            Boot::Direto { segmentos, entrada } => {
                for (endereco, dados) in segmentos {
                    // já conferido na carga
                    let _ = self.barramento.carregar(*endereco, dados);
                }
                self.nucleo.set_pc(*entrada);
            }
        }
    }

    /// Botão de reset: boot de novo, com a mesma flash e o relógio seguindo.
    pub fn apertar_reset(&mut self) {
        self.motivo_reset = 2;
        self.reiniciar();
    }

    /// Escreve bytes na RAM (IRAM ou DRAM) pelo lado do host, sem reiniciar o CPU.
    pub fn escrever_memoria(&mut self, endereco: u32, bytes: &[u8]) -> Result<(), ErroMcu> {
        self.barramento
            .carregar(endereco, bytes)
            .map_err(|_| ErroMcu::ForaDaMemoria {
                endereco,
                tamanho: bytes.len(),
            })
    }

    /// Endereço onde `carregar_programa` costuma pôr o código (início da IRAM).
    pub const fn base_iram() -> u32 {
        IRAM_BASE
    }

    // ---- execução ----

    /// Anda até `max_ciclos` de 80 MHz (ou até parar).
    pub fn rodar_ciclos(&mut self, max_ciclos: u64) -> Estado {
        let alvo = self.ciclos.saturating_add(max_ciclos);
        while self.ciclos < alvo {
            if let Some(p) = &self.parada {
                return Estado::Parado(p.clone());
            }
            if self.ocupado_ate > self.ciclos {
                let n = (self.ocupado_ate - self.ciclos).min(alvo - self.ciclos);
                self.passar(n);
                self.atualizar_irq();
                continue;
            }
            let pc = self.nucleo.pc();
            if rom::eh_rom(pc) && self.barramento.rom.is_none() {
                self.gancho_rom(pc);
                continue;
            }
            if self.nucleo.waiting() && !self.nucleo.irq_pending() {
                self.pular_ocioso(alvo - self.ciclos);
                self.atualizar_irq();
                continue;
            }
            let saida = self.nucleo.step(&mut self.barramento);
            self.ciclos += 1;
            self.barramento.avancar(1);
            self.atualizar_irq();
            match saida.kind {
                StepKind::TrapBefore(t) | StepKind::TrapDuring(t) => {
                    self.tratar_armadilha(t, saida.pc)
                }
                StepKind::Retired | StepKind::Idle => {}
            }
        }
        match &self.parada {
            Some(p) => Estado::Parado(p.clone()),
            None => Estado::Rodando,
        }
    }

    pub fn rodar_por(&mut self, duracao: Duration) -> Estado {
        let ciclos = (duracao.as_nanos() * u128::from(CICLOS_POR_SEGUNDO) / 1_000_000_000) as u64;
        self.rodar_ciclos(ciclos)
    }

    fn atualizar_irq(&mut self) {
        let linhas = self.barramento.perifericos.linhas_irq();
        self.nucleo.set_irq(linhas);
    }

    /// Deixa o tempo passar sem executar (CPU em `waiti`), até o próximo evento ou o fim do orçamento.
    fn pular_ocioso(&mut self, restante: u64) {
        let ate_periferico = self
            .barramento
            .perifericos
            .ciclos_ate_evento()
            .unwrap_or(u64::MAX);
        let ate_nucleo = self.nucleo.cycles_until_wake().unwrap_or(u64::MAX);
        let n = restante
            .min(ate_periferico)
            .min(ate_nucleo)
            .clamp(1, u64::from(u32::MAX));
        self.passar(n);
    }

    fn passar(&mut self, ciclos: u64) {
        let mut falta = ciclos;
        while falta > 0 {
            let n = falta.min(u64::from(u32::MAX));
            self.nucleo.advance_cycles(n as u32);
            falta -= n;
        }
        self.barramento.avancar(ciclos);
        self.ciclos += ciclos;
    }

    /// `pc_origem` é o PC da instrução que causou a armadilha.
    fn tratar_armadilha(&mut self, t: Trap, pc_origem: u32) {
        match t {
            Trap::Unimplemented(pc, palavra) => {
                self.parada = Some(Parada::InstrucaoNaoImplementada { pc, palavra });
            }
            Trap::Exception(causa) => {
                self.excecoes += 1;
                let novo_pc = self.nucleo.pc();
                if self.barramento.fetch(novo_pc).is_err() {
                    let c = self.nucleo.state();
                    self.parada = Some(if causa == 0x108 {
                        Parada::Quebra { pc: pc_origem }
                    } else {
                        Parada::Excecao {
                            causa: c.exccause,
                            pc: pc_origem,
                            endereco_dado: c.excvaddr,
                        }
                    });
                }
            }
            Trap::Interrupt(_) | Trap::Simcall | Trap::Ebreak(_) => {}
        }
    }

    // ---- observação e E/S ----

    pub fn parada(&self) -> Option<&Parada> {
        self.parada.as_ref()
    }

    pub fn pc(&self) -> u32 {
        self.nucleo.pc()
    }

    /// Registrador `an` (0..=15).
    pub fn registrador(&self, n: u8) -> u32 {
        self.nucleo.get_ar(n)
    }

    pub fn instrucoes(&self) -> u64 {
        self.nucleo.insn_count()
    }

    pub fn excecoes(&self) -> u64 {
        self.excecoes
    }

    pub fn ciclos(&self) -> u64 {
        self.ciclos
    }

    pub fn tempo_emulado(&self) -> Duration {
        Duration::from_nanos(
            (u128::from(self.ciclos) * 1_000_000_000 / u128::from(CICLOS_POR_SEGUNDO)) as u64,
        )
    }

    /// Palavra de 32 bits da RAM (sem efeito colateral). `None` se não for memória.
    pub fn ler_palavra(&self, endereco: u32) -> Option<u32> {
        let b = self.barramento.ler_bytes(endereco, 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Registradores de periférico que o firmware tocou e que ainda não modelamos.
    pub fn registradores_desconhecidos(&self) -> Vec<u32> {
        self.barramento.perifericos.desconhecidos()
    }

    /// Esvazia e devolve o que a UART0 transmitiu.
    pub fn uart_saida(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.barramento.perifericos.uart[0].saida)
    }

    /// Esvazia e devolve o que a UART1 (só TX, GPIO2 no hardware) transmitiu.
    pub fn uart1_saida(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.barramento.perifericos.uart[1].saida)
    }

    /// Bytes que chegam à UART0 pelo lado de fora.
    pub fn uart0_receber(&mut self, bytes: &[u8]) {
        self.barramento.perifericos.uart[0].receber(bytes);
        self.atualizar_irq();
    }

    /// Nível do pino (GPIO0..16). `None` se o pino não existe.
    pub fn gpio_ler(&self, pino: u8) -> Option<bool> {
        (pino < perifericos::PINOS)
            .then(|| self.barramento.perifericos.gpio.nivel() & (1 << pino) != 0)
    }

    /// Força um nível de fora (botão, sensor). Vale só enquanto o pino é entrada.
    pub fn gpio_definir(&mut self, pino: u8, nivel: bool) {
        if pino < perifericos::PINOS {
            let ciclo = self.ciclos;
            self.barramento
                .perifericos
                .gpio
                .definir_externo(pino, nivel, ciclo);
            self.atualizar_irq();
        }
    }

    pub fn gpio_soltar(&mut self, pino: u8) {
        if pino < perifericos::PINOS {
            let ciclo = self.ciclos;
            self.barramento.perifericos.gpio.soltar_externo(pino, ciclo);
            self.atualizar_irq();
        }
    }

    /// Liga ou desliga o registro de mudanças de nível dos pinos.
    pub fn gpio_observar(&mut self, ligado: bool) {
        let g = &mut self.barramento.perifericos.gpio;
        g.observar = ligado;
        if !ligado {
            g.eventos.clear();
        }
    }

    /// Esvazia e devolve as mudanças de nível dos pinos desde a última chamada.
    pub fn gpio_eventos(&mut self) -> Vec<EventoGpio> {
        std::mem::take(&mut self.barramento.perifericos.gpio.eventos)
    }
}
