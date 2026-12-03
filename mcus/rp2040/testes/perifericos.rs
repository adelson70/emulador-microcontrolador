//! Testes de ouro dos periféricos novos do RP2040 (fase 8, parte 2): segundo núcleo e FIFO do
//! SIO, PWM, ADC, PIO (WS2812), DMA, SPI, I2C e RTC.

mod montador;

use mcu_rp2040::gpio::{EstadoPino, EventoPino};
use mcu_rp2040::i2c::DispositivoI2c;
use mcu_rp2040::spi::DispositivoSpi;
use mcu_rp2040::{EstadoNucleo1, Parada, Rp2040};
use montador::Montador;
use std::sync::{Arc, Mutex};

const A: u32 = 0x2000_0000;
const PS_US: u64 = 1_000_000;
const SIO: u32 = 0xd000_0000;
const IO_BANK0: u32 = 0x4001_4000;
const PWM: u32 = 0x4005_0000;
const ADC: u32 = 0x4004_c000;
const PIO0: u32 = 0x5020_0000;
const DMA: u32 = 0x5000_0000;
const SPI0: u32 = 0x4003_c000;
const I2C0: u32 = 0x4004_4000;
const RTC: u32 = 0x4005_c000;

/// Chip com um laço `b .` em SRAM (a CPU fica ocupada; os periféricos são mexidos pelo teste).
fn ocioso() -> Rp2040 {
    let mut p = Rp2040::novo();
    p.carregar_em(A, &0xe7feu16.to_le_bytes()).unwrap();
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x1000;
    p
}

/// Chip dormindo num `WFI` (o tempo pula direto entre os eventos).
fn dormindo() -> Rp2040 {
    let mut p = Rp2040::novo();
    // wfi; b .-2
    p.carregar_em(A, &[0x30, 0xbf, 0xfd, 0xe7]).unwrap();
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x1000;
    p
}

fn funcao(p: &mut Rp2040, pino: u32, f: u32) {
    p.bus.escrever32(IO_BANK0 + pino * 8 + 4, f);
}

fn eventos_do(p: &mut Rp2040, pino: u8) -> Vec<EventoPino> {
    p.tomar_eventos_pino()
        .into_iter()
        .filter(|e| e.pino == pino)
        .collect()
}

/// (subida, descida) em ps de cada pulso alto.
fn pulsos(ev: &[EventoPino]) -> Vec<(u64, u64)> {
    let mut v = Vec::new();
    let mut subida = None;
    for e in ev {
        match e.estado {
            EstadoPino::Alto => subida = Some(e.tempo_ps),
            EstadoPino::Baixo => {
                if let Some(s) = subida.take() {
                    v.push((s, e.tempo_ps));
                }
            }
            _ => {}
        }
    }
    v
}

// ------------------------------------------------------------ dois núcleos

#[test]
fn dois_nucleos_trocam_pelo_fifo() {
    // núcleo 0: protocolo de lançamento (0, 0, 1, vtor, sp, entrada), lê o CPUID que o núcleo
    // 1 manda, envia 41 e espera 42.
    let montar = |entrada: u32| {
        let mut m = Montador::novo();
        m.rotulo("inicio")
            .ldr_lit(4, SIO)
            .adr(5, "tabela")
            .movs(6, 6)
            .rotulo("laco")
            .ldr_i(0, 5, 0)
            .str_i(0, 4, 0x54 / 4)
            .rotulo("espera")
            .ldr_i(1, 4, 0x50 / 4)
            .movs(2, 1)
            .tst(1, 2)
            .bcc(0, "espera")
            .ldr_i(1, 4, 0x58 / 4)
            .adds_i(5, 4)
            .subs_i(6, 1)
            .bcc(1, "laco")
            .rotulo("esp2")
            .ldr_i(1, 4, 0x50 / 4)
            .tst(1, 2)
            .bcc(0, "esp2")
            .ldr_i(7, 4, 0x58 / 4)
            .movs(0, 41)
            .str_i(0, 4, 0x54 / 4)
            .emit(0xbf40) // SEV: o núcleo 1 dorme no WFE (como no pico-sdk)
            .rotulo("esp3")
            .ldr_i(1, 4, 0x50 / 4)
            .tst(1, 2)
            .bcc(0, "esp3")
            .ldr_i(3, 4, 0x58 / 4)
            .bkpt(0)
            // núcleo 1
            .rotulo("nucleo1")
            .ldr_lit(4, SIO)
            .ldr_i(0, 4, 0) // CPUID
            .str_i(0, 4, 0x54 / 4)
            .emit(0xbf40) // SEV
            .rotulo("n1laco")
            .ldr_i(1, 4, 0x50 / 4)
            .movs(2, 1)
            .tst(1, 2)
            .bcc(1, "tem")
            .emit(0xbf20) // WFE
            .b("n1laco")
            .rotulo("tem")
            .ldr_i(0, 4, 0x58 / 4)
            .adds_i(0, 1)
            .str_i(0, 4, 0x54 / 4)
            .emit(0xbf40)
            .b("n1laco");
        let mut tabela = Vec::new();
        for v in [0u32, 0, 1, A, A + 0x3000, entrada] {
            tabela.extend_from_slice(&v.to_le_bytes());
        }
        m.dados("tabela", &tabela);
        m.montar(A)
    };
    let entrada = montar(0).endereco("nucleo1") | 1;
    let prog = montar(entrada);
    let mut p = Rp2040::novo();
    p.carregar_em(A, &prog.bytes).unwrap();
    p.cpu.definir_pc(A);
    p.cpu.r[13] = A + 0x2000;
    assert_eq!(p.nucleo1, EstadoNucleo1::Esperando);
    let r = p.executar_passos(100_000);
    assert_eq!(r, Parada::Breakpoint(0));
    assert_eq!(p.nucleo1, EstadoNucleo1::Rodando);
    assert_eq!(p.cpu.r[7], 1, "o núcleo 1 lê CPUID = 1");
    assert_eq!(p.cpu.r[3], 42, "o núcleo 1 devolveu 41 + 1");
    assert_eq!(p.cpu1.r[13] >> 12, (A + 0x3000) >> 12, "pilha do núcleo 1");
}

#[test]
fn fifo_cheio_e_vazio_marcam_wof_e_roe() {
    let mut p = ocioso();
    // núcleo 1 desligado pelo PSM: o FIFO vai direto para ele (sem lançador)
    p.bus.escrever32(0x4001_0004, 1 << 16);
    p.executar_passos(2);
    assert_eq!(p.nucleo1, EstadoNucleo1::Desligado);
    for i in 0..9 {
        p.bus.escrever32(SIO + 0x54, i);
    }
    let st = p.bus.ler32(SIO + 0x50);
    assert_eq!(st & 0b0110, 0b0100, "cheio: RDY=0, WOF=1");
    let _ = p.bus.ler32(SIO + 0x58);
    assert_ne!(p.bus.ler32(SIO + 0x50) & 0b1000, 0, "ler vazio liga ROE");
    p.bus.escrever32(SIO + 0x50, 0);
    assert_eq!(
        p.bus.ler32(SIO + 0x50) & 0b1100,
        0,
        "escrever em FIFO_ST limpa"
    );
}

// -------------------------------------------------------------------- PWM

#[test]
fn pwm_com_duty_certo() {
    let mut p = ocioso();
    funcao(&mut p, 0, 4); // GPIO0 = PWM0 A
    funcao(&mut p, 1, 4); // GPIO1 = PWM0 B
    p.bus.escrever32(PWM + 0x04, 1 << 4); // DIV = 1
    p.bus.escrever32(PWM + 0x10, 999); // TOP: período de 1000 ciclos (8 µs)
    p.bus.escrever32(PWM + 0x0c, (750 << 16) | 250); // A 25 %, B 75 %
    p.bus.escrever32(PWM, 1); // EN
    p.tomar_eventos_pino();
    p.executar_ate_ps(100 * PS_US);
    let ev = p.tomar_eventos_pino();
    let a: Vec<_> = ev.iter().filter(|e| e.pino == 0).copied().collect();
    let b: Vec<_> = ev.iter().filter(|e| e.pino == 1).copied().collect();
    let pa = pulsos(&a);
    let pb = pulsos(&b);
    assert!(pa.len() >= 10, "pulsos em A: {}", pa.len());
    for w in pa.windows(2) {
        assert_eq!(w[0].1 - w[0].0, 2_000_000, "A alto 250 ciclos = 2 µs");
        assert_eq!(w[1].0 - w[0].0, 8_000_000, "período 1000 ciclos = 8 µs");
    }
    for w in pb.windows(2) {
        assert_eq!(w[0].1 - w[0].0, 6_000_000, "B alto 750 ciclos = 6 µs");
    }
}

#[test]
fn pwm_fase_correta_e_divisor_fracionario() {
    let mut p = ocioso();
    funcao(&mut p, 2, 4); // GPIO2 = PWM1 A
    p.bus.escrever32(PWM + 0x14 + 0x04, (2 << 4) | 8); // DIV = 2,5
    p.bus.escrever32(PWM + 0x14 + 0x10, 99);
    p.bus.escrever32(PWM + 0x14 + 0x0c, 50);
    p.bus.escrever32(PWM + 0x14, 1 | 2); // EN + PH_CORRECT
    p.tomar_eventos_pino();
    p.executar_ate_ps(200 * PS_US);
    let pa = pulsos(&eventos_do(&mut p, 2));
    assert!(pa.len() >= 5);
    // período = 2 × 100 tiques × 2,5 ciclos = 500 ciclos (4 µs); alto metade
    for w in pa.windows(2) {
        assert_eq!(w[1].0 - w[0].0, 4_000_000);
        let alto = w[0].1 - w[0].0;
        assert!((1_980_000..=2_020_000).contains(&alto), "alto {alto}");
    }
}

#[test]
fn pwm_interrompe_no_fim_do_periodo() {
    let mut p = dormindo();
    p.bus.escrever32(PWM + 0x10, 999);
    p.bus.escrever32(PWM + 0xa8, 1); // INTE fatia 0
    p.bus.escrever32(PWM, 1);
    p.executar_ate_ps(10 * PS_US);
    assert_eq!(p.bus.ler32(PWM + 0xa4) & 1, 1, "INTR da fatia 0");
}

// -------------------------------------------------------------------- ADC

#[test]
fn adc_le_tensao_de_fora() {
    let mut p = ocioso();
    p.adc_definir_mv(0, 1650);
    p.adc_definir_mv(2, 3300);
    p.bus.escrever32(ADC, 1 | (1 << 2)); // EN + START_ONE, AINSEL 0
    assert_eq!(
        p.bus.ler32(ADC) & (1 << 8),
        0,
        "ocupado durante a conversão"
    );
    p.executar_ate_ps(3 * PS_US);
    assert_ne!(p.bus.ler32(ADC) & (1 << 8), 0, "READY");
    assert_eq!(p.bus.ler32(ADC + 4), 2048, "1,65 V = metade da escala");
    p.bus.escrever32(ADC, 1 | (1 << 2) | (2 << 12));
    p.executar_ate_ps(6 * PS_US);
    assert_eq!(p.bus.ler32(ADC + 4), 4095);
    // sensor de temperatura: 706 mV a 27 °C
    p.bus.escrever32(ADC, 1 | 2 | (1 << 2) | (4 << 12));
    p.executar_ate_ps(9 * PS_US);
    assert_eq!(p.bus.ler32(ADC + 4), 876);
}

#[test]
fn adc_fifo_em_rodizio() {
    let mut p = dormindo();
    for (c, mv) in [(0, 0), (1, 1000), (2, 2000)] {
        p.adc_definir_mv(c, mv);
    }
    p.bus.escrever32(ADC + 0x08, 1); // FCS.EN
                                     // START_MANY, rodízio nos canais 0..2
    p.bus.escrever32(ADC, 1 | (1 << 3) | (0b111 << 16));
    p.executar_ate_ps(7 * PS_US);
    p.bus.escrever32(ADC, 1);
    let lidos: Vec<u32> = (0..3).map(|_| p.bus.ler32(ADC + 0x0c)).collect();
    assert_eq!(lidos, vec![0, 1241, 2482]);
}

// -------------------------------------------------------------------- PIO

/// Programa ws2812 do pico-examples (side-set 1, T1=2, T2=5, T3=3).
const WS2812: [u32; 4] = [0x6221, 0x1123, 0x1400, 0xa442];

fn configurar_ws2812(p: &mut Rp2040, pino: u32) {
    for (i, op) in WS2812.iter().enumerate() {
        p.bus.escrever32(PIO0 + 0x48 + 4 * i as u32, *op);
    }
    p.bus.escrever32(PIO0 + 0xc8, (15 << 16) | (160 << 8)); // 15,625
    p.bus.escrever32(PIO0 + 0xcc, 3 << 12); // wrap 0..3
    p.bus.escrever32(PIO0 + 0xd0, (1 << 17) | (24 << 25)); // autopull 24, OUT à esquerda
    p.bus.escrever32(
        PIO0 + 0xdc,
        (1 << 29) | (pino << 10) | (1 << 26) | (pino << 5),
    );
    p.bus.escrever32(PIO0 + 0xd8, 0xe081); // SET PINDIRS, 1
    funcao(p, pino, 6);
    p.bus.escrever32(PIO0, 1); // liga SM0
}

/// Decodifica os bits pela largura do pulso alto (> 600 ns = 1).
fn decodificar_ws2812(ev: &[EventoPino]) -> Vec<u32> {
    let bits: Vec<bool> = pulsos(ev).iter().map(|(s, d)| d - s > 600_000).collect();
    bits.chunks(24)
        .filter(|c| c.len() == 24)
        .map(|c| c.iter().fold(0, |v, b| (v << 1) | u32::from(*b)))
        .collect()
}

#[test]
fn pio_gera_ws2812() {
    let mut p = ocioso();
    configurar_ws2812(&mut p, 16);
    p.tomar_eventos_pino();
    p.bus.escrever32(PIO0 + 0x10, 0x00ff_0000);
    p.bus.escrever32(PIO0 + 0x10, 0x1234_5600);
    p.executar_ate_ps(200 * PS_US);
    let ev = eventos_do(&mut p, 16);
    let larguras: Vec<u64> = pulsos(&ev).iter().map(|(s, d)| d - s).collect();
    // bit 1: 7 ciclos da máquina (875 ns); bit 0: 2 (250 ns). O divisor fracionário (15,625)
    // faz a borda cair no ciclo de sistema inteiro: ± 8 ns, como no chip.
    let perto = |l: u64, alvo: u64| l.abs_diff(alvo) <= 8_000;
    assert!(
        larguras
            .iter()
            .all(|&l| perto(l, 875_000) || perto(l, 250_000)),
        "{larguras:?}"
    );
    assert_eq!(larguras.len(), 48);
    assert_eq!(decodificar_ws2812(&ev), vec![0x00ff00, 0x123456]);
    // período de um bit: 10 ciclos × 15,625 × 8 ns = 1,25 µs (sem atraso acumulado em 48 bits)
    let p0 = pulsos(&ev);
    assert!(perto(p0[1].0 - p0[0].0, 1_250_000));
    assert!(perto(p0[47].0 - p0[0].0, 47 * 1_250_000));
}

#[test]
fn pio_por_dma_no_ritmo_do_dreq() {
    let mut p = ocioso();
    configurar_ws2812(&mut p, 16);
    let cores = [0x0a0b0c00u32, 0x10203000, 0xffffff00, 0x01020300];
    let mut bytes = Vec::new();
    for c in cores {
        bytes.extend_from_slice(&c.to_le_bytes());
    }
    p.carregar_em(A + 0x800, &bytes).unwrap();
    p.tomar_eventos_pino();
    p.bus.escrever32(DMA, A + 0x800); // READ_ADDR
    p.bus.escrever32(DMA + 4, PIO0 + 0x10); // WRITE_ADDR = TXF0
    p.bus.escrever32(DMA + 8, 4); // TRANS_COUNT
                                  // EN, 32 bits, INCR_READ, TREQ = DREQ_PIO0_TX0 (0), sem encadear
    p.bus.escrever32(DMA + 0x0c, 1 | (2 << 2) | (1 << 4));
    p.executar_ate_ps(300 * PS_US);
    let ev = eventos_do(&mut p, 16);
    assert_eq!(
        decodificar_ws2812(&ev),
        vec![0x0a0b0c, 0x102030, 0xffffff, 0x010203]
    );
    assert_eq!(p.bus.ler32(DMA + 0x400) & 1, 1, "INTR do canal 0");
}

#[test]
fn pio_irq_wait_e_in_com_autopush() {
    let mut p = ocioso();
    // SM0: set x, 5 ; in x, 8 ; (autopush 8) ; irq wait 0 ; jmp 0
    // SM1: wait 1 irq 0 ; set y, 7 ; in y, 8 ; jmp 3 (fica)
    let prog = [
        0xe025, 0x4028, 0xc020, 0x0000, 0x20c0, 0xe047, 0x4048, 0x0007,
    ];
    for (i, op) in prog.iter().enumerate() {
        p.bus.escrever32(PIO0 + 0x48 + 4 * i as u32, *op);
    }
    for sm in 0..2u32 {
        let base = PIO0 + 0xc8 + sm * 0x18;
        p.bus.escrever32(base, 1 << 16);
        p.bus.escrever32(base + 4, 0x1f << 12);
        p.bus.escrever32(base + 8, (1 << 16) | (8 << 20));
    }
    // SM1 começa no 4
    p.bus.escrever32(PIO0 + 0xc8 + 0x18 + 0x10, 0x0004); // INSTR: JMP 4
    p.bus.escrever32(PIO0, 0b11);
    p.executar_ate_ps(PS_US);
    assert_eq!(p.bus.ler32(PIO0 + 0x20), 5, "SM0 empurrou x");
    assert_eq!(p.bus.ler32(PIO0 + 0x24), 7, "SM1 andou depois do IRQ 0");
}

/// Nível do pino no instante `t` (começa alto, como a linha de uma UART em repouso).
fn nivel_em(ev: &[EventoPino], t: u64) -> bool {
    ev.iter()
        .take_while(|e| e.tempo_ps <= t)
        .last()
        .is_none_or(|e| e.estado != EstadoPino::Baixo)
}

#[test]
fn pio_faz_uart_tx() {
    let mut p = ocioso();
    // uart_tx do pico-examples: side-set opcional de 1 bit, 8 ciclos por bit
    let prog = [0x9fa0u32, 0xf727, 0x6001, 0x0642];
    for (i, op) in prog.iter().enumerate() {
        p.bus.escrever32(PIO0 + 0x48 + 4 * i as u32, *op);
    }
    let pino = 3u32;
    // 125 MHz / (8 × 115200) = 135,63
    p.bus.escrever32(PIO0 + 0xc8, (135 << 16) | (161 << 8));
    p.bus.escrever32(PIO0 + 0xcc, (1 << 30) | (3 << 12)); // SIDE_EN, wrap 0..3
    p.bus.escrever32(
        PIO0 + 0xdc,
        (2 << 29) | (1 << 26) | (1 << 20) | (pino << 10) | (pino << 5) | pino,
    );
    p.bus.escrever32(PIO0 + 0xd8, 0xe001); // SET PINS, 1 (repouso alto)
    p.bus.escrever32(PIO0 + 0xd8, 0xe081); // SET PINDIRS, 1
    funcao(&mut p, pino, 6);
    p.bus.escrever32(PIO0, 1);
    p.tomar_eventos_pino();
    let inicio = p.tempo_ps();
    for b in b"Oi!" {
        p.bus.escrever32(PIO0 + 0x10, u32::from(*b));
    }
    p.executar_ate_ps(inicio + 400 * PS_US);
    let ev = eventos_do(&mut p, pino as u8);
    // período de bit: 8 × 135,63 × 8 ns
    let bit = 8.0 * (135.0 + 161.0 / 256.0) * 8_000.0;
    let mut recebido = Vec::new();
    let mut t = inicio;
    while let Some(desce) = ev
        .iter()
        .find(|e| e.tempo_ps > t && e.estado == EstadoPino::Baixo)
        .map(|e| e.tempo_ps)
    {
        let mut byte = 0u8;
        for i in 0..8 {
            let amostra = desce + ((1.5 + f64::from(i)) * bit) as u64;
            byte |= u8::from(nivel_em(&ev, amostra)) << i;
        }
        assert!(nivel_em(&ev, desce + (9.5 * bit) as u64), "bit de parada");
        recebido.push(byte);
        t = desce + (9.6 * bit) as u64;
    }
    assert_eq!(recebido, b"Oi!");
}

#[test]
fn pio_mov_com_inversao_e_reversao_e_push() {
    let mut p = ocioso();
    // mov x, ~null ; set y, 5 ; mov isr, ::y ; push ; mov isr, x ; push ; jmp 6
    let prog = [0xa02bu32, 0xe045, 0xa0d2, 0x8000, 0xa0c1, 0x8000, 0x0006];
    for (i, op) in prog.iter().enumerate() {
        p.bus.escrever32(PIO0 + 0x48 + 4 * i as u32, *op);
    }
    p.bus.escrever32(PIO0 + 0xcc, 0x1f << 12);
    p.bus.escrever32(PIO0, 1);
    p.executar_ate_ps(PS_US);
    assert_eq!(
        p.bus.ler32(PIO0 + 0x20),
        0xa000_0000,
        "5 com os bits invertidos de ordem"
    );
    assert_eq!(p.bus.ler32(PIO0 + 0x20), 0xffff_ffff, "~null");
    assert_eq!(p.bus.ler32(PIO0 + 0xd4), 6, "parada no jmp 6");
}

// -------------------------------------------------------------------- DMA

#[test]
fn dma_memoria_para_memoria() {
    let mut p = ocioso();
    let origem: Vec<u8> = (0..64u8).collect();
    p.carregar_em(A + 0x1000, &origem).unwrap();
    // canal 3, 16 palavras, permanente, com BSWAP
    let c = DMA + 3 * 0x40;
    p.bus.escrever32(c, A + 0x1000);
    p.bus.escrever32(c + 4, A + 0x2000);
    p.bus.escrever32(c + 8, 16);
    p.bus.escrever32(
        c + 0x0c,
        1 | (2 << 2) | (1 << 4) | (1 << 5) | (0x3f << 15) | (3 << 11) | (1 << 22),
    );
    p.executar_ate_ps(PS_US);
    for i in 0..16u32 {
        let esperado = u32::from_le_bytes([
            (4 * i) as u8,
            (4 * i + 1) as u8,
            (4 * i + 2) as u8,
            (4 * i + 3) as u8,
        ])
        .swap_bytes();
        assert_eq!(p.bus.ler32(A + 0x2000 + 4 * i), esperado);
    }
    assert_eq!(p.bus.ler32(DMA + 0x400), 1 << 3);
    assert_eq!(
        p.bus.ler32(c + 0x10) & (1 << 24),
        0,
        "não está mais ocupado"
    );
}

// -------------------------------------------------------------------- SPI

struct Inversor(Vec<u16>);
impl DispositivoSpi for Inversor {
    fn transferir(&mut self, enviado: u16) -> u16 {
        self.0.push(enviado);
        !enviado & 0xff
    }
}

#[test]
fn spi_troca_bytes_e_gera_forma_de_onda() {
    let mut p = ocioso();
    let peca = Arc::new(Mutex::new(Inversor(Vec::new())));
    p.conectar_spi(0, peca.clone());
    for (pino, f) in [(16, 1), (17, 1), (18, 1), (19, 1)] {
        funcao(&mut p, pino, f);
    }
    p.bus.escrever32(SPI0, 7); // 8 bits, modo 0
    p.bus.escrever32(SPI0 + 0x10, 2); // CPSDVSR 2: SCK = 62,5 MHz
    p.bus.escrever32(SPI0 + 0x04, 2); // SSE
    p.tomar_eventos_pino();
    p.bus.escrever32(SPI0 + 0x08, 0xa5);
    assert_ne!(p.bus.ler32(SPI0 + 0x0c) & (1 << 4), 0, "BSY");
    p.executar_ate_ps(PS_US);
    assert_eq!(p.bus.ler32(SPI0 + 0x08), 0x5a);
    assert_eq!(peca.lock().unwrap().0, vec![0xa5]);
    let ev = p.tomar_eventos_pino();
    let subidas_sck = ev
        .iter()
        .filter(|e| e.pino == 18 && e.estado == EstadoPino::Alto)
        .count();
    assert_eq!(subidas_sck, 8);
    // MOSI (GPIO19) amostrado em cada subida do SCK
    let mut nivel_mosi = false;
    let mut bits = Vec::new();
    for e in &ev {
        if e.pino == 19 {
            nivel_mosi = e.estado == EstadoPino::Alto;
        }
        if e.pino == 18 && e.estado == EstadoPino::Alto {
            bits.push(nivel_mosi);
        }
    }
    let byte = bits.iter().fold(0u8, |v, b| (v << 1) | u8::from(*b));
    assert_eq!(byte, 0xa5);
    // CSn (GPIO17) desce no começo e volta
    let cs: Vec<_> = ev
        .iter()
        .filter(|e| e.pino == 17)
        .map(|e| e.estado)
        .collect();
    assert_eq!(cs, vec![EstadoPino::Baixo, EstadoPino::Alto]);
}

// -------------------------------------------------------------------- I2C

#[derive(Default)]
struct Memoria {
    recebido: Vec<u8>,
    paradas: u32,
}
impl DispositivoI2c for Memoria {
    fn endereco(&self) -> u8 {
        0x3c
    }
    fn escrever(&mut self, b: u8) -> bool {
        self.recebido.push(b);
        true
    }
    fn ler(&mut self) -> u8 {
        0x99
    }
    fn parar(&mut self) {
        self.paradas += 1;
    }
}

fn i2c_pronto() -> Rp2040 {
    let mut p = ocioso();
    funcao(&mut p, 4, 3); // SDA
    funcao(&mut p, 5, 3); // SCL
    p.bus.escrever32(I2C0 + 0x04, 0x3c); // TAR
    p.bus.escrever32(I2C0 + 0x6c, 1); // ENABLE
    p
}

#[test]
fn i2c_escreve_e_le_com_a_peca() {
    let mut p = i2c_pronto();
    let peca = Arc::new(Mutex::new(Memoria::default()));
    p.conectar_i2c(0, peca.clone());
    p.tomar_eventos_pino();
    p.bus.escrever32(I2C0 + 0x10, 0x00);
    p.bus.escrever32(I2C0 + 0x10, 0x40 | (1 << 9)); // STOP
    p.executar_ate_ps(100 * PS_US);
    assert_eq!(peca.lock().unwrap().recebido, vec![0x00, 0x40]);
    assert_eq!(peca.lock().unwrap().paradas, 1);
    assert_ne!(p.bus.ler32(I2C0 + 0x34) & (1 << 9), 0, "STOP_DET");
    assert_eq!(p.bus.ler32(I2C0 + 0x80), 0, "sem aborto");
    // SCL: 9 pulsos do endereço + 9 de cada byte
    let ev = p.tomar_eventos_pino();
    let scl_baixo = ev
        .iter()
        .filter(|e| e.pino == 5 && e.estado == EstadoPino::Baixo)
        .count();
    assert!(scl_baixo >= 27, "SCL desceu {scl_baixo} vezes");
    // leitura
    p.bus.ler32(I2C0 + 0x60);
    p.bus.escrever32(I2C0 + 0x10, (1 << 8) | (1 << 9));
    p.executar_ate_ps(200 * PS_US);
    assert_eq!(p.bus.ler32(I2C0 + 0x78), 1, "RXFLR");
    assert_eq!(p.bus.ler32(I2C0 + 0x10) & 0xff, 0x99);
}

#[test]
fn i2c_sem_peca_e_sem_presumir_ack_aborta() {
    let mut p = i2c_pronto();
    p.bus.i2c[0].presumir_ack = false;
    p.bus.escrever32(I2C0 + 0x10, 0x12 | (1 << 9));
    p.executar_ate_ps(100 * PS_US);
    assert_ne!(p.bus.ler32(I2C0 + 0x34) & (1 << 6), 0, "TX_ABRT");
    assert_eq!(p.bus.ler32(I2C0 + 0x80) & 1, 1, "ABRT_7B_ADDR_NOACK");
    p.bus.ler32(I2C0 + 0x54);
    assert_eq!(p.bus.ler32(I2C0 + 0x34) & (1 << 6), 0, "CLR_TX_ABRT limpa");
}

// -------------------------------------------------------------------- RTC

#[test]
fn rtc_conta_a_partir_da_data_carregada() {
    let mut p = dormindo();
    p.bus.escrever32(RTC + 0x04, (2026 << 12) | (12 << 8) | 3);
    p.bus.escrever32(RTC + 0x08, (23 << 16) | (59 << 8) | 58);
    p.bus.escrever32(RTC + 0x0c, 1 << 4); // LOAD
    p.bus.escrever32(RTC + 0x0c, 1); // ENABLE
    p.executar_ate_ps(3 * 1_000_000 * PS_US);
    // 03/12/2026 23:59:58 + 3 s = 04/12/2026 00:00:01, sexta (5)
    assert_eq!(p.bus.ler32(RTC + 0x18), (2026 << 12) | (12 << 8) | 4);
    assert_eq!(p.bus.ler32(RTC + 0x1c), (5 << 24) | 1);
}
