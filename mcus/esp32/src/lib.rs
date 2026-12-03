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

pub mod firmware;
pub mod rom;

use esp_soc::{Machine, Soc, SocBus, Stop};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

pub use firmware::FormatoFirmware;

/// MAC de fábrica usado quando ninguém escolhe outro (localmente administrado).
pub const MAC_PADRAO: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];
/// Frequência de referência do relógio emulado (ciclos por segundo) nos dois chips.
pub const CICLOS_POR_SEGUNDO: u64 = 240_000_000;
/// Tamanho da flash do ESP32 clássico (DevKit V1 / WROOM-32).
const FLASH_CLASSICO: usize = 4 << 20;
/// Quanto tempo emulado cada fatia de `rodar_*` anda antes de recolher a serial.
const FATIA_CICLOS: u64 = CICLOS_POR_SEGUNDO / 100;

/// Chips suportados nesta fase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chip {
    /// ESP32 clássico (2× Xtensa LX6). No esp32sim: "early".
    Esp32,
    /// ESP32-S3 (2× Xtensa LX7). No esp32sim: "mature".
    Esp32S3,
}

impl Chip {
    /// Nome curto, como na linha de comando.
    pub fn nome(self) -> &'static str {
        match self {
            Chip::Esp32 => "esp32",
            Chip::Esp32S3 => "esp32s3",
        }
    }

    /// Arquivo da ROM de máscara no pacote `esp-rom-elfs`.
    pub fn arquivo_rom(self) -> &'static str {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::ROM_ELF,
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::ROM_ELF,
        }
    }

    /// Onde o bootloader fica na flash (0x1000 no clássico, 0 no S3).
    pub fn deslocamento_bootloader(self) -> usize {
        match self {
            Chip::Esp32 => <esp32::Esp32 as Soc>::BOOTLOADER_OFFSET,
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::BOOTLOADER_OFFSET,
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
            _ => Err(format!("chip desconhecido: {s} (use esp32 ou esp32s3)")),
        }
    }
}

/// Como uma chamada `rodar_*` terminou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Andou todo o tempo pedido; dá para continuar.
    Rodando,
    /// Parou e não continua (motivo em texto). Novas chamadas `rodar_*` não fazem nada.
    Parado(String),
}

/// Como o chip vai dar boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boot {
    /// Vetor de reset da ROM → bootloader → app, como no silício.
    Rom,
    /// Direto no app em 0x10000 (só ESP32-S3; o esp32sim não tem isso no clássico).
    App,
}

enum Maquina {
    Classico(Box<esp32::Machine>),
    S3(Box<esp32s3::Machine>),
}

/// Chama `$corpo` com `$m: &mut Machine<S>` do chip certo.
macro_rules! com_maquina {
    ($maq:expr, $m:ident => $corpo:expr) => {
        match $maq {
            Maquina::Classico($m) => $corpo,
            Maquina::S3($m) => $corpo,
        }
    };
}

/// Um ESP32 emulado: ROM, flash, CPU, UART e GPIO.
pub struct Esp32 {
    chip: Chip,
    maquina: Maquina,
    rom_carregada: bool,
    boot: Option<Boot>,
    iniciado: bool,
    parado: Option<String>,
    uart0: Vec<u8>,
    reinicios: u64,
}

impl Esp32 {
    /// Chip novo, sem placa (módulo puro), flash apagada e sem ROM.
    pub fn novo(chip: Chip) -> Self {
        Self::com_mac(chip, MAC_PADRAO)
    }

    /// Como `novo`, com o MAC que os eFuses vão informar.
    pub fn com_mac(chip: Chip, mac: [u8; 6]) -> Self {
        let mut maquina = match chip {
            Chip::Esp32 => {
                let mut m = esp32::machine(mac, FLASH_CLASSICO);
                // Como o `--chip esp32` do esp32sim: o JEDEC da flash segue o tamanho, e a
                // placa é o módulo puro (esp32dev).
                m.bus.set_flash_size(FLASH_CLASSICO);
                if let Some(placa) = esp32::board::make_board("esp32dev") {
                    m.bus.board = placa;
                }
                m.bus.attach_board_devices();
                Maquina::Classico(Box::new(m))
            }
            // Módulo puro, 8 MB de flash e 2 MB de PSRAM (padrão do esp32sim).
            Chip::Esp32S3 => Maquina::S3(Box::new(esp32s3::machine(mac))),
        };
        // A serial vai só para o nosso buffer, nunca direto para o stdout.
        com_maquina!(&mut maquina, m => m.console.capture = true);
        Esp32 {
            chip,
            maquina,
            rom_carregada: false,
            boot: None,
            iniciado: false,
            parado: None,
            uart0: Vec::new(),
            reinicios: 0,
        }
    }

    pub fn chip(&self) -> Chip {
        self.chip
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
            FormatoFirmware::ImagemFlash => {
                self.gravar_flash(0, dados)?;
                self.boot = Some(Boot::Rom);
            }
            FormatoFirmware::App => {
                if self.chip == Chip::Esp32 {
                    return Err(
                        "o ESP32 clássico só dá boot pela ROM: passe a imagem inteira \
                                da flash (esptool merge_bin) ou o bootloader e as partições \
                                junto do app"
                            .into(),
                    );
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
        let checar = |d: &[u8]| match self.chip {
            Chip::Esp32 => <esp32::Esp32 as Soc>::check_image(d),
            Chip::Esp32S3 => <esp32s3::S3 as Soc>::check_image(d),
        };
        checar(bootloader).map_err(|e| format!("bootloader: {e}"))?;
        checar(app).map_err(|e| format!("app: {e}"))?;
        self.gravar_flash(self.chip.deslocamento_bootloader(), bootloader)?;
        self.gravar_flash(firmware::DESLOCAMENTO_PARTICOES, particoes)?;
        self.gravar_flash(firmware::DESLOCAMENTO_APP, app)?;
        self.boot = Some(Boot::Rom);
        Ok(())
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
        match self.boot {
            None => Err("nenhum firmware carregado".into()),
            Some(Boot::Rom) if !self.rom_carregada => Err(format!(
                "falta a ROM de máscara ({}) para dar boot pela ROM",
                self.chip.arquivo_rom()
            )),
            Some(Boot::Rom) => {
                com_maquina!(&mut self.maquina, m => m.boot_rom());
                Ok(())
            }
            Some(Boot::App) => {
                com_maquina!(&mut self.maquina, m => m.boot_app(firmware::DESLOCAMENTO_APP))?;
                Ok(())
            }
        }
    }

    /// Anda `ciclos` do relógio emulado (240 MHz de referência). Reinícios pedidos pelo firmware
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
        let resultado = com_maquina!(&mut self.maquina, m => {
            rodar(m, ciclos, pela_rom, &mut self.uart0, &mut self.reinicios)
        });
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
        let ciclos = duracao.as_nanos() * u128::from(CICLOS_POR_SEGUNDO) / 1_000_000_000;
        self.rodar_ciclos(u64::try_from(ciclos).unwrap_or(u64::MAX))
    }

    /// Tempo emulado desde o boot (inclui reinícios).
    pub fn tempo_emulado(&self) -> Duration {
        let ciclos = com_maquina!(&self.maquina, m => m.bus.cycles());
        Duration::from_nanos(
            u64::try_from(u128::from(ciclos) * 1_000_000_000 / u128::from(CICLOS_POR_SEGUNDO))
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

    /// Bytes que o firmware escreveu na UART0 desde a última chamada.
    pub fn uart_saida(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.uart0)
    }

    /// Bytes do PC para a UART0 do chip (o que se digita no monitor serial).
    pub fn uart_escrever(&mut self, dados: &[u8]) {
        com_maquina!(&mut self.maquina, m => m.bus.uart_input(0, dados));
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

/// Anda até `ciclos` à frente, em fatias, recolhendo a UART0 a cada fatia.
fn rodar<S: Soc>(
    m: &mut Machine<S>,
    ciclos: u64,
    pela_rom: bool,
    uart0: &mut Vec<u8>,
    reinicios: &mut u64,
) -> Result<(), String> {
    let alvo = m.bus.cycles().saturating_add(ciclos);
    loop {
        let agora = m.bus.cycles();
        if agora >= alvo {
            return Ok(());
        }
        m.max_cycles = alvo.min(agora.saturating_add(FATIA_CICLOS));
        let parada = m.run(u64::MAX);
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
}
