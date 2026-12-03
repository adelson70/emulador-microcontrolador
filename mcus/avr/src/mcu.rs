//! O microcontrolador AVR inteiro: memória, periféricos, interrupções, sono e a API pública.
//!
//! A estrutura do núcleo (espaço de dados com registradores e E/S mapeados, flash em palavras de
//! 16 bits, tabela de vetores) segue o avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES). Aqui
//! as interrupções pendentes saem direto dos bits de flag e de habilitação (como no chip) e
//! os periféricos avisam o relógio quando precisam ser atendidos (`proximo_evento`).
//!
//! Código nosso: o mapa de E/S montado a partir do `Modelo` (ATmega328P ou ATmega2560), os modos
//! de sono que param os timers, o reset do watchdog e a ligação de SPI, TWI e comparador com os
//! pinos.

use crate::adc::Adc;
use crate::comparador::Comparador;
use crate::eeprom::Eeprom;
use crate::gpio::*;
use crate::hex::{ler_hex, ErroHex};
use crate::modelo::{Modelo, PinoChip, TipoVetor, ATMEGA2560, ATMEGA328P};
use crate::regs::*;
use crate::spi::{Spi, TransferenciaSpi};
use crate::timer::*;
use crate::twi::{EscravoI2c, EventoI2c, Twi};
use crate::usart::{ByteSerial, Usart};
use crate::watchdog::{Watchdog, WDRF};
use std::time::Duration;

/// Erro ao carregar um programa na flash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroCarga {
    Hex(ErroHex),
    /// O programa não cabe na flash do chip.
    GrandeDemais {
        bytes: usize,
        limite: usize,
    },
}

impl std::fmt::Display for ErroCarga {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroCarga::Hex(e) => write!(f, "{e}"),
            ErroCarga::GrandeDemais { bytes, limite } => {
                write!(
                    f,
                    "programa de {bytes} bytes não cabe na flash de {limite} bytes"
                )
            }
        }
    }
}

impl std::error::Error for ErroCarga {}

impl From<ErroHex> for ErroCarga {
    fn from(e: ErroHex) -> Self {
        ErroCarga::Hex(e)
    }
}

/// Tamanho máximo da fila de eventos de GPIO sem ninguém consumir.
const LIMITE_EVENTOS: usize = 1 << 20;

/// Ciclos de partida do oscilador ao acordar de power-down/power-save com os fusíveis do Arduino
/// (cristal, CKSEL = 1111, SUT = 11: 16K CK).
const PARTIDA_POWER_DOWN: u64 = 16 * 1024;
/// Partida ao acordar de standby (oscilador já rodando): 6 CK.
const PARTIDA_STANDBY: u64 = 6;

/// Bits de MCUSR.
const PORF: u8 = 0x01;

/// O que o endereço de E/S faz quando lido ou escrito.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Io {
    Comum,
    Pin(u8),
    Ddr(u8),
    Port(u8),
    /// PCIFR, EIFR: escrever 1 limpa.
    FlagW1,
    /// EIMSK, PCICR, EICRA/B, PCMSKn: mudam quem está pendente.
    Irq,
    Eecr,
    Adcsra,
    /// ADMUX e ADCSRB: o comparador e o gatilho do ADC olham para eles.
    AdcMux,
    Ucsra(u8),
    Ucsrb(u8),
    Udr(u8),
    Timer(u8),
    Spcr,
    Spsr,
    Spdr,
    Twcr,
    Twdr,
    Twsr,
    Acsr,
    Wdtcsr,
    Mcusr,
}

/// Funções especiais de um pino (−1 = nenhuma).
#[derive(Clone, Copy)]
struct FuncPino {
    int_ext: i8,
    /// grupo * 8 + bit de PCMSK.
    pcint: i8,
    /// Timer cujo clock externo (Tn) é este pino.
    timer_t: i8,
    /// Timer cuja captura de entrada (ICPn) é este pino.
    timer_icp: i8,
}

const SEM_FUNCAO: FuncPino = FuncPino {
    int_ext: -1,
    pcint: -1,
    timer_t: -1,
    timer_icp: -1,
};

/// Um microcontrolador AVR (ATmega328P ou ATmega2560).
pub struct McuAvr {
    pub(crate) modelo: &'static Modelo,
    pub(crate) dados: Box<[u8; TAM_DADOS]>,
    pub(crate) flash: Vec<u16>,
    pub(crate) mascara_pc: u32,
    pub(crate) pc22: bool,
    fim_dados: usize,
    inicio_sram: usize,
    pub(crate) pc: u32,
    pub(crate) ciclos: u64,
    pub(crate) instrucoes: u64,
    pub(crate) desconhecidas: u64,
    freq: u32,
    pub(crate) pendentes: u64,
    pub(crate) irq_suja: bool,
    pub(crate) irq_adiada: bool,
    pub(crate) dormindo: bool,
    /// Relógio de E/S parado pelo modo de sono (power-down, power-save, standby, ADC NR).
    io_parado: bool,
    /// Vetores que acordam a CPU no modo de sono atual.
    mascara_acordar: u64,
    /// Ciclos de partida do oscilador ao acordar no modo atual.
    partida: u64,
    proximo_evento: u64,
    pub(crate) proximo_sujo: bool,
    /// Ciclos de CPU em que o acesso de memória da instrução em curso efetiva (leitura).
    pub(crate) desloc_leitura: u8,
    /// Idem para escrita.
    pub(crate) desloc_escrita: u8,
    pub(crate) ciclos_extras: u32,
    mapa_io: Box<[Io; 0x200]>,
    /// Bits de 0x20..0x3F em que escrever 1 age só naquele bit (flags e PINx), para SBI/CBI.
    w1: u32,
    /// Endereços (PIN, DDR, PORT) de cada porta.
    end_portas: Vec<[usize; 3]>,
    funcoes: Vec<[FuncPino; 8]>,
    /// Bits de cada porta que têm alguma função especial.
    tem_funcao: Vec<u8>,
    portas: Vec<EstadoPorta>,
    timers: Vec<Timer>,
    usarts: Vec<Usart>,
    pub(crate) adc: Adc,
    /// Último nível da flag escolhida como gatilho do ADC (o disparo é na borda de subida).
    gatilho_adc: bool,
    eeprom: Eeprom,
    pub(crate) spi: Spi,
    pub(crate) twi: Twi,
    wdt: Watchdog,
    pub(crate) comparador: Comparador,
    resets_watchdog: u64,
    eventos: Vec<EventoGpio>,
    eventos_perdidos: u64,
    efeitos: Vec<EfeitoPino>,
}

/// Nome antigo, do tempo em que só havia o ATmega328P. `Atmega328p::novo()` continua criando
/// um ATmega328P a 16 MHz.
pub type Atmega328p = McuAvr;

impl Default for McuAvr {
    fn default() -> Self {
        Self::novo()
    }
}

impl McuAvr {
    /// ATmega328P a 16 MHz (Arduino Uno/Nano).
    pub fn novo() -> Self {
        Self::com_frequencia(16_000_000)
    }

    /// ATmega328P com outra frequência de clock (Hz).
    pub fn com_frequencia(freq: u32) -> Self {
        Self::com_modelo(&ATMEGA328P, freq)
    }

    /// ATmega2560 a 16 MHz (Arduino Mega 2560).
    pub fn atmega2560() -> Self {
        Self::com_modelo(&ATMEGA2560, 16_000_000)
    }

    /// Qualquer modelo (`ATMEGA328P`, `ATMEGA2560`) com a frequência dada (Hz).
    pub fn com_modelo(modelo: &'static Modelo, freq: u32) -> Self {
        assert!(freq > 0, "frequência zero");
        let n_portas = modelo.portas.len();
        let mut m = McuAvr {
            modelo,
            dados: Box::new([0; TAM_DADOS]),
            flash: vec![0xFFFF; modelo.flash_palavras],
            mascara_pc: modelo.flash_palavras as u32 - 1,
            pc22: modelo.pc22,
            fim_dados: modelo.fim_dados,
            inicio_sram: modelo.inicio_sram,
            pc: 0,
            ciclos: 0,
            instrucoes: 0,
            desconhecidas: 0,
            freq,
            pendentes: 0,
            irq_suja: false,
            irq_adiada: false,
            dormindo: false,
            io_parado: false,
            mascara_acordar: u64::MAX,
            partida: 0,
            proximo_evento: u64::MAX,
            proximo_sujo: true,
            desloc_leitura: 0,
            desloc_escrita: 0,
            ciclos_extras: 0,
            mapa_io: Box::new([Io::Comum; 0x200]),
            w1: 0,
            end_portas: modelo
                .portas
                .iter()
                .map(|p| [p.pin, p.pin + 1, p.pin + 2])
                .collect(),
            funcoes: vec![[SEM_FUNCAO; 8]; n_portas],
            tem_funcao: vec![0; n_portas],
            portas: (0..n_portas).map(|_| EstadoPorta::nova()).collect(),
            timers: modelo.timers.iter().map(Timer::novo).collect(),
            usarts: modelo.usarts.iter().map(Usart::nova).collect(),
            adc: Adc::novo(modelo.mega),
            gatilho_adc: false,
            eeprom: Eeprom::nova(freq, modelo.eeprom_bytes),
            spi: Spi::novo(),
            twi: Twi::novo(),
            wdt: Watchdog::novo(freq),
            comparador: Comparador::novo(),
            resets_watchdog: 0,
            eventos: Vec::new(),
            eventos_perdidos: 0,
            efeitos: Vec::new(),
        };
        m.montar_mapa();
        m.reiniciar();
        m
    }

    /// Monta o mapa de E/S e as funções dos pinos a partir do modelo.
    fn montar_mapa(&mut self) {
        let md = self.modelo;
        let mut mapa = [Io::Comum; 0x200];
        let mut w1 = 0u32;
        let mut marcar_w1 = |a: usize| {
            if (0x20..0x40).contains(&a) {
                w1 |= 1 << (a - 0x20);
            }
        };
        for (i, p) in md.portas.iter().enumerate() {
            mapa[p.pin] = Io::Pin(i as u8);
            mapa[p.pin + 1] = Io::Ddr(i as u8);
            mapa[p.pin + 2] = Io::Port(i as u8);
            marcar_w1(p.pin);
        }
        for a in [PCIFR, EIFR] {
            mapa[a] = Io::FlagW1;
            marcar_w1(a);
        }
        for a in [EIMSK, PCICR, EICRA, PCMSK[0], PCMSK[1], PCMSK[2]] {
            mapa[a] = Io::Irq;
        }
        if md.int_ext.len() > 4 {
            mapa[EICRB] = Io::Irq;
        }
        mapa[EECR] = Io::Eecr;
        mapa[ADCSRA] = Io::Adcsra;
        mapa[ADMUX] = Io::AdcMux;
        mapa[ADCSRB] = Io::AdcMux;
        for (i, u) in md.usarts.iter().enumerate() {
            mapa[u.ucsra] = Io::Ucsra(i as u8);
            mapa[u.ucsrb] = Io::Ucsrb(i as u8);
            mapa[u.udr] = Io::Udr(i as u8);
        }
        for (i, t) in md.timers.iter().enumerate() {
            let mut regs = vec![t.tccra, t.tccrb, t.tcnt, t.tifr, t.timsk];
            if t.bits16 {
                regs.extend([t.tccrc, t.tcnt + 1, t.icr, t.icr + 1]);
            }
            for c in 0..t.canais {
                regs.push(t.ocr[c]);
                if t.bits16 {
                    regs.push(t.ocr[c] + 1);
                }
            }
            for a in regs {
                mapa[a] = Io::Timer(i as u8);
            }
            marcar_w1(t.tifr);
        }
        mapa[SPCR] = Io::Spcr;
        mapa[SPSR] = Io::Spsr;
        mapa[SPDR] = Io::Spdr;
        mapa[TWCR] = Io::Twcr;
        mapa[TWDR] = Io::Twdr;
        mapa[TWSR] = Io::Twsr;
        mapa[ACSR] = Io::Acsr;
        mapa[WDTCSR] = Io::Wdtcsr;
        mapa[MCUSR] = Io::Mcusr;
        *self.mapa_io = mapa;
        self.w1 = w1;

        let mut pinos = |(p, b): PinoChip, f: &mut dyn FnMut(&mut FuncPino)| {
            f(&mut self.funcoes[p as usize][b as usize]);
            self.tem_funcao[p as usize] |= 1 << b;
        };
        for (n, &pino) in md.int_ext.iter().enumerate() {
            pinos(pino, &mut |f| f.int_ext = n as i8);
        }
        for (g, grupo) in md.pcint.iter().enumerate() {
            for (k, pino) in grupo.iter().enumerate() {
                if let Some(pino) = *pino {
                    pinos(pino, &mut |f| f.pcint = (g * 8 + k) as i8);
                }
            }
        }
        for (t, pino) in md.pino_t.iter().enumerate() {
            if let Some(pino) = *pino {
                pinos(pino, &mut |f| f.timer_t = t as i8);
            }
        }
        for (t, pino) in md.pino_icp.iter().enumerate() {
            if let Some(pino) = *pino {
                pinos(pino, &mut |f| f.timer_icp = t as i8);
            }
        }
    }

    /// Reinicia CPU e periféricos como na energização (relógio volta a zero). Flash, EEPROM e o
    /// que está ligado nos pinos de fora ficam.
    pub fn reiniciar(&mut self) {
        self.ciclos = 0;
        self.instrucoes = 0;
        self.eventos.clear();
        self.efeitos.clear();
        self.spi.log.clear();
        self.twi.log.clear();
        for u in &mut self.usarts {
            u.saida.clear();
        }
        for p in &mut self.portas {
            let (v, a) = (p.ext_valor, p.ext_ativo);
            *p = EstadoPorta::nova();
            p.ext_valor = v;
            p.ext_ativo = a;
        }
        self.reiniciar_registros();
        self.dados[MCUSR] = PORF;
        for p in 0..self.portas.len() {
            self.atualizar_pin(p, 0);
        }
        self.proximo_sujo = true;
    }

    /// Volta registradores e periféricos ao estado de reset, sem mexer no relógio, nos eventos
    /// já gerados nem no que está ligado de fora.
    fn reiniciar_registros(&mut self) {
        self.dados.fill(0);
        self.pc = 0;
        self.pendentes = 0;
        self.irq_suja = false;
        self.irq_adiada = false;
        self.dormindo = false;
        self.io_parado = false;
        self.ciclos_extras = 0;
        self.gatilho_adc = false;
        for p in &mut self.portas {
            p.ov_mascara = 0xFF;
            p.ov_valor = 0;
            p.per_valor_m = 0;
            p.per_valor = 0;
            p.per_ddr_m = 0;
            p.per_ddr = 0;
        }
        for t in &mut self.timers {
            t.reiniciar();
        }
        for u in &mut self.usarts {
            let saida = std::mem::take(&mut u.saida);
            u.reiniciar(&mut self.dados);
            u.saida = saida;
        }
        self.adc.reiniciar();
        self.eeprom.reiniciar();
        self.spi.reiniciar();
        self.twi.reiniciar(&mut self.dados);
        self.wdt.reiniciar();
        self.comparador.reiniciar();
        let sp = (self.fim_dados - 1) as u16;
        self.dados[SPL] = sp as u8;
        self.dados[SPH] = (sp >> 8) as u8;
        self.proximo_sujo = true;
    }

    /// Reset pelo watchdog: tudo volta ao estado inicial, menos o relógio; WDRF em MCUSR e o
    /// watchdog continua ligado (16 ms), como no chip.
    fn reset_watchdog(&mut self) {
        let mcusr = self.dados[MCUSR];
        let agora = self.ciclos;
        self.reiniciar_registros();
        self.dados[MCUSR] = mcusr | WDRF;
        self.wdt.forcar_apos_reset(agora, &mut self.dados);
        self.resets_watchdog += 1;
        for p in 0..self.portas.len() {
            self.gpio_escrito(p, agora);
        }
        self.irq_suja = true;
        self.proximo_sujo = true;
    }

    // ---------- Informações ----------

    /// O modelo do chip (ATmega328P ou ATmega2560).
    pub fn modelo(&self) -> &'static Modelo {
        self.modelo
    }

    pub fn frequencia(&self) -> u32 {
        self.freq
    }

    /// Ciclos de CPU desde o início.
    pub fn ciclos(&self) -> u64 {
        self.ciclos
    }

    /// Instruções executadas.
    pub fn instrucoes(&self) -> u64 {
        self.instrucoes
    }

    /// Instruções que o chip não tem (opcodes inexistentes); executam como NOP.
    pub fn instrucoes_desconhecidas(&self) -> u64 {
        self.desconhecidas
    }

    /// Quantas vezes o watchdog reiniciou o chip.
    pub fn resets_watchdog(&self) -> u64 {
        self.resets_watchdog
    }

    /// Tempo emulado.
    pub fn tempo_emulado(&self) -> Duration {
        Duration::from_nanos(self.ciclo_para_ns(self.ciclos))
    }

    /// Converte um ciclo em nanossegundos de tempo emulado.
    pub fn ciclo_para_ns(&self, ciclo: u64) -> u64 {
        (ciclo as u128 * 1_000_000_000 / self.freq as u128) as u64
    }

    /// Contador de programa, em palavras.
    pub fn pc(&self) -> u32 {
        self.pc
    }

    pub fn sreg(&self) -> u8 {
        self.dados[SREG]
    }

    pub fn sp(&self) -> u16 {
        u16::from_le_bytes([self.dados[SPL], self.dados[SPH]])
    }

    /// Registrador R0..R31.
    pub fn registrador(&self, i: usize) -> u8 {
        self.dados[i & 31]
    }

    pub fn definir_registrador(&mut self, i: usize, v: u8) {
        self.dados[i & 31] = v;
    }

    /// Lê um byte do espaço de dados sem efeitos colaterais (não limpa flags, não consome UDR).
    pub fn espiar_dados(&self, addr: u16) -> u8 {
        let a = addr as usize;
        if a < self.fim_dados {
            self.dados[a]
        } else {
            0
        }
    }

    /// Escreve direto no espaço de dados (para montar estados de teste), sem passar pelos periféricos.
    pub fn poke_dados(&mut self, addr: u16, v: u8) {
        let a = addr as usize;
        if a < self.fim_dados {
            self.dados[a] = v;
        }
    }

    pub fn dormindo(&self) -> bool {
        self.dormindo
    }

    /// Valor atual do contador de um timer (0, 1, 2…), sem efeito colateral.
    pub fn contador_timer(&self, timer: usize) -> u16 {
        self.timers.get(timer).map_or(0, |t| t.contador())
    }

    // ---------- Carga de programa ----------

    pub fn flash(&self) -> &[u16] {
        &self.flash
    }

    /// Carrega bytes (little-endian, como no .bin) a partir do endereço 0 e reinicia.
    pub fn carregar_binario(&mut self, bytes: &[u8]) -> Result<(), ErroCarga> {
        let limite = self.flash.len() * 2;
        if bytes.len() > limite {
            return Err(ErroCarga::GrandeDemais {
                bytes: bytes.len(),
                limite,
            });
        }
        self.flash.fill(0xFFFF);
        self.escrever_flash_bytes(0, bytes);
        self.reiniciar();
        Ok(())
    }

    /// Carrega um arquivo Intel HEX e reinicia. Devolve quantos bytes de programa entraram.
    pub fn carregar_hex(&mut self, texto: &str) -> Result<usize, ErroCarga> {
        let blocos = ler_hex(texto, self.flash.len() * 2)?;
        self.flash.fill(0xFFFF);
        let mut total = 0;
        for (ini, bytes) in blocos {
            self.escrever_flash_bytes(ini as usize, &bytes);
            total += bytes.len();
        }
        self.reiniciar();
        Ok(total)
    }

    fn escrever_flash_bytes(&mut self, ini: usize, bytes: &[u8]) {
        for (i, b) in bytes.iter().enumerate() {
            let addr = ini + i;
            let w = &mut self.flash[addr >> 1];
            if addr & 1 == 0 {
                *w = (*w & 0xFF00) | *b as u16;
            } else {
                *w = (*w & 0x00FF) | ((*b as u16) << 8);
            }
        }
    }

    pub fn eeprom(&self) -> &[u8] {
        &self.eeprom.memoria
    }

    pub fn eeprom_mut(&mut self) -> &mut [u8] {
        &mut self.eeprom.memoria
    }

    // ---------- Execução ----------

    /// Executa uma instrução (ou deixa a CPU dormir até o próximo evento). Devolve os ciclos gastos.
    pub fn passo(&mut self) -> u32 {
        self.passo_limitado(u64::MAX)
    }

    fn passo_limitado(&mut self, limite: u64) -> u32 {
        let antes = self.ciclos;
        if self.proximo_sujo {
            self.recalcular_proximo();
        }
        if self.ciclos >= self.proximo_evento {
            self.processar_eventos();
        }
        if self.irq_suja {
            self.recalcular_pendentes();
        }
        if self.dormindo {
            if self.pendentes & self.mascara_acordar != 0 && self.dados[SREG] & FLAG_I != 0 {
                self.acordar();
                return (self.ciclos - antes) as u32;
            }
            // Dorme até o próximo evento (ou até o limite pedido).
            let mut alvo = self.proximo_evento.min(limite).max(self.ciclos + 1);
            if alvo == u64::MAX {
                alvo = self.ciclos + 1;
            }
            self.ciclos = alvo;
            return (self.ciclos - antes) as u32;
        }
        if self.pendentes != 0 && self.dados[SREG] & FLAG_I != 0 {
            if self.irq_adiada {
                self.irq_adiada = false;
            } else {
                self.atender_interrupcao();
                return (self.ciclos - antes) as u32;
            }
        } else {
            self.irq_adiada = false;
        }
        self.executar_instrucao();
        (self.ciclos - antes) as u32
    }

    /// Roda até o relógio chegar a `ciclo` (pode passar por até alguns ciclos da última instrução).
    pub fn executar_ate(&mut self, ciclo: u64) {
        while self.ciclos < ciclo {
            self.passo_limitado(ciclo);
        }
        self.sincronizar();
    }

    /// Roda `n` ciclos de CPU.
    pub fn executar_ciclos(&mut self, n: u64) {
        self.executar_ate(self.ciclos + n);
    }

    /// Roda um intervalo de tempo emulado.
    pub fn executar_por(&mut self, duracao: Duration) {
        let n = (duracao.as_nanos() * self.freq as u128 / 1_000_000_000) as u64;
        self.executar_ciclos(n);
    }

    /// Traz todos os periféricos até o ciclo atual (faz os eventos pendentes aparecerem).
    pub fn sincronizar(&mut self) {
        self.processar_eventos();
        self.recalcular_proximo();
        if self.irq_suja {
            self.recalcular_pendentes();
        }
    }

    fn recalcular_proximo(&mut self) {
        let mut p = u64::MAX;
        for t in &self.timers {
            p = p.min(t.proximo_ciclo());
        }
        for u in &self.usarts {
            p = p.min(u.proximo_ciclo());
        }
        p = p.min(self.adc.proximo_ciclo());
        p = p.min(self.eeprom.proximo_ciclo());
        p = p.min(self.spi.proximo_ciclo());
        p = p.min(self.twi.proximo_ciclo());
        p = p.min(self.wdt.proximo_ciclo());
        self.proximo_evento = p;
        self.proximo_sujo = false;
    }

    fn processar_eventos(&mut self) {
        let agora = self.ciclos;
        for i in 0..self.timers.len() {
            self.timers[i].sincronizar(agora, &mut self.dados, &mut self.efeitos);
        }
        self.aplicar_efeitos();
        for u in &mut self.usarts {
            u.processar(agora, &mut self.dados);
        }
        self.adc.processar(agora, &mut self.dados);
        self.eeprom.processar(agora, &mut self.dados);
        if self.spi.proximo_ciclo() <= agora {
            self.spi_passos(agora);
        }
        if self.twi.proximo_ciclo() <= agora {
            self.twi_passos(agora);
        }
        self.verificar_gatilho_adc(agora);
        self.irq_suja = true;
        self.proximo_sujo = true;
        if self.wdt.processar(agora, &mut self.dados) {
            self.reset_watchdog();
        }
    }

    fn aplicar_efeitos(&mut self) {
        if self.efeitos.is_empty() {
            return;
        }
        let efeitos = std::mem::take(&mut self.efeitos);
        for e in &efeitos {
            self.sobrepor_pino(e.porta as usize, e.pino, e.modo, e.ciclo);
        }
        self.efeitos = efeitos;
        self.efeitos.clear();
    }

    /// Disparo automático do ADC: borda de subida da flag escolhida em ADTS (ADCSRB).
    pub(crate) fn verificar_gatilho_adc(&mut self, ciclo: u64) {
        let a = self.dados[ADCSRA];
        let adts = self.dados[ADCSRB] & 7;
        if a & 0x20 == 0 || adts == 0 {
            self.gatilho_adc = false;
            return;
        }
        let d = &self.dados;
        let flag = match adts {
            1 => d[ACSR] & 0x10 != 0,
            2 => d[EIFR] & 1 != 0,
            3 => d[0x35] & OCFA != 0,
            4 => d[0x35] & TOV != 0,
            5 => d[0x36] & OCFB != 0,
            6 => d[0x36] & TOV != 0,
            _ => d[0x36] & ICF != 0,
        };
        if flag && !self.gatilho_adc {
            self.adc.disparar(ciclo, &mut self.dados);
            self.proximo_sujo = true;
        }
        self.gatilho_adc = flag;
    }

    /// Instrução WDR.
    pub(crate) fn wdt_reiniciar_contagem(&mut self, ciclo: u64) {
        self.wdt.wdr(ciclo, &self.dados);
        self.proximo_sujo = true;
    }

    // ---------- Sono ----------

    /// Instrução SLEEP: dorme se SE estiver ligado, no modo de SMCR.
    pub(crate) fn dormir(&mut self) {
        let smcr = self.dados[SMCR];
        if smcr & 1 == 0 {
            return;
        }
        let modo = (smcr >> 1) & 7;
        self.dormindo = true;
        let md = self.modelo;
        // Vetores que acordam: idle acorda com tudo; os outros só com INT, PCINT, WDT, TWI
        // (e ADC/EEPROM/SPM no modo de redução de ruído).
        let mut acorda = 0u64;
        for (n, v) in md.vetores.iter().enumerate() {
            let ok = match *v {
                TipoVetor::IntExterna(_) => true,
                TipoVetor::EeReady => modo == 1,
                TipoVetor::Flag { flag_reg, .. } => {
                    let r = flag_reg as usize;
                    r == PCIFR
                        || r == WDTCSR
                        || r == TWCR
                        || (modo == 1 && (r == ADCSRA || r == 0x57))
                }
                TipoVetor::Nenhum => false,
            };
            if ok {
                acorda |= 1 << n;
            }
        }
        let (parar_io, partida) = match modo {
            0 => (false, 0),
            1 => (true, 0),
            2 | 3 => (true, PARTIDA_POWER_DOWN),
            6 | 7 => (true, PARTIDA_STANDBY),
            _ => (false, 0), // reservado: trata como idle
        };
        self.mascara_acordar = if parar_io { acorda } else { u64::MAX };
        self.partida = partida;
        if parar_io {
            self.io_parado = true;
            let agora = self.ciclos;
            for i in 0..self.timers.len() {
                self.timers[i].parar_relogio(true, agora, &mut self.dados, &mut self.efeitos);
            }
            self.aplicar_efeitos();
            if modo == 1 {
                // Redução de ruído do ADC: a conversão começa quando a CPU para.
                self.adc.disparar(agora, &mut self.dados);
            }
            self.proximo_sujo = true;
        }
    }

    fn acordar(&mut self) {
        self.dormindo = false;
        // A CPU fica parada 4 ciclos além da partida do oscilador.
        self.ciclos += 4 + self.partida;
        if self.io_parado {
            self.io_parado = false;
            let agora = self.ciclos;
            for i in 0..self.timers.len() {
                self.timers[i].parar_relogio(false, agora, &mut self.dados, &mut self.efeitos);
            }
        }
        self.mascara_acordar = u64::MAX;
        self.partida = 0;
        self.proximo_sujo = true;
    }

    // ---------- Interrupções ----------

    pub(crate) fn recalcular_pendentes(&mut self) {
        self.irq_suja = false;
        let mut p = 0u64;
        for (n, vet) in self.modelo.vetores.iter().enumerate().skip(1) {
            let ativo = match *vet {
                TipoVetor::Flag {
                    flag_reg,
                    flag,
                    hab_reg,
                    hab,
                    ..
                } => {
                    self.dados[flag_reg as usize] & flag != 0
                        && self.dados[hab_reg as usize] & hab != 0
                }
                TipoVetor::EeReady => {
                    self.dados[EECR] & (1 << 3) != 0 && self.dados[EECR] & (1 << 1) == 0
                }
                TipoVetor::IntExterna(i) => {
                    let mascara = 1u8 << i;
                    if self.dados[EIMSK] & mascara == 0 {
                        false
                    } else if self.isc(i) == 0 {
                        // Nível baixo: pede interrupção enquanto o pino estiver em 0.
                        !self.ler_pino(self.modelo.int_ext[i as usize])
                    } else {
                        self.dados[EIFR] & mascara != 0
                    }
                }
                TipoVetor::Nenhum => false,
            };
            if ativo {
                p |= 1 << n;
            }
        }
        self.pendentes = p;
    }

    /// ISCn1:0 da interrupção externa `i` (EICRA para INT0..3, EICRB para INT4..7).
    fn isc(&self, i: u8) -> u8 {
        let reg = if i < 4 { EICRA } else { EICRB };
        (self.dados[reg] >> (2 * (i & 3))) & 3
    }

    fn atender_interrupcao(&mut self) {
        let n = self.pendentes.trailing_zeros() as usize;
        if let TipoVetor::Flag {
            flag_reg,
            flag,
            limpa: true,
            ..
        } = self.modelo.vetores[n]
        {
            self.dados[flag_reg as usize] &= !flag;
        }
        if let TipoVetor::IntExterna(i) = self.modelo.vetores[n] {
            self.dados[EIFR] &= !(1 << i);
        }
        let pc = self.pc;
        self.empilhar_pc(pc);
        self.dados[SREG] &= !FLAG_I;
        self.pc = (n as u32) * 2;
        self.ciclos += if self.pc22 { 5 } else { 4 };
        self.irq_suja = true;
    }

    // ---------- Acesso à memória de dados ----------

    pub(crate) fn ciclo_leitura(&self) -> u64 {
        self.ciclos + self.desloc_leitura as u64
    }

    pub(crate) fn ciclo_escrita(&self) -> u64 {
        self.ciclos + self.desloc_escrita as u64
    }

    /// Registrador de "escrever 1 para agir" (flags e PINx) na faixa de SBI/CBI?
    #[inline]
    pub(crate) fn eh_w1(&self, a: u16) -> bool {
        (0x20..0x40).contains(&a) && self.w1 & (1 << (a - 0x20)) != 0
    }

    /// Leitura pelo caminho das instruções (com efeitos colaterais dos periféricos).
    #[inline]
    pub(crate) fn ler_dados(&mut self, addr: u16) -> u8 {
        let a = addr as usize;
        if a >= self.inicio_sram {
            return if a < self.fim_dados { self.dados[a] } else { 0 };
        }
        if a < 0x20 {
            return self.dados[a];
        }
        self.ler_io(a)
    }

    fn ler_io(&mut self, a: usize) -> u8 {
        match self.mapa_io[a] {
            Io::Timer(i) => {
                let ciclo = self.ciclo_leitura();
                let r = self.timers[i as usize].ler(a, ciclo, &mut self.dados, &mut self.efeitos);
                self.aplicar_efeitos();
                self.irq_suja = true;
                r.unwrap_or(self.dados[a])
            }
            Io::Udr(u) => {
                let v = self.usarts[u as usize].ler_udr(&mut self.dados);
                self.irq_suja = true;
                v
            }
            Io::Spsr => self.ler_spsr(),
            Io::Spdr => self.ler_spdr(),
            _ => self.dados[a],
        }
    }

    /// Escrita pelo caminho das instruções. `mascara` só importa para SBI/CBI em registradores
    /// de "escrever 1 para agir" (flags e PINx).
    #[inline]
    pub(crate) fn escrever_dados(&mut self, addr: u16, v: u8, mascara: u8) {
        let a = addr as usize;
        if a >= self.inicio_sram {
            if a < self.fim_dados {
                self.dados[a] = v;
            }
            return;
        }
        if a < 0x20 {
            self.dados[a] = v;
            return;
        }
        self.escrever_io(a, v, mascara);
    }

    fn escrever_io(&mut self, a: usize, v: u8, mascara: u8) {
        let ciclo = self.ciclo_escrita();
        match self.mapa_io[a] {
            Io::Comum => self.dados[a] = v,
            Io::Pin(p) => {
                // PINx: escrever 1 inverte o bit de PORTx.
                let p = p as usize;
                self.dados[self.end_portas[p][2]] ^= v & mascara;
                self.gpio_escrito(p, ciclo);
            }
            Io::Ddr(p) | Io::Port(p) => {
                self.dados[a] = v;
                self.gpio_escrito(p as usize, ciclo);
            }
            Io::FlagW1 => {
                self.dados[a] &= !v;
                self.irq_suja = true;
                self.verificar_gatilho_adc(ciclo);
            }
            Io::Irq => {
                self.dados[a] = v;
                self.irq_suja = true;
            }
            Io::Eecr => {
                let extra = self.eeprom.escrever_eecr(v, ciclo, &mut self.dados);
                self.ciclos_extras += extra;
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            Io::Adcsra => {
                self.adc.escrever_adcsra(v, ciclo, &mut self.dados);
                self.verificar_gatilho_adc(ciclo);
                self.comparador_atualizar(ciclo);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            Io::AdcMux => {
                self.dados[a] = v;
                self.verificar_gatilho_adc(ciclo);
                self.comparador_atualizar(ciclo);
            }
            Io::Ucsra(u) => {
                self.usarts[u as usize].escrever_ucsra(v, &mut self.dados);
                self.irq_suja = true;
            }
            Io::Ucsrb(u) => {
                self.usarts[u as usize].escrever_ucsrb(v, &mut self.dados);
                self.irq_suja = true;
            }
            Io::Udr(u) => {
                self.usarts[u as usize].escrever_udr(v, ciclo, &mut self.dados);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            Io::Timer(i) => {
                self.timers[i as usize].escrever(a, v, ciclo, &mut self.dados, &mut self.efeitos);
                self.aplicar_efeitos();
                self.verificar_gatilho_adc(ciclo);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            Io::Spcr => self.escrever_spcr(v, ciclo),
            Io::Spsr => {
                // Só SPI2X é gravável.
                self.dados[a] = (self.dados[a] & !1) | (v & 1);
            }
            Io::Spdr => self.escrever_spdr(v, ciclo),
            Io::Twcr => self.escrever_twcr(v, ciclo),
            Io::Twdr => self.escrever_twdr(v),
            Io::Twsr => {
                // Só TWPS1:0 são graváveis; o status é do hardware.
                self.dados[a] = (self.dados[a] & 0xF8) | (v & 3);
            }
            Io::Acsr => self.escrever_acsr(v, ciclo),
            Io::Wdtcsr => {
                self.wdt.escrever(v, ciclo, &mut self.dados);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            Io::Mcusr => {
                // As flags de reset só se apagam (escrevendo 0).
                self.dados[a] &= v;
                self.wdt.ajustar_wde(&mut self.dados);
            }
        }
    }

    /// Empilha o PC (palavras) como o hardware: byte baixo em SP, depois os mais altos.
    pub(crate) fn empilhar_pc(&mut self, pc: u32) {
        let sp = self.sp();
        self.escrever_pilha(sp, pc as u8);
        self.escrever_pilha(sp.wrapping_sub(1), (pc >> 8) as u8);
        if self.pc22 {
            self.escrever_pilha(sp.wrapping_sub(2), (pc >> 16) as u8);
            self.definir_sp(sp.wrapping_sub(3));
        } else {
            self.definir_sp(sp.wrapping_sub(2));
        }
    }

    pub(crate) fn desempilhar_pc(&mut self) -> u32 {
        let n = if self.pc22 { 3 } else { 2 };
        let sp = self.sp().wrapping_add(n);
        self.definir_sp(sp);
        let mut pc = 0u32;
        for i in (0..n).rev() {
            pc = (pc << 8) | self.ler_pilha(sp.wrapping_sub(i)) as u32;
        }
        pc & self.mascara_pc
    }

    #[inline]
    pub(crate) fn ler_pilha(&self, addr: u16) -> u8 {
        let a = addr as usize;
        if a < self.fim_dados {
            self.dados[a]
        } else {
            0
        }
    }

    #[inline]
    pub(crate) fn escrever_pilha(&mut self, addr: u16, v: u8) {
        let a = addr as usize;
        if a < self.fim_dados {
            self.dados[a] = v;
        }
    }

    #[inline]
    pub(crate) fn definir_sp(&mut self, sp: u16) {
        self.dados[SPL] = sp as u8;
        self.dados[SPH] = (sp >> 8) as u8;
    }

    // ---------- GPIO ----------

    /// PORTx/DDRx/PINx ou uma sobreposição mudou: recalcula o que a porta dirige.
    pub(crate) fn gpio_escrito(&mut self, p: usize, ciclo: u64) {
        let [_, end_ddr, end_port] = self.end_portas[p];
        let port = self.dados[end_port];
        let ddr = self.dados[end_ddr];
        let e = &mut self.portas[p];
        let mut val = (port & e.ov_mascara) | e.ov_valor;
        val = (val & !e.per_valor_m) | (e.per_valor & e.per_valor_m);
        let ddr_ef = (ddr & !e.per_ddr_m) | (e.per_ddr & e.per_ddr_m);
        let novo = (val & ddr_ef) | (port & !ddr_ef);
        if novo != e.ultimo_valor || ddr_ef != e.ultimo_ddr {
            let anterior = e.ultimo_valor;
            e.ultimo_valor = novo;
            e.ultimo_ddr = ddr_ef;
            if self.eventos.len() < LIMITE_EVENTOS {
                self.eventos.push(EventoGpio {
                    ciclo,
                    porta: self.modelo.portas[p].letra,
                    valor: novo,
                    anterior,
                    ddr: ddr_ef,
                });
            } else {
                self.eventos_perdidos += 1;
            }
        }
        self.atualizar_pin(p, ciclo);
    }

    /// Recalcula PINx (o que os pinos "leem") e dispara as interrupções de pino.
    fn atualizar_pin(&mut self, p: usize, ciclo: u64) {
        let [end_pin, _, end_port] = self.end_portas[p];
        let port = self.dados[end_port];
        let e = &mut self.portas[p];
        let ddr = e.ultimo_ddr;
        let entrada = (e.ext_valor & e.ext_ativo) | (port & !e.ext_ativo);
        let novo = (entrada & !ddr) | (e.ultimo_valor & ddr);
        self.dados[end_pin] = novo;
        let velho = e.ultimo_pin;
        if novo != velho {
            e.ultimo_pin = novo;
            let mudou = novo ^ velho;
            self.irq_suja = true;
            let especiais = mudou & self.tem_funcao[p];
            if especiais != 0 {
                for bit in 0..8u8 {
                    if especiais & (1 << bit) != 0 {
                        self.pino_mudou(p, bit, novo & (1 << bit) != 0, ciclo);
                    }
                }
            }
        }
    }

    fn pino_mudou(&mut self, p: usize, bit: u8, nivel: bool, ciclo: u64) {
        let f = self.funcoes[p][bit as usize];
        // Interrupção externa INTn: borda grava a flag (precisa do relógio de E/S).
        if f.int_ext >= 0 && !self.io_parado {
            let i = f.int_ext as u8;
            let dispara = match self.isc(i) {
                1 => true,
                2 => !nivel,
                3 => nivel,
                _ => false,
            };
            if dispara {
                self.dados[EIFR] |= 1 << i;
                if i == 0 {
                    self.verificar_gatilho_adc(ciclo);
                }
            }
        }
        // Mudança de pino: PCMSKn habilita o pino; a flag PCIFn sobe (funciona dormindo).
        if f.pcint >= 0 {
            let g = (f.pcint / 8) as usize;
            if self.dados[PCMSK[g]] & (1 << (f.pcint % 8)) != 0 {
                self.dados[PCIFR] |= 1 << g;
            }
        }
        // Clock externo dos timers (Tn).
        if f.timer_t >= 0 {
            let t = f.timer_t as usize;
            self.timers[t].borda_externa(nivel, ciclo, &mut self.dados, &mut self.efeitos);
            self.aplicar_efeitos();
            self.proximo_sujo = true;
        }
        // Captura de entrada (ICPn), se o comparador não estiver no lugar (ACIC, só no Timer1).
        if f.timer_icp >= 0 {
            let t = f.timer_icp as usize;
            let acic = t == 1 && self.dados[ACSR] & 0x04 != 0;
            if !acic && self.timers[t].borda_captura(&self.dados, nivel) {
                self.capturar(t, ciclo);
            }
        }
    }

    /// Captura de entrada no timer `t`.
    pub(crate) fn capturar(&mut self, t: usize, ciclo: u64) {
        self.timers[t].capturar(ciclo, &mut self.dados, &mut self.efeitos);
        self.aplicar_efeitos();
        self.verificar_gatilho_adc(ciclo);
        self.irq_suja = true;
        self.proximo_sujo = true;
    }

    /// Um timer mexe no pino de comparação (OCnA/OCnB/OCnC).
    fn sobrepor_pino(&mut self, p: usize, pino: u8, modo: Override, ciclo: u64) {
        let mascara = 1u8 << pino;
        let port = self.dados[self.end_portas[p][2]];
        let e = &mut self.portas[p];
        match modo {
            Override::Nenhum => {
                e.ov_mascara |= mascara;
                e.ov_valor &= !mascara;
            }
            _ => {
                e.ov_mascara &= !mascara;
                match modo {
                    Override::Habilitar => {
                        e.ov_valor &= !mascara;
                        e.ov_valor |= port & mascara;
                    }
                    Override::Set => e.ov_valor |= mascara,
                    Override::Clear => e.ov_valor &= !mascara,
                    Override::Toggle => e.ov_valor ^= mascara,
                    Override::Nenhum => {}
                }
            }
        }
        self.gpio_escrito(p, ciclo);
    }

    /// Um periférico (SPI, TWI) passa a dirigir o valor do pino (`Some`) ou o devolve (`None`).
    pub(crate) fn periferico_valor(&mut self, (p, b): PinoChip, nivel: Option<bool>, ciclo: u64) {
        let m = 1u8 << b;
        let e = &mut self.portas[p as usize];
        let (am, av) = (e.per_valor_m, e.per_valor);
        match nivel {
            Some(n) => {
                e.per_valor_m |= m;
                if n {
                    e.per_valor |= m;
                } else {
                    e.per_valor &= !m;
                }
            }
            None => {
                e.per_valor_m &= !m;
                e.per_valor &= !m;
            }
        }
        if (am, av) != (e.per_valor_m, e.per_valor) {
            self.gpio_escrito(p as usize, ciclo);
        }
    }

    /// Saída de dreno aberto (TWI): `Some(true)` puxa a linha para 0, `Some(false)` solta, `None`
    /// devolve o pino à GPIO.
    pub(crate) fn periferico_dreno(&mut self, (p, b): PinoChip, puxar: Option<bool>, ciclo: u64) {
        let m = 1u8 << b;
        let e = &mut self.portas[p as usize];
        let antes = (e.per_valor_m, e.per_valor, e.per_ddr_m, e.per_ddr);
        match puxar {
            Some(puxa) => {
                e.per_valor_m |= m;
                e.per_valor &= !m;
                e.per_ddr_m |= m;
                if puxa {
                    e.per_ddr |= m;
                } else {
                    e.per_ddr &= !m;
                }
            }
            None => {
                e.per_valor_m &= !m;
                e.per_ddr_m &= !m;
                e.per_ddr &= !m;
            }
        }
        if antes != (e.per_valor_m, e.per_valor, e.per_ddr_m, e.per_ddr) {
            self.gpio_escrito(p as usize, ciclo);
        }
    }

    /// Nível que o pino lê agora (bit de PINx).
    pub(crate) fn ler_pino(&self, (p, b): PinoChip) -> bool {
        self.dados[self.end_portas[p as usize][0]] & (1 << b) != 0
    }

    /// Retira os eventos de GPIO acumulados, em ordem de ciclo.
    pub fn eventos_gpio(&mut self) -> Vec<EventoGpio> {
        self.sincronizar();
        let mut v = std::mem::take(&mut self.eventos);
        v.sort_by_key(|e| e.ciclo);
        v
    }

    /// Eventos de GPIO descartados porque ninguém os retirou (fila cheia).
    pub fn eventos_perdidos(&self) -> u64 {
        self.eventos_perdidos
    }

    fn indice(&self, porta: Porta) -> Option<usize> {
        self.modelo.indice_porta(porta)
    }

    /// Estado elétrico do pino, como o circuito de fora o enxerga.
    pub fn estado_pino(&self, porta: Porta, pino: u8) -> EstadoPino {
        let Some(p) = self.indice(porta) else {
            return EstadoPino::Entrada;
        };
        let m = 1u8 << (pino & 7);
        let e = &self.portas[p];
        if e.ultimo_ddr & m != 0 {
            if e.ultimo_valor & m != 0 {
                EstadoPino::Alto
            } else {
                EstadoPino::Baixo
            }
        } else if e.ultimo_valor & m != 0 {
            EstadoPino::EntradaPullUp
        } else {
            EstadoPino::Entrada
        }
    }

    /// Nível lido no pino (o que o registrador PINx mostra).
    pub fn nivel_pino(&self, porta: Porta, pino: u8) -> bool {
        self.indice(porta)
            .is_some_and(|p| self.ler_pino((p as u8, pino & 7)))
    }

    /// Liga o circuito de fora ao pino: `Some(nivel)` força o nível; `None` solta (pino flutuando,
    /// que lê o pull-up se estiver ligado). Porta que o chip não tem é ignorada.
    pub fn definir_pino(&mut self, porta: Porta, pino: u8, nivel: Option<bool>) {
        let Some(p) = self.indice(porta) else {
            return;
        };
        let m = 1u8 << (pino & 7);
        let e = &mut self.portas[p];
        match nivel {
            Some(true) => {
                e.ext_ativo |= m;
                e.ext_valor |= m;
            }
            Some(false) => {
                e.ext_ativo |= m;
                e.ext_valor &= !m;
            }
            None => {
                e.ext_ativo &= !m;
                e.ext_valor &= !m;
            }
        }
        let ciclo = self.ciclos;
        self.atualizar_pin(p, ciclo);
    }

    // ---------- Serial ----------

    /// Manda bytes para a entrada RX da UART0 (o outro lado da linha).
    pub fn serial_receber(&mut self, bytes: &[u8]) {
        self.serial_receber_em(0, bytes);
    }

    /// Manda bytes para a entrada RX da USART `n` (0 a 3 no ATmega2560). USART inexistente é
    /// ignorada.
    pub fn serial_receber_em(&mut self, n: usize, bytes: &[u8]) {
        let agora = self.ciclos;
        if let Some(u) = self.usarts.get_mut(n) {
            u.receber(bytes, agora, &self.dados);
            self.proximo_sujo = true;
        }
    }

    /// Retira os bytes que o firmware enviou pela UART0, datados no fim do último bit.
    pub fn serial_saida(&mut self) -> Vec<ByteSerial> {
        self.serial_saida_de(0)
    }

    /// Como `serial_saida`, para a USART `n`.
    pub fn serial_saida_de(&mut self, n: usize) -> Vec<ByteSerial> {
        self.sincronizar();
        self.usarts
            .get_mut(n)
            .map(|u| std::mem::take(&mut u.saida))
            .unwrap_or_default()
    }

    /// Como `serial_saida`, só os bytes (texto).
    pub fn serial_texto(&mut self) -> Vec<u8> {
        self.serial_texto_de(0)
    }

    /// Como `serial_texto`, para a USART `n`.
    pub fn serial_texto_de(&mut self, n: usize) -> Vec<u8> {
        self.serial_saida_de(n)
            .into_iter()
            .map(|b| b.byte)
            .collect()
    }

    /// Baud rate que o firmware configurou na UART0.
    pub fn baud_serial(&self) -> u32 {
        self.baud_serial_de(0)
    }

    /// Baud rate da USART `n` (0 se não existe).
    pub fn baud_serial_de(&self, n: usize) -> u32 {
        self.usarts
            .get(n)
            .map_or(0, |u| u.baud(&self.dados, self.freq))
    }

    /// Quantas USARTs o chip tem.
    pub fn quantas_usarts(&self) -> usize {
        self.usarts.len()
    }

    // ---------- ADC e comparador ----------

    /// Tensão (V) no canal ADC0..ADC7 (ADC0..ADC15 no ATmega2560).
    pub fn adc_definir_canal(&mut self, canal: usize, tensao: f32) {
        if canal < self.modelo.canais_adc() {
            self.adc.canais[canal] = tensao;
            let ciclo = self.ciclos;
            self.comparador_atualizar(ciclo);
        }
    }

    /// Tensões de AVCC e AREF (padrão 5 V).
    pub fn adc_definir_referencias(&mut self, avcc: f32, aref: f32) {
        self.adc.avcc = avcc;
        self.adc.aref = aref;
    }

    // ---------- SPI e TWI ----------

    /// Liga um dispositivo SPI por byte: recebe o que o mestre mandou (MOSI) e devolve o byte
    /// que volta (MISO) na mesma transferência. Sem dispositivo (`None`), o MISO é lido do pino.
    pub fn spi_conectar(&mut self, dispositivo: Option<Box<dyn FnMut(u8) -> u8 + Send>>) {
        self.spi.dispositivo = dispositivo;
    }

    /// Retira o registro das transferências SPI feitas como mestre.
    pub fn spi_transferencias(&mut self) -> Vec<TransferenciaSpi> {
        self.sincronizar();
        std::mem::take(&mut self.spi.log)
    }

    /// Liga um escravo I2C por byte ao barramento do TWI. Ele responde junto com o que estiver
    /// ligado nos pinos SDA/SCL (o ACK de qualquer um dos dois vale).
    pub fn i2c_conectar(&mut self, escravo: Box<dyn EscravoI2c + Send>) {
        self.twi.escravos.push(escravo);
    }

    /// Retira o registro do que o TWI fez como mestre (START, endereço, bytes, STOP).
    pub fn eventos_i2c(&mut self) -> Vec<EventoI2c> {
        self.sincronizar();
        std::mem::take(&mut self.twi.log)
    }

    /// Pinos SCL e SDA do TWI.
    pub fn pinos_i2c(&self) -> [(Porta, u8); 2] {
        self.modelo
            .twi
            .map(|(p, b)| (self.modelo.portas[p as usize].letra, b))
    }

    /// Pinos AIN0 e AIN1 do comparador analógico.
    pub fn pinos_comparador(&self) -> [(Porta, u8); 2] {
        self.modelo
            .ain
            .map(|(p, b)| (self.modelo.portas[p as usize].letra, b))
    }

    /// Pinos SS, SCK, MOSI e MISO do SPI.
    pub fn pinos_spi(&self) -> [(Porta, u8); 4] {
        self.modelo
            .spi
            .map(|(p, b)| (self.modelo.portas[p as usize].letra, b))
    }
}
