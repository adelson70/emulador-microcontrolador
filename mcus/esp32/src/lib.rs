//! Família ESP32: executa firmware real sobre o núcleo do [esp32sim] (D2).
//!
//! Esta é a nossa fachada estável. O resto do projeto usa só os tipos daqui; o `Machine<S: Soc>`
//! do esp32sim fica escondido, para que trocar o commit fixado não espalhe mudanças.
//!
//! ```no_run
//! use mcu_esp32::{Chip, Esp32};
//! use std::time::Duration;
//!
//! let mut mcu = Esp32::novo(Chip::Esp32);
//! mcu.carregar_rom(&std::fs::read("esp32_rev300_rom.elf").unwrap()).unwrap();
//! mcu.carregar_firmware(&std::fs::read("firmware.factory.bin").unwrap()).unwrap();
//! mcu.rodar_por(Duration::from_secs(3));
//! print!("{}", String::from_utf8_lossy(&mcu.uart_saida()));
//! ```
//!
//! [esp32sim]: https://github.com/mikroverk/esp32sim

pub mod amostras;
pub mod elf;
pub mod firmware;
pub mod flash;
pub mod placa;
pub mod rom;

use esp_soc::{Machine, Soc, SocBus, Stop};
use nucleo::{
    Erro, EventoPino, Firmware, InfoMcu, Instante, Microcontrolador, Nivel, PinoId, Relogio,
};
use std::fmt;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

pub use nucleo::{Estado, FormatoFirmware};
pub use placa::{Placa, PLACAS};

/// MAC de fábrica usado quando ninguém escolhe outro (localmente administrado).
pub const MAC_PADRAO: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];
/// Frequência de referência do relógio emulado (ciclos por segundo) no ESP32 e no ESP32-S3.
/// O C3 e o C6 contam a 160 MHz (ver [`Chip::frequencia_hz`]).
pub const CICLOS_POR_SEGUNDO: u64 = 240_000_000;
/// Bootloader e tabela de partições padrão do ESP32 clássico (ESP-IDF 5.5.4, Apache-2.0; ver
/// `dados/classico/NOTICE.txt`). Usados quando o firmware é um ELF com segmentos de flash.
const BOOTLOADER_CLASSICO: &[u8] = include_bytes!("../dados/classico/bootloader.bin");
const PARTICOES_CLASSICO: &[u8] = include_bytes!("../dados/classico/particoes.bin");
/// Quantas fatias por segundo emulado `rodar_*` usa para recolher a serial (10 ms cada).
const FATIAS_POR_SEGUNDO: u64 = 100;
/// Pilha que o boot direto do S3 entrega ao app (a do bootloader; o esp32sim usa a mesma).
const PILHA_BOOT_DIRETO_S3: u32 = 0x3FCE_B000;
/// `RTC_CNTL_STORE4_REG` do S3 (`RTC_XTAL_FREQ_REG`): o bootloader do IDF 5.5 grava a frequência
/// do cristal (40 MHz) nos dois meios do registrador, `0x0028_0028` (visto no boot pela ROM).
const RTC_XTAL_FREQ_S3: u32 = 0x6000_80C0;

/// Chips suportados.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chip {
    /// ESP32 clássico (2× Xtensa LX6). No esp32sim: "early".
    Esp32,
    /// ESP32-S3 (2× Xtensa LX7). No esp32sim: "mature".
    Esp32S3,
    /// ESP32-C3 (1× RISC-V RV32IMC, 160 MHz). No esp32sim: "draft" (console).
    Esp32C3,
    /// ESP32-C6 (1× RISC-V RV32IMAC, 160 MHz). No esp32sim: "draft".
    Esp32C6,
}

/// Todos os chips, na ordem de apresentação.
pub const CHIPS: [Chip; 4] = [Chip::Esp32, Chip::Esp32S3, Chip::Esp32C3, Chip::Esp32C6];

impl Chip {
    /// Nome curto, como na linha de comando.
    pub fn nome(self) -> &'static str {
        match self {
            Chip::Esp32 => "esp32",
            Chip::Esp32S3 => "esp32s3",
            Chip::Esp32C3 => "esp32c3",
            Chip::Esp32C6 => "esp32c6",
        }
    }

    /// Núcleo RISC-V (C3, C6)? Os outros são Xtensa.
    pub fn eh_riscv(self) -> bool {
        matches!(self, Chip::Esp32C3 | Chip::Esp32C6)
    }

    /// Ciclos por segundo do relógio emulado do chip (o `CPU_HZ` do esp32sim).
    pub fn frequencia_hz(self) -> u64 {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::CPU_HZ,
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::CPU_HZ,
            Chip::Esp32C3 => <esp32c3::C3 as Soc>::CPU_HZ,
            Chip::Esp32C6 => <esp32c6::C6 as Soc>::CPU_HZ,
        }
    }

    /// Núcleos de CPU.
    pub fn nucleos(self) -> u8 {
        match self {
            Chip::Esp32 | Chip::Esp32S3 => 2,
            Chip::Esp32C3 | Chip::Esp32C6 => 1,
        }
    }

    /// UARTs do chip (UART0 a UART2 no ESP32 e no S3; UART0 e UART1 no C3 e no C6).
    pub fn uarts(self) -> u8 {
        match self {
            Chip::Esp32 | Chip::Esp32S3 => 3,
            Chip::Esp32C3 | Chip::Esp32C6 => 2,
        }
    }

    /// Arquivo da ROM de máscara no pacote `esp-rom-elfs`.
    pub fn arquivo_rom(self) -> &'static str {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::ROM_ELF,
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::ROM_ELF,
            Chip::Esp32C3 => <esp32c3::C3 as Soc>::ROM_ELF,
            Chip::Esp32C6 => <esp32c6::C6 as Soc>::ROM_ELF,
        }
    }

    /// Onde o bootloader fica na flash (0x1000 no clássico, 0 no S3, C3 e C6).
    pub fn deslocamento_bootloader(self) -> usize {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::BOOTLOADER_OFFSET,
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::BOOTLOADER_OFFSET,
            Chip::Esp32C3 => <esp32c3::C3 as Soc>::BOOTLOADER_OFFSET,
            Chip::Esp32C6 => <esp32c6::C6 as Soc>::BOOTLOADER_OFFSET,
        }
    }

    /// Confere o cabeçalho de uma imagem (bootloader ou app) feita para este chip.
    fn conferir_imagem(self, dados: &[u8]) -> Result<(), String> {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::check_image(dados),
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::check_image(dados),
            Chip::Esp32C3 => <esp32c3::C3 as Soc>::check_image(dados),
            Chip::Esp32C6 => <esp32c6::C6 as Soc>::check_image(dados),
        }
    }
}

impl fmt::Display for Chip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.nome())
    }
}

impl FromStr for Chip {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
            "esp32" => Ok(Chip::Esp32),
            "esp32s3" | "s3" => Ok(Chip::Esp32S3),
            "esp32c3" | "c3" => Ok(Chip::Esp32C3),
            "esp32c6" | "c6" => Ok(Chip::Esp32C6),
            _ => Err(format!(
                "chip desconhecido: {s} (use esp32, esp32s3, esp32c3 ou esp32c6)"
            )),
        }
    }
}

/// Como o chip vai dar boot.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Boot {
    /// Vetor de reset da ROM → bootloader → app, como no silício.
    Rom,
    /// Direto no app em 0x10000 (só ESP32-S3; o esp32sim não tem isso no clássico, e no C3 e
    /// no C6 ainda não funciona).
    App,
    /// ELF só com segmentos de RAM: copia para a RAM e começa no ponto de entrada.
    Ram(elf::ElfApp),
}

enum Maquina {
    Classico(Box<esp32::Machine>),
    S3(Box<esp32s3::Machine>),
    C3(Box<esp32c3::Machine>),
    C6(Box<esp32c6::Machine>),
}

/// Chama `$corpo` com `$m: &mut Machine<S>` do chip certo.
macro_rules! com_maquina {
    ($maq:expr, $m:ident => $corpo:expr) => {
        match $maq {
            Maquina::Classico($m) => $corpo,
            Maquina::S3($m) => $corpo,
            Maquina::C3($m) => $corpo,
            Maquina::C6($m) => $corpo,
        }
    };
}

mod ocioso;
mod rede;
mod rmt;
pub use rmt::cores_ws2812;

/// Um ESP32 emulado: ROM, flash, CPU, UART e GPIO.
pub struct Esp32 {
    chip: Chip,
    placa: &'static Placa,
    relogio: Relogio,
    maquina: Maquina,
    rom_carregada: bool,
    boot: Option<Boot>,
    iniciado: bool,
    parado: Option<String>,
    uart0: Vec<u8>,
    reinicios: u64,
    arquivo_flash: Option<flash::ArquivoFlash>,
    /// Salto longo do tempo ocioso no clássico ([`ocioso`]); ligado por padrão.
    salto_ocioso: bool,
    /// Quantos saltos longos foram dados (diagnóstico e testes).
    saltos: u64,
    /// Filas do modelo de placa do laboratório: quadros WS2812 do RMT e bytes das UART1/2.
    rmt: rmt::Fila,
    /// A captura das UART1/2 está ligada (sob demanda: desliga o salto do ocioso no clássico).
    uarts_ligadas: bool,
    /// Bytes das UART1 e UART2 ainda não lidos.
    uart_pendente: [Vec<u8>; 2],
}

impl Esp32 {
    /// Chip novo na placa padrão do chip (DevKit V1 no ESP32), flash apagada e sem ROM.
    pub fn novo(chip: Chip) -> Self {
        Self::com_mac(chip, MAC_PADRAO)
    }

    /// Como `novo`, com o MAC que os eFuses vão informar.
    pub fn com_mac(chip: Chip, mac: [u8; 6]) -> Self {
        Self::da_placa_com_mac(Placa::padrao(chip), mac)
    }

    /// Chip na placa dada (tamanho de flash e PSRAM da placa), flash apagada e sem ROM.
    pub fn da_placa(placa: &'static Placa) -> Self {
        Self::da_placa_com_mac(placa, MAC_PADRAO)
    }

    /// Como `da_placa`, com o MAC que os eFuses vão informar.
    pub fn da_placa_com_mac(placa: &'static Placa, mac: [u8; 6]) -> Self {
        let chip = placa.chip;
        let fila_rmt = rmt::Fila::default();
        let placa_rmt = || {
            Box::new(rmt::PlacaRmt {
                filas: fila_rmt.clone(),
                uarts: false,
            })
        };
        let mut maquina = match chip {
            Chip::Esp32 => {
                let mut m = esp32::machine(mac, placa.flash_bytes);
                // Como o `--chip esp32` do esp32sim: o JEDEC da flash segue o tamanho, e o
                // modelo de placa é o módulo puro (`esp32dev` = `none`), mais as filas do
                // laboratório (RMT e UART1/2).
                m.bus.set_flash_size(placa.flash_bytes);
                m.bus.board = placa_rmt();
                m.bus.attach_board_devices();
                if placa.psram_bytes > 0 {
                    m.bus
                        .set_psram_size(placa.psram_bytes)
                        .expect("tamanho de PSRAM da tabela de placas é aceito pelo chip");
                }
                Maquina::Classico(Box::new(m))
            }
            Chip::Esp32S3 => {
                // O esp32sim cria o S3 com 8 MB de flash e 2 MB de PSRAM.
                let mut m = esp32s3::machine(mac);
                if placa.flash_bytes != 8 << 20 {
                    m.bus.set_flash_size(placa.flash_bytes);
                }
                if placa.psram_bytes != 2 << 20 {
                    m.bus
                        .set_psram_size(placa.psram_bytes)
                        .expect("tamanho de PSRAM da tabela de placas é aceito pelo chip");
                }
                // O modelo padrão do S3 no esp32sim é o kit Atech (tela, alto-falante, botões
                // ligados a pinos). A DevKitC-1 é o módulo puro: as peças vêm da bancada.
                // Como o `none` do esp32sim, mais os quadros do RMT (LED RGB da placa).
                m.bus.board = placa_rmt();
                m.bus.attach_board_devices();
                Maquina::S3(Box::new(m))
            }
            Chip::Esp32C3 => {
                // Como o `--chip c3` do esp32sim: o JEDEC da flash segue o tamanho.
                let mut m = esp32c3::machine(mac, placa.flash_bytes);
                m.bus.set_flash_size(placa.flash_bytes);
                m.bus.board = placa_rmt();
                Maquina::C3(Box::new(m))
            }
            Chip::Esp32C6 => {
                // Como o `--chip c6` do esp32sim, com o módulo puro (sem placa com tela).
                let mut m = esp32c6::machine(mac, placa.flash_bytes);
                m.bus.set_flash_size(placa.flash_bytes);
                m.bus.board = placa_rmt();
                m.bus.attach_board_devices();
                Maquina::C6(Box::new(m))
            }
        };
        // A serial vai só para o nosso buffer, nunca direto para o stdout.
        com_maquina!(&mut maquina, m => m.console.capture = true);
        Esp32 {
            chip,
            placa,
            relogio: Relogio::novo(chip.frequencia_hz()),
            maquina,
            rom_carregada: false,
            boot: None,
            iniciado: false,
            parado: None,
            uart0: Vec::new(),
            reinicios: 0,
            arquivo_flash: None,
            salto_ocioso: true,
            rmt: fila_rmt,
            uarts_ligadas: false,
            uart_pendente: [vec![], vec![]],
            saltos: 0,
        }
    }

    pub fn chip(&self) -> Chip {
        self.chip
    }

    pub fn placa(&self) -> &'static Placa {
        self.placa
    }

    /// A flash do chip, inteira (o tamanho é o da placa).
    pub fn flash_bytes(&self) -> &[u8] {
        com_maquina!(&self.maquina, m => &m.bus.flash[..])
    }

    /// Tamanho da PSRAM em bytes (0 = sem PSRAM).
    pub fn psram_bytes(&self) -> usize {
        self.placa.psram_bytes
    }

    /// Liga a flash a um arquivo (flash persistente). Deve vir antes de `carregar_*` e da
    /// primeira chamada `rodar_*`.
    ///
    /// - Arquivo novo ou vazio: a flash começa apagada e o arquivo nasce no primeiro
    ///   [`salvar_flash`](Self::salvar_flash).
    /// - Arquivo com conteúdo: vira a flash (completado com `0xFF` até o tamanho da placa). Se
    ///   tiver bootloader, partições e app, o chip dá boot por ele sem outro firmware. Um
    ///   `carregar_*` depois grava por cima, mantendo o resto (NVS, SPIFFS).
    ///
    /// Devolve `true` se o arquivo já tinha conteúdo.
    pub fn usar_flash_em_arquivo(&mut self, caminho: &Path) -> Result<bool, String> {
        self.antes_do_boot()?;
        let (arquivo, conteudo) = flash::ArquivoFlash::abrir(caminho, self.placa.flash_bytes)?;
        let tinha = conteudo.is_some();
        if let Some(bytes) = conteudo {
            self.gravar_flash(0, &bytes)?;
            if firmware::detectar(self.chip, &bytes) == Ok(FormatoFirmware::ImagemFlash) {
                self.boot = Some(Boot::Rom);
            }
        }
        self.arquivo_flash = Some(arquivo);
        Ok(tinha)
    }

    /// Grava no arquivo o que mudou na flash desde a última vez (o firmware escreveu, ou um
    /// `carregar_*` gravou). Devolve quantos setores de 4 KiB foram gravados. Sem arquivo ligado,
    /// devolve 0.
    pub fn salvar_flash(&mut self) -> Result<usize, String> {
        let Esp32 {
            maquina,
            arquivo_flash,
            ..
        } = self;
        match arquivo_flash {
            Some(a) => a.salvar(com_maquina!(&*maquina, m => &m.bus.flash[..])),
            None => Ok(0),
        }
    }

    /// Carrega a ROM de máscara (ELF do pacote `esp-rom-elfs`). Necessária para dar boot pela
    /// ROM; ver o módulo [`rom`] para achar ou baixar o arquivo.
    pub fn carregar_rom(&mut self, elf: &[u8]) -> Result<(), String> {
        com_maquina!(&mut self.maquina, m => m.load_rom(elf))?;
        self.rom_carregada = true;
        Ok(())
    }

    /// Grava o firmware na flash e escolhe o boot. Aceita a imagem inteira da flash ou só o app
    /// (ver [`FormatoFirmware`]). Deve vir antes da primeira chamada `rodar_*`.
    pub fn carregar_firmware(&mut self, dados: &[u8]) -> Result<FormatoFirmware, String> {
        self.antes_do_boot()?;
        let formato = firmware::detectar(self.chip, dados)?;
        match formato {
            FormatoFirmware::Elf => return self.carregar_elf(dados),
            FormatoFirmware::Partes => unreachable!("a detecção não devolve Partes"),
            FormatoFirmware::ImagemFlash => {
                self.gravar_flash(0, dados)?;
                self.boot = Some(Boot::Rom);
            }
            FormatoFirmware::App => {
                if self.chip != Chip::Esp32S3 {
                    return Err(format!(
                        "o {} só dá boot pela ROM: passe a imagem inteira da flash (esptool \
                         merge_bin) ou o bootloader e as partições junto do app",
                        self.chip
                    ));
                }
                self.gravar_flash(firmware::DESLOCAMENTO_APP, dados)?;
                self.boot = Some(Boot::App);
            }
        }
        Ok(formato)
    }

    /// Grava os três arquivos de um build (bootloader, tabela de partições e app) nos seus
    /// lugares, como o `esptool write_flash`. O boot é pela ROM.
    pub fn carregar_partes(
        &mut self,
        bootloader: &[u8],
        particoes: &[u8],
        app: &[u8],
    ) -> Result<(), String> {
        self.antes_do_boot()?;
        for (nome, dados) in [("bootloader", bootloader), ("app", app)] {
            if dados.first() != Some(&0xE9) {
                return Err(format!(
                    "o {nome} não é uma imagem do ESP (não começa com 0xE9)"
                ));
            }
        }
        let chip = self.chip;
        chip.conferir_imagem(bootloader)
            .map_err(|e| format!("bootloader: {e}"))?;
        chip.conferir_imagem(app).map_err(|e| format!("app: {e}"))?;
        self.gravar_flash(self.chip.deslocamento_bootloader(), bootloader)?;
        self.gravar_flash(firmware::DESLOCAMENTO_PARTICOES, particoes)?;
        self.gravar_flash(firmware::DESLOCAMENTO_APP, app)?;
        self.boot = Some(Boot::Rom);
        Ok(())
    }

    /// Carrega um ELF de app (ver o módulo [`elf`]): só com segmentos de RAM, roda direto; com
    /// segmentos de flash, vira imagem de app em 0x10000 (e, no ESP32 clássico, usa o
    /// bootloader e as partições que já estão na flash ou, se não houver, os embutidos).
    pub fn carregar_elf(&mut self, bytes: &[u8]) -> Result<FormatoFirmware, String> {
        self.antes_do_boot()?;
        if self.chip.eh_riscv() {
            return Err(format!(
                "ELF ainda não é aceito no {} (o leitor de ELF é só Xtensa): passe a imagem \
                 inteira da flash ou o bootloader, as partições e o app",
                self.chip
            ));
        }
        let app = elf::analisar(bytes)?;
        if app.so_ram(self.chip) {
            self.boot = Some(Boot::Ram(app));
            return Ok(FormatoFirmware::Elf);
        }
        let imagem = elf::para_imagem_app(self.chip, &app)?;
        let area = firmware::DESLOCAMENTO_APP..firmware::DESLOCAMENTO_APP + imagem.len();
        if self.flash_bytes().len() < area.end {
            return Err(format!(
                "o app do ELF tem {} bytes e não cabe na flash da placa {}",
                imagem.len(),
                self.placa.id
            ));
        }
        match self.chip {
            Chip::Esp32 => {
                let flash = self.flash_bytes();
                let ja_tem = flash.get(0x1000) == Some(&0xE9)
                    && flash.get(
                        firmware::DESLOCAMENTO_PARTICOES..firmware::DESLOCAMENTO_PARTICOES + 2,
                    ) == Some(&[0xAA, 0x50][..]);
                if !ja_tem {
                    self.gravar_flash(self.chip.deslocamento_bootloader(), BOOTLOADER_CLASSICO)?;
                    self.gravar_flash(firmware::DESLOCAMENTO_PARTICOES, PARTICOES_CLASSICO)?;
                }
                self.gravar_flash(firmware::DESLOCAMENTO_APP, &imagem)?;
                self.boot = Some(Boot::Rom);
            }
            Chip::Esp32S3 => {
                self.gravar_flash(firmware::DESLOCAMENTO_APP, &imagem)?;
                self.boot = Some(Boot::App);
            }
            Chip::Esp32C3 | Chip::Esp32C6 => unreachable!("RISC-V recusado acima"),
        }
        Ok(FormatoFirmware::Elf)
    }

    /// O firmware carregado dá boot pela ROM de máscara (então `carregar_rom` é obrigatório)?
    pub fn precisa_rom(&self) -> bool {
        self.boot == Some(Boot::Rom)
    }

    fn antes_do_boot(&self) -> Result<(), String> {
        if self.iniciado {
            Err("o chip já está rodando; crie outro para trocar o firmware".into())
        } else {
            Ok(())
        }
    }

    fn gravar_flash(&mut self, deslocamento: usize, dados: &[u8]) -> Result<(), String> {
        com_maquina!(&mut self.maquina, m => m.write_flash(deslocamento, dados))
    }

    fn iniciar(&mut self) -> Result<(), String> {
        match self.boot.clone() {
            None => Err("nenhum firmware carregado".into()),
            Some(Boot::Rom) if !self.rom_carregada => Err(format!(
                "falta a ROM de máscara ({}) para dar boot pela ROM",
                self.chip.arquivo_rom()
            )),
            Some(Boot::Rom) => {
                com_maquina!(&mut self.maquina, m => m.boot_rom());
                Ok(())
            }
            Some(Boot::App) => self.boot_direto(),
            Some(Boot::Ram(app)) => com_maquina!(&mut self.maquina, m => boot_ram(m, &app)),
        }
    }

    /// Boot direto no app em 0x10000 (só S3), com o que o bootloader deixaria pronto e o
    /// `boot_app` do esp32sim (commit fixado) ainda não deixa:
    ///
    /// - **Área de salvamento do quadro de quem chamou o app.** O `call_start_cpu0` é chamado
    ///   pelo bootloader com `call8`; quando as janelas de registradores dão a volta (8 chamadas
    ///   aninhadas no começo do IDF), o tratador `WindowOverflow8` lê em `[sp - 12]` o ponteiro
    ///   de pilha do quadro de baixo. Sem bootloader, ali havia zero: o tratador gravava em
    ///   `0xffffffe0`, dava exceção dupla e o IDF parava em "Unhandled debug exception" (o
    ///   pânico que o hello_world do S3 mostrava). Enchemos 1 KiB abaixo da pilha inicial com
    ///   o próprio topo da pilha: o tratador grava os registradores extras dentro do quadro do
    ///   `call_start_cpu0`, como no silício. Correção a propor no `boot_core` do esp32sim (D2).
    /// - **Frequência do cristal no `RTC_CNTL_STORE4`.** O `boot_app` grava `0xFFD7_0028`, que o
    ///   IDF 5.5 não aceita (quer o mesmo valor nos dois meios) e avisa "invalid
    ///   RTC_XTAL_FREQ_REG value". Gravamos o que o bootloader grava.
    fn boot_direto(&mut self) -> Result<(), String> {
        match &mut self.maquina {
            Maquina::S3(m) => {
                m.boot_app(firmware::DESLOCAMENTO_APP)?;
                let topo = PILHA_BOOT_DIRETO_S3;
                let area: Vec<u8> = std::iter::repeat_n(topo.to_le_bytes(), 256)
                    .flatten()
                    .collect();
                m.bus.load_bytes(topo - area.len() as u32, &area)?;
                emu_core::Bus::write32_unpriced(&mut m.bus, RTC_XTAL_FREQ_S3, 0x0028_0028)
                    .map_err(|e| format!("RTC_CNTL_STORE4: {e:?}"))?;
                Ok(())
            }
            _ => Err(format!("o {} não tem boot direto no app", self.chip)),
        }
    }

    /// Anda `ciclos` do relógio emulado ([`Chip::frequencia_hz`]). Reinícios pedidos pelo firmware
    /// (`esp_restart`, watchdog) voltam pela ROM, como no silício.
    pub fn rodar_ciclos(&mut self, ciclos: u64) -> Estado {
        if let Some(motivo) = &self.parado {
            return Estado::Parado(motivo.clone());
        }
        if !self.iniciado {
            if let Err(e) = self.iniciar() {
                self.parado = Some(e.clone());
                return Estado::Parado(e);
            }
            self.iniciado = true;
        }
        let pela_rom = self.boot == Some(Boot::Rom);
        let fatia = self.chip.frequencia_hz() / FATIAS_POR_SEGUNDO;
        let (uart0, reinicios, saltos) = (&mut self.uart0, &mut self.reinicios, &mut self.saltos);
        let resultado = match &mut self.maquina {
            Maquina::Classico(m) if self.salto_ocioso => {
                let salto = Salto {
                    passos: ocioso::PASSOS_CLASSICO,
                    saltar: ocioso::saltar_classico,
                };
                rodar(m, ciclos, fatia, pela_rom, uart0, saltos, reinicios, salto)
            }
            Maquina::Classico(m) => rodar(
                m,
                ciclos,
                fatia,
                pela_rom,
                uart0,
                saltos,
                reinicios,
                Salto::NENHUM,
            ),
            Maquina::S3(m) => rodar(
                m,
                ciclos,
                fatia,
                pela_rom,
                uart0,
                saltos,
                reinicios,
                Salto::NENHUM,
            ),
            Maquina::C3(m) => rodar(
                m,
                ciclos,
                fatia,
                pela_rom,
                uart0,
                saltos,
                reinicios,
                Salto::NENHUM,
            ),
            Maquina::C6(m) => rodar(
                m,
                ciclos,
                fatia,
                pela_rom,
                uart0,
                saltos,
                reinicios,
                Salto::NENHUM,
            ),
        };
        match resultado {
            Ok(()) => Estado::Rodando,
            Err(motivo) => {
                self.parado = Some(motivo.clone());
                Estado::Parado(motivo)
            }
        }
    }

    /// Anda `duracao` de tempo emulado.
    pub fn rodar_por(&mut self, duracao: Duration) -> Estado {
        let ciclos = duracao.as_nanos() * u128::from(self.chip.frequencia_hz()) / 1_000_000_000;
        self.rodar_ciclos(u64::try_from(ciclos).unwrap_or(u64::MAX))
    }

    /// Tempo emulado desde o boot (inclui reinícios).
    pub fn tempo_emulado(&self) -> Duration {
        let ciclos = com_maquina!(&self.maquina, m => m.bus.cycles());
        Duration::from_nanos(
            u64::try_from(
                u128::from(ciclos) * 1_000_000_000 / u128::from(self.chip.frequencia_hz()),
            )
            .unwrap_or(u64::MAX),
        )
    }

    /// Instruções executadas por todos os núcleos.
    pub fn instrucoes(&self) -> u64 {
        com_maquina!(&self.maquina, m => m.insns())
    }

    /// Quantas vezes o chip reiniciou (software ou watchdog).
    pub fn reinicios(&self) -> u64 {
        self.reinicios
    }

    /// Liga ou desliga o salto longo do tempo ocioso no ESP32 clássico (ligado por padrão; nos
    /// outros chips não há salto próprio). Desligado, o esp32sim pula o ocioso no passo dele, de
    /// 512 ciclos: a saída é a mesma, só mais lenta. Serve para testes e diagnóstico.
    pub fn usar_salto_ocioso(&mut self, ligado: bool) {
        self.salto_ocioso = ligado;
    }

    /// Quantos saltos longos do tempo ocioso o chip deu desde que foi criado.
    pub fn saltos_ociosos(&self) -> u64 {
        self.saltos
    }

    /// Bytes que o firmware escreveu na UART0 desde a última chamada.
    pub fn uart_saida(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.uart0)
    }

    /// Bytes do PC para a UART0 do chip (o que se digita no monitor serial).
    pub fn uart_escrever(&mut self, dados: &[u8]) {
        com_maquina!(&mut self.maquina, m => m.bus.uart_input(0, dados));
    }

    /// Como `uart_escrever`, para a UART `porta` (0 a 2; 0 e 1 no C3 e no C6).
    pub fn uart_escrever_em(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        if porta >= self.chip.uarts() {
            return Err(Erro::PortaInexistente(porta));
        }
        com_maquina!(&mut self.maquina, m => m.bus.uart_input(usize::from(porta), dados));
        Ok(())
    }

    /// Liga ou desliga o registro de eventos de pino (`eventos_gpio`). Os eventos saem datados
    /// no relógio emulado: o que o firmware escreveu nos pinos de saída e o que `gpio_definir`
    /// aplicou de fora.
    pub fn observar_gpio(&mut self, ligado: bool) {
        com_maquina!(&mut self.maquina, m => m.bus.observe_gpio(ligado));
    }

    /// Mudanças de nível de pino desde a última chamada, em ordem de tempo.
    pub fn eventos_gpio(&mut self) -> Vec<EventoPino> {
        let relogio = self.relogio;
        let brutos = com_maquina!(&mut self.maquina, m => m.bus.take_gpio_events());
        brutos
            .into_iter()
            .map(|(ciclo, pino, alto)| EventoPino {
                pino: PinoId(u16::from(pino)),
                nivel: Nivel::from(alto),
                t: relogio.instante(ciclo),
            })
            .collect()
    }

    /// Aplica `milivolts` num pino com ADC. Erro se o pino não tem ADC neste chip.
    pub fn adc_definir_mv(&mut self, pino: u8, milivolts: u32) -> Result<(), Erro> {
        if self.adc_contagem(pino).is_none() {
            return Err(Erro::PinoInexistente(PinoId(u16::from(pino))));
        }
        let volts = milivolts as f32 / 1000.0;
        com_maquina!(&mut self.maquina, m => m.bus.analog_set(pino, esp_periph::AnalogSource::Const(volts)));
        Ok(())
    }

    /// Contagem da última conversão do ADC no pino; `None` se o pino não tem ADC.
    pub fn adc_contagem(&self, pino: u8) -> Option<u16> {
        com_maquina!(&self.maquina, m => m.bus.adc_observation(pino)).map(|o| o.raw)
    }

    /// Quadros WS2812 que o RMT transmitiu desde a última chamada: `(pino, bits)`.
    pub fn quadros_rmt(&mut self) -> Vec<(u8, Vec<bool>)> {
        self.rmt.tirar_rmt()
    }

    /// Liga ou desliga a captura das UART1/2. Ligada, o barramento decodifica as rotas das UARTs
    /// a cada byte e, no clássico, o salto do tempo ocioso fica desligado; por isso só liga
    /// quando alguém lê essas portas.
    pub fn capturar_uarts(&mut self, ligar: bool) {
        if ligar == self.uarts_ligadas {
            return;
        }
        let filas = self.rmt.clone();
        com_maquina!(&mut self.maquina, m => {
            m.bus.board = Box::new(rmt::PlacaRmt { filas: filas.clone(), uarts: ligar });
            m.bus.attach_board_devices();
        });
        self.uarts_ligadas = ligar;
    }

    /// A captura das UART1/2 está ligada.
    pub fn uarts_capturadas(&self) -> bool {
        self.uarts_ligadas
    }

    /// Bytes da UART1 ou UART2 desde a última leitura. A primeira leitura liga a captura e volta
    /// vazia (o que saiu antes não foi guardado).
    fn uart_extra(&mut self, porta: u8) -> Vec<u8> {
        if !self.uarts_ligadas {
            self.capturar_uarts(true);
            return vec![];
        }
        for (p, b) in self.rmt.tirar_uart() {
            if let Some(buf) = self.uart_pendente.get_mut(usize::from(p) - 1) {
                buf.push(b);
            }
        }
        std::mem::take(&mut self.uart_pendente[usize::from(porta) - 1])
    }

    /// Aperta o botão de reset: o chip volta ao início do boot com a mesma flash. O relógio
    /// emulado continua de onde estava. Antes da primeira execução não faz nada.
    pub fn reiniciar(&mut self) {
        self.uart0.clear();
        if !self.iniciado {
            return;
        }
        com_maquina!(&mut self.maquina, m => m.reboot());
        self.reinicios += 1;
        self.parado = match self.boot.clone() {
            Some(Boot::Rom) => None,
            Some(Boot::App) => self.boot_direto().err(),
            Some(Boot::Ram(app)) => com_maquina!(&mut self.maquina, m => boot_ram(m, &app)).err(),
            None => Some("nenhum firmware carregado".into()),
        };
    }

    /// Nível de um pino: o que o chip está pondo nele, se for saída; senão, o que chega de
    /// fora. `None` para um pino que o chip não tem.
    pub fn gpio_ler(&self, pino: u8) -> Option<bool> {
        com_maquina!(&self.maquina, m => {
            let estado = m.bus.gpio_state(pino)?;
            if estado.output_enable {
                Some(estado.output)
            } else {
                Some(m.bus.gpio_input() & (1u64 << pino) != 0)
            }
        })
    }

    /// Põe um nível num pino de fora (botão, sensor). Vale até `gpio_soltar`.
    pub fn gpio_definir(&mut self, pino: u8, nivel: bool) {
        com_maquina!(&mut self.maquina, m => m.bus.gpio_set_input(pino, nivel));
    }

    /// Solta o pino: os pull-up/pull-down do chip voltam a decidir o nível.
    pub fn gpio_soltar(&mut self, pino: u8) {
        com_maquina!(&mut self.maquina, m => m.bus.gpio_release_input(pino));
    }
}

impl Microcontrolador for Esp32 {
    fn info(&self) -> InfoMcu {
        InfoMcu {
            familia: "esp32",
            chip: self.chip.nome(),
            placa: self.placa.info(),
            frequencia_hz: self.chip.frequencia_hz(),
            nucleos: self.chip.nucleos(),
            uarts: self.chip.uarts(),
        }
    }

    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro> {
        if self.iniciado {
            return Err(Erro::Estado(
                "o chip já está rodando; use reset ou crie outro para trocar o firmware".into(),
            ));
        }
        match firmware {
            Firmware::Arquivo(dados) => self.carregar_firmware(dados),
            Firmware::Partes {
                bootloader,
                particoes,
                app,
            } => self
                .carregar_partes(bootloader, particoes, app)
                .map(|()| FormatoFirmware::Partes),
        }
        .map_err(Erro::Firmware)
    }

    fn reset(&mut self) {
        self.reiniciar();
    }

    fn agora(&self) -> Instante {
        self.relogio
            .instante(com_maquina!(&self.maquina, m => m.bus.cycles()))
    }

    fn executar_ate(&mut self, ate: Instante) -> Estado {
        let alvo = self.relogio.ciclos(ate);
        let atual = com_maquina!(&self.maquina, m => m.bus.cycles());
        if alvo <= atual {
            return match &self.parado {
                Some(m) => Estado::Parado(m.clone()),
                None => Estado::Rodando,
            };
        }
        self.rodar_ciclos(alvo - atual)
    }

    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro> {
        match porta {
            0 => Ok(self.uart_saida()),
            n if n < self.chip.uarts() => Ok(self.uart_extra(n)),
            n => Err(Erro::PortaInexistente(n)),
        }
    }

    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro> {
        self.uart_escrever_em(porta, dados)
    }

    fn pino_ler(&self, pino: PinoId) -> Option<Nivel> {
        let n = u8::try_from(pino.0).ok()?;
        self.gpio_ler(n).map(Nivel::from)
    }

    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro> {
        let n = self.pino_valido(pino)?;
        self.gpio_definir(n, nivel.into());
        Ok(())
    }

    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro> {
        let n = self.pino_valido(pino)?;
        self.gpio_soltar(n);
        Ok(())
    }

    fn observar_pinos(&mut self, ligado: bool) {
        self.observar_gpio(ligado);
    }

    fn eventos_pino(&mut self) -> Vec<EventoPino> {
        self.eventos_gpio()
    }

    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro> {
        let n = u8::try_from(pino.0).map_err(|_| Erro::PinoInexistente(pino))?;
        self.adc_definir_mv(n, milivolts)
    }

    fn analogico_ler(&self, pino: PinoId) -> Option<u16> {
        self.adc_contagem(u8::try_from(pino.0).ok()?)
    }

    fn persistir(&mut self) -> Result<(), Erro> {
        self.salvar_flash().map(|_| ()).map_err(Erro::Arquivo)
    }
}

impl Esp32 {
    fn pino_valido(&self, pino: PinoId) -> Result<u8, Erro> {
        u8::try_from(pino.0)
            .ok()
            .filter(|&n| self.gpio_ler(n).is_some())
            .ok_or(Erro::PinoInexistente(pino))
    }
}

/// Copia os segmentos do ELF para a RAM (zerando o bss) e põe a CPU 0 no ponto de entrada.
fn boot_ram<S: Soc>(m: &mut Machine<S>, app: &elf::ElfApp) -> Result<(), String> {
    for seg in &app.segmentos {
        let mut bytes = seg.dados.clone();
        bytes.resize(seg.tamanho_mem as usize, 0);
        m.bus
            .load_bytes(seg.endereco, &bytes)
            .map_err(|e| format!("segmento em {:#x}: {e}", seg.endereco))?;
    }
    S::boot_core(&mut m.cores[0], app.entrada);
    Ok(())
}

/// Como o laço de `rodar` trata o tempo ocioso de um chip.
struct Salto<S: Soc> {
    /// Passos de agendamento por chamada a `Machine::run` (`u64::MAX` = só a fatia limita).
    passos: u64,
    /// Anda o tempo ocioso até o alvo, antes de cada chamada a `Machine::run` ([`ocioso`]).
    /// Soma em `saltos` cada salto longo que der.
    saltar: fn(&mut Machine<S>, u64, &mut u64) -> Option<Stop>,
}

impl<S: Soc> Salto<S> {
    /// Sem salto próprio: o esp32sim pula o ocioso sozinho, no passo dele (`IDLE_CHUNK`).
    const NENHUM: Self = Salto {
        passos: u64::MAX,
        saltar: |_, _, _| None,
    };
}

/// Anda até `ciclos` à frente, em fatias de `fatia` ciclos, recolhendo a UART0 a cada fatia.
/// Antes de cada fatia, `salto` pode avançar de uma vez o tempo em que os núcleos dormem.
#[allow(clippy::too_many_arguments)]
fn rodar<S: Soc>(
    m: &mut Machine<S>,
    ciclos: u64,
    fatia: u64,
    pela_rom: bool,
    uart0: &mut Vec<u8>,
    saltos: &mut u64,
    reinicios: &mut u64,
    salto: Salto<S>,
) -> Result<(), String> {
    let alvo = m.bus.cycles().saturating_add(ciclos);
    loop {
        let parada = match (salto.saltar)(m, alvo, saltos) {
            Some(parada) => parada,
            None => {
                let agora = m.bus.cycles();
                if agora >= alvo {
                    return Ok(());
                }
                m.max_cycles = alvo.min(agora.saturating_add(fatia));
                m.run(salto.passos)
            }
        };
        uart0.append(&mut m.console.uart0);
        // `console.all` guarda tudo de novo; não precisamos dele.
        m.console.all.clear();
        match parada {
            Stop::Halted | Stop::MaxInsns => {}
            Stop::SwReset if pela_rom => {
                m.reboot();
                *reinicios += 1;
            }
            Stop::SwReset => {
                return Err(
                    "o firmware reiniciou o chip; sem boot pela ROM não há como voltar".into(),
                )
            }
            outra => return Err(format!("o emulador parou: {outra:?}")),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// UART1 do S3 a 9600 no GPIO5 (mesma sequência de registradores do teste
    /// `uart_endpoint` do esp32sim): os bytes saem por `uart_ler(1)` depois que a captura liga.
    #[test]
    fn uart1_sai_pela_captura_sob_demanda() {
        let mut e = Esp32::da_placa(Placa::padrao(Chip::Esp32S3));
        assert!(!e.uarts_capturadas());
        assert!(
            e.uart_ler(1).unwrap().is_empty(),
            "a primeira leitura só liga"
        );
        assert!(e.uarts_capturadas());
        let Maquina::S3(m) = &mut e.maquina else {
            unreachable!()
        };
        let bus = &mut m.bus;
        let (uart, gpio, mux, relogio) = (0x6001_0000, 0x6000_4000, 0x6000_9000, 0x6001_0078);
        emu_core::Bus::write32(bus, relogio, (3 << 20) | (1 << 12)).unwrap();
        emu_core::Bus::write32(bus, uart + 0x14, 2083 | (5 << 20)).unwrap();
        emu_core::Bus::write32(bus, gpio + 0x24, 1 << 5).unwrap();
        emu_core::Bus::write32(bus, mux + 4 + 5 * 4, 1 << 12).unwrap();
        emu_core::Bus::write32(bus, gpio + 0x554 + 5 * 4, 15).unwrap();
        emu_core::Bus::write32(bus, uart, u32::from(b'O')).unwrap();
        emu_core::Bus::write32(bus, uart, u32::from(b'k')).unwrap();
        emu_core::Bus::tick(bus, 256);
        assert_eq!(e.uart_ler(1).unwrap(), b"Ok");
        assert!(e.uart_ler(2).unwrap().is_empty());
        assert!(matches!(e.uart_ler(3), Err(Erro::PortaInexistente(3))));
    }

    #[test]
    fn nomes_de_chip() {
        assert_eq!("esp32".parse::<Chip>(), Ok(Chip::Esp32));
        assert_eq!("ESP32-S3".parse::<Chip>(), Ok(Chip::Esp32S3));
        assert_eq!("s3".parse::<Chip>(), Ok(Chip::Esp32S3));
        assert!("esp8266".parse::<Chip>().is_err());
        assert_eq!(Chip::Esp32.arquivo_rom(), "esp32_rev300_rom.elf");
        assert_eq!(Chip::Esp32S3.arquivo_rom(), "esp32s3_rev0_rom.elf");
        assert_eq!(Chip::Esp32.deslocamento_bootloader(), 0x1000);
        assert_eq!(Chip::Esp32S3.deslocamento_bootloader(), 0);
        assert_eq!("ESP32-C3".parse::<Chip>(), Ok(Chip::Esp32C3));
        assert_eq!("c6".parse::<Chip>(), Ok(Chip::Esp32C6));
        assert_eq!(Chip::Esp32C3.arquivo_rom(), "esp32c3_rev3_rom.elf");
        assert_eq!(Chip::Esp32C6.arquivo_rom(), "esp32c6_rev0_rom.elf");
        assert_eq!(Chip::Esp32C3.deslocamento_bootloader(), 0);
        assert_eq!(Chip::Esp32C6.deslocamento_bootloader(), 0);
        assert_eq!(Chip::Esp32.frequencia_hz(), CICLOS_POR_SEGUNDO);
        assert_eq!(Chip::Esp32C3.frequencia_hz(), 160_000_000);
        assert_eq!(Chip::Esp32C6.frequencia_hz(), 160_000_000);
        assert!(Chip::Esp32C3.eh_riscv() && !Chip::Esp32S3.eh_riscv());
    }

    #[test]
    fn riscv_recusa_app_sozinho_e_elf() {
        for chip in [Chip::Esp32C3, Chip::Esp32C6] {
            let mut mcu = Esp32::novo(chip);
            let mut app = vec![0u8; 64];
            app[0] = 0xE9;
            assert!(mcu.carregar_firmware(&app).unwrap_err().contains("ROM"));
            let erro = mcu.carregar_firmware(b"\x7fELF\x01\x01\x01").unwrap_err();
            assert!(erro.contains("ELF"), "{erro}");
        }
    }

    #[test]
    fn relogio_do_c3_conta_a_160_mhz() {
        let mcu = Esp32::novo(Chip::Esp32C3);
        let info = mcu.info();
        assert_eq!((info.nucleos, info.uarts), (1, 2));
        assert_eq!(info.frequencia_hz, 160_000_000);
        assert_eq!(mcu.relogio.instante(160_000_000), Instante::de_ms(1000));
    }

    #[test]
    fn sem_firmware_nao_roda() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        assert_eq!(
            mcu.rodar_por(Duration::from_millis(1)),
            Estado::Parado("nenhum firmware carregado".into())
        );
    }

    #[test]
    fn classico_recusa_app_sozinho() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        let mut app = vec![0u8; 64];
        app[0] = 0xE9;
        assert!(mcu.carregar_firmware(&app).unwrap_err().contains("ROM"));
    }

    #[test]
    fn boot_pela_rom_exige_rom() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/hello-classico");
        let ler = |n: &str| std::fs::read(pasta.join(n)).unwrap();
        mcu.carregar_partes(
            &ler("bootloader.bin"),
            &ler("particoes.bin"),
            &ler("app.bin"),
        )
        .unwrap();
        match mcu.rodar_por(Duration::from_millis(1)) {
            Estado::Parado(m) => assert!(m.contains("ROM"), "{m}"),
            e => panic!("devia parar sem ROM: {e:?}"),
        }
    }

    #[test]
    fn pinos_que_o_classico_nao_tem() {
        let mcu = Esp32::novo(Chip::Esp32);
        assert_eq!(mcu.gpio_ler(24), None);
        assert_eq!(mcu.gpio_ler(40), None);
        assert!(mcu.gpio_ler(2).is_some());
    }

    #[test]
    fn nivel_posto_de_fora_e_lido_no_pino_de_entrada() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.gpio_definir(4, true);
        assert_eq!(mcu.gpio_ler(4), Some(true));
        mcu.gpio_definir(4, false);
        assert_eq!(mcu.gpio_ler(4), Some(false));
    }

    fn eventos_do_blink(ate: Duration) -> Vec<EventoPino> {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.carregar_firmware(&amostras::elf_blink(2, 100)).unwrap();
        mcu.observar_pinos(true);
        assert_eq!(mcu.executar_ate(Instante(0) + ate), Estado::Rodando);
        mcu.eventos_pino()
    }

    #[test]
    fn elf_so_de_ram_roda_direto_e_pisca_o_pino() {
        let ev = eventos_do_blink(Duration::from_millis(1));
        // Meio período = 100 voltas * 2 instruções: dezenas de bordas em 1 ms.
        assert!(ev.len() > 20, "{} eventos", ev.len());
        assert!(ev.iter().all(|e| e.pino == PinoId(2)));
        // O primeiro evento é o pino virando saída (nível baixo); depois alterna alto/baixo.
        assert_eq!(ev[0].nivel, Nivel::Baixo);
        for (i, e) in ev.iter().enumerate() {
            assert_eq!(e.nivel, Nivel::from(i % 2 == 1), "evento {i}");
        }
        // Em ordem de tempo e com meio período quase constante: o modelo de custo do esp32sim
        // cobra um pouco mais de vez em quando (ex.: 4800 ns normal, 6400 ns nessas vezes).
        assert!(ev.windows(2).all(|w| w[0].t <= w[1].t));
        let meio: Vec<u64> = ev[1..]
            .windows(2)
            .map(|w| (w[1].t - w[0].t).as_nanos() as u64)
            .collect();
        let min = *meio.iter().min().unwrap();
        let max = *meio.iter().max().unwrap();
        assert!(max < min * 2, "meio período varia de {min} a {max} ns");
        let tipicos = meio.iter().filter(|&&d| d == min).count();
        assert!(
            tipicos * 4 >= meio.len() * 3,
            "{tipicos} de {} no valor típico",
            meio.len()
        );
        // 100 voltas de 2 instruções, a 240 MHz de referência: alguns microssegundos.
        assert!((1_000..20_000).contains(&min), "meio período de {min} ns");
    }

    #[test]
    fn mesma_entrada_mesmos_eventos() {
        let a = eventos_do_blink(Duration::from_micros(300));
        let b = eventos_do_blink(Duration::from_micros(300));
        assert!(!a.is_empty());
        assert_eq!(a, b, "D13: execução determinística");
    }

    #[test]
    fn sem_observar_nao_ha_eventos() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.carregar_firmware(&amostras::elf_blink(2, 100)).unwrap();
        mcu.executar_ate(Instante::de_ms(1));
        assert!(mcu.eventos_pino().is_empty());
    }

    #[test]
    fn nivel_aplicado_de_fora_vira_evento_datado() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.observar_pinos(true);
        mcu.pino_definir(PinoId(4), Nivel::Alto).unwrap();
        mcu.pino_definir(PinoId(4), Nivel::Baixo).unwrap();
        let ev = mcu.eventos_pino();
        assert_eq!(
            ev,
            [
                EventoPino {
                    pino: PinoId(4),
                    nivel: Nivel::Alto,
                    t: Instante::ZERO
                },
                EventoPino {
                    pino: PinoId(4),
                    nivel: Nivel::Baixo,
                    t: Instante::ZERO
                },
            ]
        );
        assert!(mcu.eventos_pino().is_empty(), "a leitura esvazia a fila");
        mcu.pino_soltar(PinoId(4)).unwrap();
    }

    #[test]
    fn reset_recomeca_o_programa_sem_zerar_o_relogio() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.carregar_firmware(&amostras::elf_blink(2, 100)).unwrap();
        mcu.observar_pinos(true);
        mcu.executar_ate(Instante::de_ms(1));
        let antes = mcu.agora();
        mcu.eventos_pino();
        mcu.reset();
        assert_eq!(mcu.reinicios(), 1);
        assert!(mcu.agora() >= antes, "o relógio não volta a zero");
        mcu.executar_ate(antes + Duration::from_millis(1));
        let ev = mcu.eventos_pino();
        assert!(ev.len() > 20, "o programa rodou de novo: {}", ev.len());
        assert!(
            ev.iter().all(|e| e.t >= antes),
            "eventos datados depois do reset"
        );
    }

    #[test]
    fn executar_ate_no_passado_nao_faz_nada() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.carregar_firmware(&amostras::elf_blink(2, 100)).unwrap();
        mcu.executar_ate(Instante::de_ms(1));
        let t = mcu.agora();
        assert!(t >= Instante::de_ms(1));
        assert_eq!(mcu.executar_ate(Instante::de_ms(0)), Estado::Rodando);
        assert_eq!(mcu.agora(), t);
    }

    #[test]
    fn placas_tem_flash_e_psram_proprias() {
        for placa in PLACAS {
            let mcu = Esp32::da_placa(placa);
            assert_eq!(mcu.flash_bytes().len(), placa.flash_bytes, "{}", placa.id);
            assert_eq!(mcu.psram_bytes(), placa.psram_bytes);
            let info = mcu.info();
            assert_eq!(info.placa.id, placa.id);
            assert_eq!(info.chip, placa.chip.nome());
        }
        assert_eq!(Placa::buscar("DevKit_V1").unwrap().id, "devkit-v1");
        assert!(Placa::buscar("nao-existe").is_none());
        assert_eq!(Placa::padrao(Chip::Esp32).id, "devkit-v1");
        assert_eq!(Esp32::novo(Chip::Esp32).flash_bytes().len(), 4 << 20);
        assert_eq!(Esp32::novo(Chip::Esp32S3).flash_bytes().len(), 8 << 20);
        for chip in CHIPS {
            assert_eq!(Placa::padrao(chip).chip, chip);
        }
        assert_eq!(Esp32::novo(Chip::Esp32C3).flash_bytes().len(), 4 << 20);
        assert_eq!(Esp32::novo(Chip::Esp32C6).flash_bytes().len(), 8 << 20);
    }

    #[test]
    fn trait_e_usavel_como_objeto_e_reporta_erros() {
        let mut mcu: Box<dyn Microcontrolador> = Box::new(Esp32::novo(Chip::Esp32));
        assert_eq!(mcu.info().familia, "esp32");
        assert_eq!(mcu.uart_ler(0), Ok(Vec::new()));
        assert_eq!(
            mcu.uart_ler(1),
            Ok(Vec::new()),
            "a primeira leitura liga a captura"
        );
        assert_eq!(mcu.uart_ler(3), Err(Erro::PortaInexistente(3)));
        assert_eq!(mcu.uart_escrever(0, b"oi"), Ok(()));
        assert_eq!(mcu.uart_escrever(7, b"oi"), Err(Erro::PortaInexistente(7)));
        assert_eq!(
            mcu.pino_definir(PinoId(24), Nivel::Alto),
            Err(Erro::PinoInexistente(PinoId(24)))
        );
        assert_eq!(mcu.pino_ler(PinoId(1000)), None);
        assert!(mcu.pino_ler(PinoId(2)).is_some());
    }

    #[test]
    fn pinos_analogicos_so_nos_que_tem_adc() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        // GPIO34 (ADC1_CH6, só entrada) tem ADC; GPIO1 (TX) não.
        assert_eq!(mcu.analogico_definir(PinoId(34), 1650), Ok(()));
        assert_eq!(
            mcu.analogico_ler(PinoId(34)),
            Some(0),
            "nenhuma conversão ainda"
        );
        assert_eq!(
            mcu.analogico_definir(PinoId(1), 1650),
            Err(Erro::PinoInexistente(PinoId(1)))
        );
        assert_eq!(mcu.analogico_ler(PinoId(1)), None);
    }

    #[test]
    fn carregar_depois_de_rodar_e_recusado() {
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.carregar_firmware(&amostras::elf_blink(2, 100)).unwrap();
        mcu.executar_ate(Instante::de_ms(1));
        let e = mcu
            .carregar(Firmware::Arquivo(&amostras::elf_blink(2, 100)))
            .unwrap_err();
        assert!(matches!(e, Erro::Estado(_)), "{e:?}");
    }

    #[test]
    fn elf_com_flash_vira_imagem_no_ofset_do_app() {
        let (codigo, entrada) = amostras::programa_blink(2, 100);
        let elf = amostras::elf_minimo(
            entrada,
            &[
                (amostras::ENDERECO_BLINK, &codigo, codigo.len() as u32),
                (0x400D_0020, &[0x11; 64], 64),
            ],
        );
        let mut mcu = Esp32::novo(Chip::Esp32);
        assert_eq!(mcu.carregar_firmware(&elf), Ok(FormatoFirmware::Elf));
        let flash = mcu.flash_bytes();
        assert_eq!(flash[0x1000], 0xE9, "bootloader embutido");
        assert_eq!(&flash[0x8000..0x8002], &[0xAA, 0x50], "partições embutidas");
        assert_eq!(flash[0x10000], 0xE9, "app em 0x10000");
        assert_eq!(mcu.boot, Some(Boot::Rom));
    }

    #[test]
    fn elf_com_flash_preserva_bootloader_e_particoes_que_ja_existem() {
        let (codigo, entrada) = amostras::programa_blink(2, 100);
        let elf = amostras::elf_minimo(
            entrada,
            &[
                (amostras::ENDERECO_BLINK, &codigo, codigo.len() as u32),
                (0x400D_0020, &[0x11; 64], 64),
            ],
        );
        let mut mcu = Esp32::novo(Chip::Esp32);
        mcu.gravar_flash(0x1000, &[0xE9, 0x77, 0x77]).unwrap();
        mcu.gravar_flash(0x8000, &[0xAA, 0x50, 0x99]).unwrap();
        mcu.carregar_firmware(&elf).unwrap();
        assert_eq!(&mcu.flash_bytes()[0x1000..0x1003], &[0xE9, 0x77, 0x77]);
        assert_eq!(&mcu.flash_bytes()[0x8000..0x8003], &[0xAA, 0x50, 0x99]);
    }

    fn arquivo_temporario(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("emu-esp32-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn flash_persistente_guarda_o_firmware_e_o_que_o_chip_gravar() {
        let p = arquivo_temporario("persistente.bin");
        let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/hello-classico");
        let ler = |n: &str| std::fs::read(pasta.join(n)).unwrap();
        {
            let mut mcu = Esp32::novo(Chip::Esp32);
            assert!(!mcu.usar_flash_em_arquivo(&p).unwrap(), "arquivo novo");
            mcu.carregar_partes(
                &ler("bootloader.bin"),
                &ler("particoes.bin"),
                &ler("app.bin"),
            )
            .unwrap();
            assert!(mcu.salvar_flash().unwrap() > 0);
            assert_eq!(
                mcu.salvar_flash().unwrap(),
                0,
                "nada mudou desde o último salvar"
            );
            // O firmware gravou um byte na região de NVS (0x9000): simulado direto na flash.
            match &mut mcu.maquina {
                Maquina::Classico(m) => m.bus.flash[0x9000 + 7] = 0x5A,
                _ => unreachable!(),
            }
            assert_eq!(mcu.salvar_flash().unwrap(), 1, "só o setor do NVS");
        }
        let no_arquivo = std::fs::read(&p).unwrap();
        assert_eq!(
            no_arquivo.len(),
            4 << 20,
            "o arquivo tem o tamanho da flash"
        );
        assert_eq!(no_arquivo[0x9000 + 7], 0x5A);
        assert_eq!(&no_arquivo[0x10000..0x10000 + 4], &ler("app.bin")[..4]);
        // Reabrir: a flash volta como estava e o chip já sabe que dá boot pela ROM.
        let mut outro = Esp32::novo(Chip::Esp32);
        assert!(outro.usar_flash_em_arquivo(&p).unwrap());
        assert_eq!(outro.flash_bytes(), &no_arquivo[..]);
        assert_eq!(outro.boot, Some(Boot::Rom));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn flash_de_arquivo_maior_que_a_da_placa_e_recusada() {
        let p = arquivo_temporario("grande.bin");
        std::fs::write(&p, vec![0u8; (4 << 20) + 1]).unwrap();
        let mut mcu = Esp32::novo(Chip::Esp32);
        assert!(mcu.usar_flash_em_arquivo(&p).is_err());
        std::fs::remove_file(&p).unwrap();
    }
}
