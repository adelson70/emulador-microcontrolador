//! O trait que toda família de microcontrolador implementa.

use crate::{Erro, EventoPino, Firmware, FormatoFirmware, Instante, Nivel, PinoId};

/// Como uma chamada de execução terminou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Andou todo o tempo pedido; dá para continuar.
    Rodando,
    /// Parou e não continua (motivo em texto). Novas chamadas de execução não fazem nada.
    Parado(String),
}

/// A placa em que o chip está: o que muda entre uma placa e outra com o mesmo chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacaInfo {
    /// Identificador da linha de comando (`--placa devkit-v1`).
    pub id: &'static str,
    pub nome: &'static str,
    pub flash_bytes: usize,
    /// 0 quando a placa não tem PSRAM.
    pub psram_bytes: usize,
}

/// Descrição estática de um microcontrolador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InfoMcu {
    /// Família (`esp32`, `avr`, `rp2040`).
    pub familia: &'static str,
    /// Chip (`esp32`, `esp32s3`, `atmega328p`…).
    pub chip: &'static str,
    pub placa: PlacaInfo,
    /// Frequência do relógio de referência (ciclos por segundo).
    pub frequencia_hz: u64,
    pub nucleos: u8,
    /// Quantas UARTs o chip tem (portas `0..uarts`).
    pub uarts: u8,
}

/// Um microcontrolador emulado. Cada pasta em `mcus/` implementa isto.
///
/// O tempo é sempre o relógio emulado único (D13): [`executar_ate`](Self::executar_ate) avança
/// o chip até um [`Instante`], e todo evento sai datado nesse mesmo relógio. Nada aqui espera
/// pelo relógio do PC; o ritmo (tempo real ou o mais rápido possível) é de quem chama.
///
/// O trait é compatível com objeto (`Box<dyn Microcontrolador>`).
pub trait Microcontrolador {
    fn info(&self) -> InfoMcu;

    /// Grava o firmware (na flash ou na RAM, conforme o formato) e escolhe o boot. Só vale antes
    /// do primeiro `executar_ate`; depois use [`reset`](Self::reset) ou crie outro chip.
    fn carregar(&mut self, firmware: Firmware<'_>) -> Result<FormatoFirmware, Erro>;

    /// Aperta o botão de reset: o chip volta ao início do boot, com a mesma flash. O relógio
    /// emulado **não** volta a zero. A saída de UART ainda não lida é descartada.
    fn reset(&mut self);

    /// O instante em que o chip está.
    fn agora(&self) -> Instante;

    /// Avança o chip até `ate` (pode passar de uns poucos ciclos, pelo tamanho da instrução).
    /// Com `ate` no passado, não faz nada.
    fn executar_ate(&mut self, ate: Instante) -> Estado;

    /// Bytes que o firmware escreveu na UART `porta` desde a última chamada.
    fn uart_ler(&mut self, porta: u8) -> Result<Vec<u8>, Erro>;

    /// Bytes do PC para a UART `porta` do chip (o que se digita no monitor serial).
    fn uart_escrever(&mut self, porta: u8, dados: &[u8]) -> Result<(), Erro>;

    /// Nível de um pino: o que o chip põe nele, se for saída; senão, o que chega de fora.
    /// `None` para um pino que o chip não tem.
    fn pino_ler(&self, pino: PinoId) -> Option<Nivel>;

    /// Põe um nível de fora no pino (botão, sensor). Vale até [`pino_soltar`](Self::pino_soltar).
    fn pino_definir(&mut self, pino: PinoId, nivel: Nivel) -> Result<(), Erro>;

    /// Solta o pino: os pull-up/pull-down do chip voltam a decidir o nível.
    fn pino_soltar(&mut self, pino: PinoId) -> Result<(), Erro>;

    /// Liga ou desliga o registro de eventos de pino. Desligado, não há custo nem memória.
    fn observar_pinos(&mut self, ligado: bool);

    /// Eventos de pino (saídas do firmware e níveis aplicados de fora) desde a última chamada,
    /// em ordem de tempo. Vazio se `observar_pinos(true)` não foi chamado.
    fn eventos_pino(&mut self) -> Vec<EventoPino>;

    /// Aplica uma tensão (em milivolts) num pino com ADC. Vale até a próxima chamada.
    fn analogico_definir(&mut self, pino: PinoId, milivolts: u32) -> Result<(), Erro>;

    /// Contagem da última conversão do ADC no pino; `None` se o pino não tem ADC.
    fn analogico_ler(&self, pino: PinoId) -> Option<u16>;

    /// Grava no arquivo o que mudou na flash (flash persistente). Sem arquivo, não faz nada.
    fn persistir(&mut self) -> Result<(), Erro> {
        Ok(())
    }
}
