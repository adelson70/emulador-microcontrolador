//! Cenários fixos de desempenho (docs/13, seção 5 e 6.12).
//!
//! Cada cenário devolve um [`Resultado`] com a métrica-chave (a que o CI compara com a linha de
//! base) e as demais métricas para a doc. Os de ESP32 repetem `repeticoes` vezes e ficam com a
//! melhor rodada (menor ruído de outros processos na máquina).

use crate::firmware_laco::bootloader_laco;
use crate::memoria;
use crate::relatorio::{Resultado, Sentido};
use laboratorio::{aplicar, Alvo, Comando, Laboratorio};
use mcu_esp32::{rom, Chip, Esp32, Estado};
use serde_json::json;
use std::sync::Barrier;
use std::time::{Duration, Instant};

// hello_world do ESP-IDF 5.5.4 (o mesmo dos testes de ouro; licença em
// mcus/esp32/testes/hello-classico/NOTICE.txt).
const BOOTLOADER: &[u8] = include_bytes!("../../mcus/esp32/testes/hello-classico/bootloader.bin");
const PARTICOES: &[u8] = include_bytes!("../../mcus/esp32/testes/hello-classico/particoes.bin");
const APP: &[u8] = include_bytes!("../../mcus/esp32/testes/hello-classico/app.bin");

/// Nomes dos cenários, na ordem em que rodam.
pub const TODOS: &[&str] = &[
    "esp32_boot",
    "esp32_ocioso",
    "esp32_iot",
    "esp32_100pct",
    "esp32_paralelo",
    "esp32_memoria",
    "lab_1000_comandos",
    "lab_dhcp_100",
];

/// Quanto tempo emulado cada cenário anda.
const BOOT_ATE_APP: Duration = Duration::from_secs(3);
const JANELA_OCIOSO: Duration = Duration::from_secs(5);
const JANELA_IOT: Duration = Duration::from_secs(25);
const JANELA_PARALELO: Duration = Duration::from_secs(12);
const JANELA_100: Duration = Duration::from_secs(2);
/// Os cenários do laboratório levam milissegundos: muitas rodadas, fica a menor.
const RODADAS_LAB: usize = 21;

#[derive(Clone, Debug)]
pub struct Opcoes {
    /// Rodadas de cada cenário de ESP32 (fica a melhor). Os do laboratório rodam 21× sempre (levam milissegundos).
    pub repeticoes: usize,
    /// Só estes cenários (vazio = todos).
    pub so: Vec<String>,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
            repeticoes: 3,
            so: Vec::new(),
        }
    }
}

/// Roda os cenários pedidos. `aviso` recebe o nome de cada um antes de começar.
pub fn rodar(op: &Opcoes, aviso: &mut dyn FnMut(&str)) -> Vec<Resultado> {
    let rom = carregar_rom();
    let mut saida = Vec::new();
    for nome in TODOS {
        if !op.so.is_empty() && !op.so.iter().any(|s| s == nome) {
            continue;
        }
        aviso(nome);
        let n = op.repeticoes.max(1);
        let r = match (*nome, &rom) {
            ("lab_1000_comandos", _) => melhor_de(RODADAS_LAB, lab_1000_comandos),
            ("lab_dhcp_100", _) => melhor_de(RODADAS_LAB, lab_dhcp_100),
            (_, Err(motivo)) => Ok(Resultado::pulado(nome, motivo.clone())),
            ("esp32_boot", Ok(r)) => melhor_de(n, || esp32_boot(r)),
            ("esp32_ocioso", Ok(r)) => melhor_de(n, || esp32_ocioso(r)),
            ("esp32_iot", Ok(r)) => melhor_de(n, || esp32_iot(r)),
            ("esp32_100pct", Ok(r)) => melhor_de(n, || esp32_100pct(r)),
            ("esp32_paralelo", Ok(r)) => melhor_de(n.min(2), || esp32_paralelo(r)),
            ("esp32_memoria", Ok(r)) => esp32_memoria(r),
            _ => unreachable!("cenário sem implementação: {nome}"),
        };
        saida.push(r.unwrap_or_else(|e| Resultado::pulado(nome, format!("falhou: {e}"))));
    }
    saida
}

fn carregar_rom() -> Result<Vec<u8>, String> {
    let caminho = rom::localizar(Chip::Esp32).ok_or_else(|| {
        "ROM do ESP32 não encontrada (defina EMULADOR_ROM_DIR ou rode `emulador-mcu rodar` uma vez)"
            .to_string()
    })?;
    rom::ler_verificada(Chip::Esp32, &caminho)
}

/// Repete `n` vezes e fica com a melhor pela métrica-chave.
fn melhor_de(
    n: usize,
    mut f: impl FnMut() -> Result<Resultado, String>,
) -> Result<Resultado, String> {
    let mut melhor: Option<Resultado> = None;
    for _ in 0..n {
        let r = f()?;
        let melhor_agora = match (&melhor, r.valor_chave()) {
            (None, _) => true,
            (Some(m), Some(v)) => match r.sentido {
                Sentido::MaiorMelhor => v > m.valor_chave().unwrap_or(f64::MIN),
                Sentido::MenorMelhor => v < m.valor_chave().unwrap_or(f64::MAX),
            },
            _ => false,
        };
        if melhor_agora {
            melhor = Some(r);
        }
    }
    melhor.ok_or_else(|| "nenhuma rodada".into())
}

// ---------------------------------------------------------------------------------------------
// ESP32
// ---------------------------------------------------------------------------------------------

/// `EMULADOR_SEM_SALTO_OCIOSO=1` desliga o salto longo do tempo ocioso do nosso lado
/// (`Esp32::usar_salto_ocioso`): serve para medir o esp32sim sozinho, com ou sem o patch de
/// `docs/desempenho/patches/`.
fn chip_com(rom: &[u8], bootloader: &[u8]) -> Result<Esp32, String> {
    let mut mcu = Esp32::novo(Chip::Esp32);
    if std::env::var_os("EMULADOR_SEM_SALTO_OCIOSO").is_some() {
        mcu.usar_salto_ocioso(false);
    }
    mcu.carregar_rom(rom)?;
    mcu.carregar_partes(bootloader, PARTICOES, APP)?;
    Ok(mcu)
}

fn chip_hello(rom: &[u8]) -> Result<Esp32, String> {
    chip_com(rom, BOOTLOADER)
}

fn rodando(estado: Estado) -> Result<(), String> {
    match estado {
        Estado::Rodando => Ok(()),
        Estado::Parado(m) => Err(format!("o emulador parou: {m}")),
    }
}

/// Anda `janela` e devolve (tempo real gasto, tempo emulado andado, instruções).
fn medir_janela(mcu: &mut Esp32, janela: Duration) -> Result<(Duration, Duration, u64), String> {
    let (t0, i0) = (mcu.tempo_emulado(), mcu.instrucoes());
    let inicio = Instant::now();
    rodando(mcu.rodar_por(janela))?;
    let parede = inicio.elapsed();
    Ok((parede, mcu.tempo_emulado() - t0, mcu.instrucoes() - i0))
}

fn metricas_de_tempo(nome: &str, parede: Duration, emulado: Duration, instr: u64) -> Resultado {
    let p = parede.as_secs_f64().max(1e-9);
    let e = emulado.as_secs_f64();
    Resultado::novo(nome, "fator_tempo_real", Sentido::MaiorMelhor)
        .com("fator_tempo_real", e / p)
        .com("cpu_percent_nucleo", p / e.max(1e-9) * 100.0)
        .com("tempo_emulado_s", e)
        .com("tempo_parede_ms", p * 1000.0)
        .com("instrucoes", instr as f64)
        .com("mips", instr as f64 / p / 1e6)
}

/// Abrir o projeto e dar boot (meta: < 1 s até o primeiro byte na serial). Mede do `novo` até o
/// primeiro byte da UART (banner da ROM) e até o `Hello world!` do app.
fn esp32_boot(rom: &[u8]) -> Result<Resultado, String> {
    let inicio = Instant::now();
    let mut mcu = chip_hello(rom)?;
    let abrir = inicio.elapsed();
    let mut saida = Vec::new();
    let mut primeiro_byte = None;
    while mcu.tempo_emulado() < Duration::from_secs(5) {
        rodando(mcu.rodar_por(Duration::from_millis(1)))?;
        saida.extend(mcu.uart_saida());
        if primeiro_byte.is_none() && !saida.is_empty() {
            primeiro_byte = Some(inicio.elapsed());
        }
        if String::from_utf8_lossy(&saida).contains("Hello world!") {
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            return Ok(
                Resultado::novo("esp32_boot", "ate_app_ms", Sentido::MenorMelhor)
                    .com("ate_app_ms", ms(inicio.elapsed()))
                    .com(
                        "ate_primeiro_byte_ms",
                        ms(primeiro_byte.unwrap_or_default()),
                    )
                    .com("abrir_ms", ms(abrir))
                    .com("tempo_emulado_ms", ms(mcu.tempo_emulado())),
            );
        }
    }
    Err("o app não chegou ao `Hello world!` em 5 s emulados".into())
}

/// ESP32 ocioso: depois do boot, o app só espera (FreeRTOS em `vTaskDelay`, contagem do hello).
fn esp32_ocioso(rom: &[u8]) -> Result<Resultado, String> {
    let mut mcu = chip_hello(rom)?;
    rodando(mcu.rodar_por(BOOT_ATE_APP))?;
    let saltos = mcu.saltos_ociosos();
    let (p, e, i) = medir_janela(&mut mcu, JANELA_OCIOSO)?;
    Ok(metricas_de_tempo("esp32_ocioso", p, e, i)
        .com("saltos_ociosos", (mcu.saltos_ociosos() - saltos) as f64))
}

/// ESP32 IoT: o hello em laço (boot, mensagens, contagem de 10 s, reinício) por 25 s emulados,
/// ou seja, dois ciclos completos (cada um com boot, mensagens, contagem de 10 s e reinício). Não há Wi-Fi/MQTT no esp32sim ainda (docs/13).
fn esp32_iot(rom: &[u8]) -> Result<Resultado, String> {
    let mut mcu = chip_hello(rom)?;
    let (p, e, i) = medir_janela(&mut mcu, JANELA_IOT)?;
    Ok(metricas_de_tempo("esp32_iot", p, e, i).com("reinicios", mcu.reinicios() as f64))
}

/// 100% de CPU: bootloader sintético que roda um laço sem espera (ver `firmware_laco`).
fn esp32_100pct(rom: &[u8]) -> Result<Resultado, String> {
    let mut mcu = chip_com(rom, &bootloader_laco())?;
    let (p, e, i) = medir_janela(&mut mcu, JANELA_100)?;
    if mcu.reinicios() != 0 {
        return Err(format!(
            "o laço reiniciou {} vez(es): o chip não ficou preso nele",
            mcu.reinicios()
        ));
    }
    Ok(metricas_de_tempo("esp32_100pct", p, e, i))
}

/// Varios ESP32 em threads do mesmo processo (L24): `n` chips rodando o hello por
/// `JANELA_PARALELO`. Cada thread cria o seu chip; o relógio só começa quando todos estão prontos.
fn rodar_em_paralelo(rom: &[u8], n: usize) -> Result<(f64, f64), String> {
    let barreira = Barrier::new(n);
    let resultados: Vec<Result<(Duration, Duration), String>> = std::thread::scope(|s| {
        let tarefas: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut mcu = chip_hello(rom)?;
                    barreira.wait();
                    let (p, e, _) = medir_janela(&mut mcu, JANELA_PARALELO)?;
                    Ok((p, e))
                })
            })
            .collect();
        tarefas
            .into_iter()
            .map(|t| {
                t.join()
                    .unwrap_or_else(|_| Err("a thread entrou em pânico".into()))
            })
            .collect()
    });
    let mut pior_parede = Duration::ZERO;
    let mut emulado_total = 0.0;
    for r in resultados {
        let (p, e) = r?;
        pior_parede = pior_parede.max(p);
        emulado_total += e.as_secs_f64();
    }
    let p = pior_parede.as_secs_f64();
    Ok((emulado_total / p, emulado_total / n as f64 / p))
}

fn esp32_paralelo(rom: &[u8]) -> Result<Resultado, String> {
    let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get());
    let n = nucleos.min(4);
    let (_, sozinho) = rodar_em_paralelo(rom, 1)?;
    let (total, por_chip) = rodar_em_paralelo(rom, n)?;
    Ok(
        Resultado::novo("esp32_paralelo", "fator_total", Sentido::MaiorMelhor)
            .com("chips", n as f64)
            .com("fator_total", total)
            .com("fator_por_chip", por_chip)
            .com("fator_um_chip", sozinho)
            .com("eficiencia_pct", por_chip / sozinho * 100.0)
            .informativo(),
    )
}

/// Memória residente por ESP32 no mesmo processo (meta: ≤ 30 MB sem PSRAM; L22/L24).
fn esp32_memoria(rom: &[u8]) -> Result<Resultado, String> {
    const EXTRAS: usize = 8;
    let Some(base) = memoria::residente() else {
        return Ok(Resultado::pulado(
            "esp32_memoria",
            "memória residente não disponível nesta plataforma",
        ));
    };
    let mut chips = Vec::new();
    let mut primeiro = chip_hello(rom)?;
    rodando(primeiro.rodar_por(Duration::from_secs(1)))?;
    chips.push(primeiro);
    let com_um = memoria::residente().unwrap_or(base);
    for _ in 0..EXTRAS {
        let mut c = chip_hello(rom)?;
        rodando(c.rodar_por(Duration::from_secs(1)))?;
        chips.push(c);
    }
    let com_todos = memoria::residente().unwrap_or(com_um);
    let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
    let por_chip = mb(com_todos.saturating_sub(com_um)) / EXTRAS as f64;
    Ok(
        Resultado::novo("esp32_memoria", "mb_por_chip", Sentido::MenorMelhor)
            .com("mb_por_chip", por_chip)
            .com("mb_primeiro_chip", mb(com_um.saturating_sub(base)))
            .com("mb_processo_com_todos", mb(com_todos))
            .com("chips", chips.len() as f64),
    )
}

// ---------------------------------------------------------------------------------------------
// Laboratório
// ---------------------------------------------------------------------------------------------

fn cmd(v: serde_json::Value) -> Comando {
    serde_json::from_value(v).expect("comando de benchmark válido")
}

fn id_do_alvo(r: &laboratorio::Resposta) -> Result<String, String> {
    match r.foco.as_ref().map(|f| &f.alvo) {
        Some(
            Alvo::Dispositivo { id } | Alvo::Peca { id } | Alvo::Fio { id } | Alvo::Link { id },
        ) => Ok(id.clone()),
        _ => Err("comando sem alvo na resposta".into()),
    }
}

/// 1000 comandos (como a interface ou o agente mandariam) sobre um laboratório de 20 ESP32 e um
/// roteador: LED novo, fio, mover, tirar o fio, tirar o LED — 200 voltas de 5 comandos.
fn lab_1000_comandos() -> Result<Resultado, String> {
    let mut lab = Laboratorio::novo("bench");
    aplicar(
        &mut lab,
        cmd(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"})),
    )?;
    for i in 1..=20 {
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"})),
        )?;
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":format!("esp32-{i}"),"b":"roteador-1"})),
        )?;
    }
    let inicio = Instant::now();
    let mut comandos = 0u32;
    for volta in 0..200 {
        let disp = format!("esp32-{}", volta % 20 + 1);
        let led = aplicar(
            &mut lab,
            cmd(json!({"acao":"peca_adicionar","dispositivo":disp,"tipo":"led"})),
        )?;
        let led = id_do_alvo(&led)?;
        let fio = aplicar(
            &mut lab,
            cmd(
                json!({"acao":"fio_ligar","dispositivo":disp,"de":"placa:D2","para":format!("{led}:A")}),
            ),
        )?;
        let fio = id_do_alvo(&fio)?;
        aplicar(
            &mut lab,
            cmd(json!({"acao":"peca_editar","id":led,"x":10.0 + volta as f64,"y":20.0})),
        )?;
        aplicar(&mut lab, cmd(json!({"acao":"fio_remover","id":fio})))?;
        aplicar(&mut lab, cmd(json!({"acao":"peca_remover","id":led})))?;
        comandos += 5;
    }
    let total = inicio.elapsed();
    debug_assert_eq!(comandos, 1000);
    if !lab.pecas.is_empty() || !lab.fios.is_empty() {
        return Err("sobraram peças ou fios: a volta de comandos não fechou".into());
    }
    let ms = total.as_secs_f64() * 1000.0;
    Ok(
        Resultado::novo("lab_1000_comandos", "tempo_ms", Sentido::MenorMelhor)
            .com("tempo_ms", ms)
            .com("us_por_comando", ms * 1000.0 / f64::from(comandos))
            .com("comandos", f64::from(comandos)),
    )
}

/// DHCP com 100 dispositivos: 1 roteador, 100 ESP32 adicionados e ligados (201 comandos, cada um
/// recalcula as sub-redes); no fim, confere que os 100 IPs são diferentes.
fn lab_dhcp_100() -> Result<Resultado, String> {
    let mut lab = Laboratorio::novo("bench");
    let inicio = Instant::now();
    aplicar(
        &mut lab,
        cmd(json!({"acao":"dispositivo_adicionar","tipo":"roteador-wifi"})),
    )?;
    for i in 1..=100 {
        aplicar(
            &mut lab,
            cmd(json!({"acao":"dispositivo_adicionar","tipo":"esp32-devkit-v1"})),
        )?;
        aplicar(
            &mut lab,
            cmd(json!({"acao":"rede_conectar","a":format!("esp32-{i}"),"b":"roteador-1"})),
        )?;
    }
    let total = inicio.elapsed();
    let mut ips: Vec<_> = lab
        .dispositivos
        .iter()
        .filter(|d| d.tipo.starts_with("esp32"))
        .filter_map(|d| d.rede.ip.clone())
        .collect();
    if ips.len() != 100 {
        return Err(format!(
            "só {} dos 100 dispositivos receberam IP",
            ips.len()
        ));
    }
    ips.sort();
    ips.dedup();
    if ips.len() != 100 {
        return Err("há IPs repetidos".into());
    }
    // Custo de mandar o estado inteiro para a interface (avisos de circuito inclusos).
    let t = Instant::now();
    let estado = laboratorio::estado_publico(&lab);
    let estado_ms = t.elapsed().as_secs_f64() * 1000.0;
    let bytes = estado.to_string().len();
    Ok(
        Resultado::novo("lab_dhcp_100", "tempo_ms", Sentido::MenorMelhor)
            .com("tempo_ms", total.as_secs_f64() * 1000.0)
            .com("estado_publico_ms", estado_ms)
            .com("estado_publico_kb", bytes as f64 / 1024.0)
            .com("dispositivos", 100.0),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Sem ROM o teste avisa e passa; com `EMULADOR_EXIGIR_ROM` ele falha (como os de ouro).
    fn rom_ou_pula() -> Option<Vec<u8>> {
        match carregar_rom() {
            Ok(r) => Some(r),
            Err(e) => {
                assert!(
                    std::env::var_os("EMULADOR_EXIGIR_ROM").is_none(),
                    "EMULADOR_EXIGIR_ROM ligado: {e}"
                );
                eprintln!("PULADO: {e}");
                None
            }
        }
    }

    #[test]
    fn laco_sintetico_fica_preso_no_laco() {
        let Some(rom) = rom_ou_pula() else { return };
        let mut mcu = chip_com(&rom, &bootloader_laco()).unwrap();
        rodando(mcu.rodar_por(Duration::from_millis(100))).unwrap();
        let saida = String::from_utf8_lossy(&mcu.uart_saida()).into_owned();
        assert!(saida.contains("entry 0x40080400"), "{saida}");
        let antes = mcu.instrucoes();
        rodando(mcu.rodar_por(Duration::from_millis(50))).unwrap();
        assert!(mcu.instrucoes() > antes + 1_000_000, "o laço não executa");
        assert_eq!(mcu.reinicios(), 0);
    }

    #[test]
    fn hello_chega_ao_app() {
        let Some(rom) = rom_ou_pula() else { return };
        let r = esp32_boot(&rom).unwrap();
        assert!(r.metricas["ate_app_ms"] > 0.0);
    }

    #[test]
    fn laboratorio_100_ips_distintos() {
        let r = lab_dhcp_100().unwrap();
        assert_eq!(r.metricas["dispositivos"], 100.0);
    }

    #[test]
    fn mil_comandos_fecham_a_volta() {
        let r = lab_1000_comandos().unwrap();
        assert_eq!(r.metricas["comandos"], 1000.0);
    }
}
