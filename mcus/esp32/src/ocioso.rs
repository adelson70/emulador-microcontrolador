//! Salto do tempo ocioso no ESP32 clássico (docs/13, seção 6, item 1).
//!
//! O esp32sim já pula o tempo em que os dois núcleos dormem em `WAITI`, mas no clássico anda no
//! máximo 512 ciclos por passo (`IDLE_CHUNK`). Cinco segundos ociosos a 240 MHz viram 2,3 milhões
//! de passos, cada um com o `tick` de todos os periféricos: eram os 3,35% de um núcleo do
//! cenário `esp32_ocioso` (docs/desempenho/medicoes-2026-12-03.md).
//!
//! Aqui, entre as chamadas a `Machine::run`, o mesmo salto é feito de uma vez, até a fronteira
//! que o esp32sim já usa: o próximo evento dos periféricos com prazo (`SocBus::next_deadline`:
//! timers, LACT, LEDC, RMT, entrada pendente da UART) ou o próximo `CCOMPARE` de um núcleo. A
//! ordem é a do laço do esp32sim (núcleos `idle_advance`, depois `tick` do barramento, depois as
//! linhas de interrupção), só que sem o teto de 512 ciclos.
//!
//! Só salta quando nada fora dessas fronteiras anda sozinho com o tempo. Senão deixa o esp32sim
//! seguir em passos de 512, como antes:
//!
//! - Wi-Fi, I2S ou MCPWM com relógio ligado (o esp32sim os consulta a cada passo, sem prazo);
//! - transação I2C em andamento;
//! - watchdog do RTC ou sono profundo armados;
//! - placa com pinos ativos, BLE, observadores, roteiro, página web, tempo real ou modelo de custo.
//!
//! O patch para o esp32sim (`docs/desempenho/patches/`) faz o mesmo lá dentro. Quando ele entrar
//! e o commit fixado subir, este módulo sai.

use emu_core::{Bus, Core};
use esp_periph::Device;
use esp_soc::{CoreState, Soc, SocBus, Stop};

/// Passos de agendamento por chamada a `Machine::run` no clássico. Limita o tempo que o esp32sim
/// passa em passos ociosos de 512 ciclos antes de devolver o controle (no máximo 128 deles) e
/// dilui o custo fixo de cada chamada em ~65 mil instruções.
pub(crate) const PASSOS_CLASSICO: u64 = 1 << 12;
/// O esp32sim anda até isso num passo só; saltar menos não ganha nada.
const PASSO_DO_ESP32SIM: u64 = 512;
/// Maior salto de uma vez: o mesmo teto do `idle_budget` do esp32sim (cabe no `u32` de `tick`).
const SALTO_MAX: u64 = u32::MAX as u64 >> 1;

// Registradores do DPORT (IDF v5.5.4 soc/esp32/register/soc/dport_reg.h), lidos da cópia que o
// esp32sim guarda, como ele mesmo faz em `Peripherals::write`.
const PERIP_CLK_EN: u32 = 0xc0;
const PERIP_RST_EN: u32 = 0xc4;
const WIFI_CLK_EN: u32 = 0xcc;
const CORE_RST_EN: u32 = 0xd0;
/// I2S0 (4), I2S1 (21), PWM0 (17) e PWM1 (20) em PERIP_CLK_EN/PERIP_RST_EN.
const SEM_PRAZO_CLK: u32 = 1 << 4 | 1 << 21 | 1 << 17 | 1 << 20;
/// `DPORT_WIFI_CLK_WIFI_EN` (bits 1, 2 e 10), como o esp32sim liga o MAC do Wi-Fi.
const WIFI_CLK_WIFI_EN: u32 = 0x406;
/// RTC_CNTL: `WDTCONFIG0` (bit 31 = ligado) e `STATE0` (bit 31 = `SLEEP_EN`).
const RTC_WDTCONFIG0: u32 = 0x8c;
const RTC_STATE0: u32 = 0x18;

/// Anda o tempo ocioso do clássico até `alvo` (ciclos do barramento) em saltos longos, enquanto
/// os dois núcleos dormirem. Volta quando um núcleo acorda, quando chega ao `alvo` ou quando algo
/// impede o salto. `Some(parada)` = o esp32sim parou durante a sincronização (ver abaixo).
pub(crate) fn saltar_classico(m: &mut esp32::Machine, alvo: u64, saltos: &mut u64) -> Option<Stop> {
    if !maquina_simples(m) {
        return None;
    }
    loop {
        let agora = m.bus.cycles();
        if agora >= alvo || !nucleos_dormindo(m) || algo_sem_prazo(&m.bus) {
            return None;
        }
        // Um ciclo pelo próprio esp32sim antes do salto: ele aplica o que mudou no estado dos
        // núcleos (o núcleo 1 solto do reset é zerado no topo do laço dele, num campo privado).
        m.max_cycles = agora + 1;
        match m.run(1) {
            Stop::Halted | Stop::MaxInsns => {}
            outra => return Some(outra),
        }
        let agora = m.bus.cycles();
        if agora >= alvo || !nucleos_dormindo(m) {
            return None;
        }
        let ligado = nucleos_ligados(m);
        let mut salto = m.bus.cpu_cycles_for_bus(alvo - agora).min(SALTO_MAX);
        if let Some(prazo) = m.bus.next_deadline() {
            salto = salto.min(prazo.max(1));
        }
        for (nucleo, &on) in m.cores.iter().zip(&ligado) {
            if let Some(acorda) = nucleo.cycles_until_wake().filter(|_| on) {
                salto = salto.min(acorda.max(1));
            }
        }
        if salto <= PASSO_DO_ESP32SIM {
            return None;
        }
        // A mesma sequência do passo ocioso do esp32sim (`run_unmodeled` + `after_round`).
        for (nucleo, &on) in m.cores.iter_mut().zip(&ligado) {
            if on {
                nucleo.idle_advance(salto as u32);
            }
        }
        *saltos += 1;
        let mudou = m.bus.tick(salto as u32) != 0;
        if *m.bus.irq_dirty() || mudou {
            m.sync_irq();
        }
        if m.bus.sw_reset() {
            // O próximo `run` devolve `SwReset` logo no topo, como faria depois do passo dele.
            return None;
        }
    }
}

/// Nada no `Machine` que o laço do esp32sim consulte a cada passo e que o salto pularia.
fn maquina_simples(m: &esp32::Machine) -> bool {
    m.observers.is_empty()
        && m.web.is_none()
        && !m.rt.enabled
        && m.script.pos >= m.script.events.len()
        && !m.has_timing_model()
        && !m.bus.board.uses_gpio_waveform()
}

/// Quais núcleos o esp32sim agenda: o 0 sempre; o 1 só quando o DPORT o deixa rodar.
fn nucleos_ligados(m: &esp32::Machine) -> [bool; 2] {
    [
        true,
        esp32::Esp32::core_state(&m.bus, 1) == CoreState::Running,
    ]
}

/// Todos os núcleos agendados dormem em `WAITI` sem interrupção pendente.
fn nucleos_dormindo(m: &esp32::Machine) -> bool {
    let ligado = nucleos_ligados(m);
    m.cores
        .iter()
        .zip(&ligado)
        .all(|(nucleo, &on)| !on || (nucleo.waiting() && !nucleo.irq_pending()))
}

/// Algum periférico anda sozinho com o tempo sem dizer quando vai interromper: aí o salto longo
/// poderia entregar a interrupção atrasada, e o esp32sim segue em passos de 512.
fn algo_sem_prazo(b: &esp32::bus::SocBus) -> bool {
    let p = &b.periph;
    let dport = &p.dport.ram;
    let relogio = dport.read(PERIP_CLK_EN) & !dport.read(PERIP_RST_EN);
    let wifi = dport.read(WIFI_CLK_EN) & WIFI_CLK_WIFI_EN == WIFI_CLK_WIFI_EN
        && dport.read(CORE_RST_EN) & (1 << 2) == 0;
    let i2c = p.i2c.iter().any(|i| Device::next_deadline(i).is_some());
    let rtc = &p.rtc.0.ram;
    let rtc_ativo =
        rtc.read(RTC_WDTCONFIG0) & (1 << 31) != 0 || rtc.read(RTC_STATE0) & (1 << 31) != 0;
    let placa = b.board.uses_gpio_edges() || b.board.uses_uart_pins();
    relogio & SEM_PRAZO_CLK != 0 || wifi || i2c || rtc_ativo || placa || !b.ble.hooks.is_empty()
}
