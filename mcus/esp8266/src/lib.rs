//! Família ESP8266: máquina em volta do núcleo Xtensa LX106 (ABI call0, sem janelas) do esp32sim.
//!
//! O esp32sim fixado (D2) traz o perfil `Lx106` do CPU, mas ainda não tem a máquina do chip
//! (issue #214 dele). Esta fachada monta a máquina: barramento, UART0/UART1, GPIO, FRC1/FRC2,
//! carga de imagem `0xE9` e ganchos Rust para as poucas funções da ROM mais usadas.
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
pub mod imagem;
pub mod perifericos;

use barramento::{Barramento, IRAM_BASE, ROM_BASE, ROM_TAMANHO};
use emu_core::{Bus, Core, StepKind, Trap};
use std::fmt;
use std::time::Duration;
use xtensa_lx7::Lx106;

pub use imagem::{ErroImagem, Imagem};
pub use perifericos::{EventoGpio, CICLOS_POR_SEGUNDO};

/// Flash padrão: 4 MB (módulos ESP-12 / NodeMCU).
pub const FLASH_PADRAO: usize = 4 << 20;

/// Endereço de reset do LX106 (a ROM começa aqui).
pub const VETOR_RESET: u32 = 0x4000_0080;

/// Funções da ROM que temos como ganchos em Rust. Endereços do mapa de símbolos da ROM
/// (`eagle.rom.addr.v6.ld` do núcleo Arduino, SDK 3.1.x): fatos sobre o chip, sem copiar o arquivo.
const GANCHOS: &[(u32, &str, Gancho)] = &[
    (0x4000_2ecc, "ets_delay_us", Gancho::AtrasoUs),
    (0x4000_2f0c, "ets_get_cpu_frequency", Gancho::FrequenciaMhz),
    (0x4000_2be8, "ets_putc", Gancho::Putc),
    (0x4000_3b30, "uart_tx_one_char", Gancho::Putc),
    (0x4000_18b4, "ets_memcpy", Gancho::Memcpy),
    (0x4000_18a4, "ets_memset", Gancho::Memset),
    (0x4000_39d8, "rom_uart_div_modify", Gancho::UartDivModify),
];

#[derive(Clone, Copy, Debug)]
enum Gancho {
    AtrasoUs,
    FrequenciaMhz,
    Putc,
    Memcpy,
    Memset,
    UartDivModify,
}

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
    RomSemGancho { endereco: u32 },
    /// O núcleo não implementa a instrução.
    InstrucaoNaoImplementada { pc: u32, palavra: u32 },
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
            Parada::RomSemGancho { endereco } => {
                write!(
                    f,
                    "chamada à ROM em {endereco:#010x} sem gancho e sem ROM carregada"
                )
            }
            Parada::InstrucaoNaoImplementada { pc, palavra } => {
                write!(
                    f,
                    "instrução {palavra:#08x} em pc={pc:#010x} não implementada"
                )
            }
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
    /// Segmento ou programa fora de memória carregável.
    ForaDaMemoria {
        endereco: u32,
        tamanho: usize,
    },
    RomGrande(usize),
    SemRom,
}

impl fmt::Display for ErroMcu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMcu::Imagem(e) => write!(f, "imagem inválida: {e}"),
            ErroMcu::ForaDaMemoria { endereco, tamanho } => {
                write!(
                    f,
                    "{tamanho} bytes em {endereco:#010x} não cabem em RAM mapeada"
                )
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

/// Um ESP8266 emulado.
pub struct Esp8266 {
    nucleo: Lx106,
    barramento: Barramento,
    ciclos: u64,
    parada: Option<Parada>,
    excecoes: u64,
}

impl Default for Esp8266 {
    fn default() -> Self {
        Self::novo()
    }
}

impl Esp8266 {
    /// Chip novo com flash de 4 MB apagada. PC no vetor de reset (precisa de ROM ou de imagem).
    pub fn novo() -> Self {
        Self::com_flash(FLASH_PADRAO)
    }

    pub fn com_flash(tamanho: usize) -> Self {
        let mut nucleo = Lx106::new();
        nucleo.set_approximate_cpi(1);
        Esp8266 {
            nucleo,
            barramento: Barramento::novo(tamanho),
            ciclos: 0,
            parada: None,
            excecoes: 0,
        }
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

    /// Reinicia o CPU no vetor de reset; exige ROM (o boot da flash é feito por ela).
    pub fn iniciar_pela_rom(&mut self) -> Result<(), ErroMcu> {
        if self.barramento.rom.is_none() {
            return Err(ErroMcu::SemRom);
        }
        self.nucleo.reset();
        self.parada = None;
        Ok(())
    }

    /// Boot direto: copia os segmentos para a RAM e põe o PC na entrada, como a ROM faria.
    pub fn carregar_imagem(&mut self, bytes: &[u8]) -> Result<Imagem, ErroMcu> {
        let img = Imagem::ler(bytes)?;
        for s in &img.segmentos {
            self.barramento
                .carregar(s.endereco, &s.dados)
                .map_err(|_| ErroMcu::ForaDaMemoria {
                    endereco: s.endereco,
                    tamanho: s.dados.len(),
                })?;
        }
        self.nucleo.reset();
        self.nucleo.set_pc(img.entrada);
        self.parada = None;
        Ok(img)
    }

    /// Carrega código/dados crus (programa montado à mão) e começa a executar em `entrada`.
    pub fn carregar_programa(
        &mut self,
        endereco: u32,
        bytes: &[u8],
        entrada: u32,
    ) -> Result<(), ErroMcu> {
        self.barramento
            .carregar(endereco, bytes)
            .map_err(|_| ErroMcu::ForaDaMemoria {
                endereco,
                tamanho: bytes.len(),
            })?;
        self.nucleo.reset();
        self.nucleo.set_pc(entrada);
        self.parada = None;
        Ok(())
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
            let pc = self.nucleo.pc();
            if pc & 0xffff_0000 == ROM_BASE && self.barramento.rom.is_none() {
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
        self.nucleo
            .advance_cycles(ciclos.min(u64::from(u32::MAX)) as u32);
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

    fn gancho_rom(&mut self, pc: u32) {
        let Some(&(_, _, gancho)) = GANCHOS.iter().find(|g| g.0 == pc) else {
            self.parada = Some(Parada::RomSemGancho { endereco: pc });
            return;
        };
        let (a2, a3, a4) = (
            self.nucleo.get_ar(2),
            self.nucleo.get_ar(3),
            self.nucleo.get_ar(4),
        );
        let mut custo = 4u64; // chamada + retorno
        let retorno = match gancho {
            Gancho::AtrasoUs => {
                custo += u64::from(a2) * CICLOS_POR_SEGUNDO / 1_000_000;
                0
            }
            Gancho::FrequenciaMhz => (CICLOS_POR_SEGUNDO / 1_000_000) as u32,
            Gancho::Putc => {
                self.barramento.perifericos.uart[0].transmitir(a2 as u8);
                0
            }
            Gancho::Memcpy => {
                for i in 0..a4 {
                    let b = self.barramento.read8(a3.wrapping_add(i)).unwrap_or(0);
                    let _ = self.barramento.write8(a2.wrapping_add(i), b);
                }
                custo += u64::from(a4);
                a2
            }
            Gancho::Memset => {
                for i in 0..a4 {
                    let _ = self.barramento.write8(a2.wrapping_add(i), a3 as u8);
                }
                custo += u64::from(a4);
                a2
            }
            Gancho::UartDivModify => {
                if let Some(u) = self.barramento.perifericos.uart.get_mut(a2 as usize) {
                    u.definir_divisor(a3);
                }
                0
            }
        };
        self.nucleo.return_from_stub(&mut self.barramento, retorno);
        // `return_from_stub` já cobrou 1 ciclo.
        self.passar(custo.saturating_sub(1).max(1));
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
    pub fn uart_escrever(&mut self, bytes: &[u8]) {
        self.barramento.perifericos.uart[0].receber(bytes);
        self.atualizar_irq();
    }

    /// Nível do pino (GPIO0..15). `None` se o pino não existe aqui (GPIO16 ainda não).
    pub fn gpio_ler(&self, pino: u8) -> Option<bool> {
        (pino < 16).then(|| self.barramento.perifericos.gpio.nivel() & (1 << pino) != 0)
    }

    /// Força um nível de fora (botão, sensor). Vale só enquanto o pino é entrada.
    pub fn gpio_definir(&mut self, pino: u8, nivel: bool) {
        if pino < 16 {
            let ciclo = self.ciclos;
            self.barramento
                .perifericos
                .gpio
                .definir_externo(pino, nivel, ciclo);
            self.atualizar_irq();
        }
    }

    pub fn gpio_soltar(&mut self, pino: u8) {
        if pino < 16 {
            let ciclo = self.ciclos;
            self.barramento.perifericos.gpio.soltar_externo(pino, ciclo);
            self.atualizar_irq();
        }
    }

    /// Esvazia e devolve as mudanças de nível dos pinos desde a última chamada.
    pub fn gpio_eventos(&mut self) -> Vec<EventoGpio> {
        std::mem::take(&mut self.barramento.perifericos.gpio.eventos)
    }
}
