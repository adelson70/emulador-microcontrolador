//! O ATmega328P inteiro: memória, periféricos, interrupções e a API pública.
//!
//! A estrutura do núcleo (espaço de dados com registradores e E/S mapeados, flash em palavras de
//! 16 bits, tabela de vetores) segue o avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES). Aqui
//! as interrupções pendentes saem direto dos bits de flag e de habilitação (como no chip) e
//! os periféricos avisam o relógio quando precisam ser atendidos (`proximo_evento`).

use crate::adc::Adc;
use crate::eeprom::Eeprom;
use crate::gpio::*;
use crate::hex::{ler_hex, ErroHex};
use crate::regs::*;
use crate::timer::*;
use crate::usart::{ByteSerial, Usart};
use std::time::Duration;

/// Erro ao carregar um programa na flash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroCarga {
    Hex(ErroHex),
    /// O programa não cabe nos 32 KB da flash.
    GrandeDemais {
        bytes: usize,
    },
}

impl std::fmt::Display for ErroCarga {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroCarga::Hex(e) => write!(f, "{e}"),
            ErroCarga::GrandeDemais { bytes } => {
                write!(
                    f,
                    "programa de {bytes} bytes não cabe na flash de 32768 bytes"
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

/// Onde está o bit de flag e o de habilitação de cada vetor.
struct Vetor {
    flag_reg: u16,
    flag_mascara: u8,
    hab_reg: u16,
    hab_mascara: u8,
    /// O hardware zera a flag quando a interrupção é atendida.
    limpa: bool,
}

const fn v(flag_reg: u16, flag_mascara: u8, hab_reg: u16, hab_mascara: u8, limpa: bool) -> Vetor {
    Vetor {
        flag_reg,
        flag_mascara,
        hab_reg,
        hab_mascara,
        limpa,
    }
}

/// Tabela dos 26 vetores do ATmega328P (índice = número do vetor).
const VETORES: [Vetor; NUM_VETORES] = [
    v(0, 0, 0, 0, false), // 0 RESET (não é interrupção mascarável)
    v(EIFR as u16, 1, EIMSK as u16, 1, true), // 1 INT0
    v(EIFR as u16, 2, EIMSK as u16, 2, true), // 2 INT1
    v(PCIFR as u16, 1, PCICR as u16, 1, true), // 3 PCINT0
    v(PCIFR as u16, 2, PCICR as u16, 2, true), // 4 PCINT1
    v(PCIFR as u16, 4, PCICR as u16, 4, true), // 5 PCINT2
    v(0x60, 0x80, 0x60, 0x40, true), // 6 WDT
    v(0x37, OCFA, 0x70, OCFA, true), // 7 TIMER2 COMPA
    v(0x37, OCFB, 0x70, OCFB, true), // 8 TIMER2 COMPB
    v(0x37, TOV, 0x70, TOV, true), // 9 TIMER2 OVF
    v(0x36, 0x20, 0x6F, 0x20, true), // 10 TIMER1 CAPT
    v(0x36, OCFA, 0x6F, OCFA, true), // 11 TIMER1 COMPA
    v(0x36, OCFB, 0x6F, OCFB, true), // 12 TIMER1 COMPB
    v(0x36, TOV, 0x6F, TOV, true), // 13 TIMER1 OVF
    v(0x35, OCFA, 0x6E, OCFA, true), // 14 TIMER0 COMPA
    v(0x35, OCFB, 0x6E, OCFB, true), // 15 TIMER0 COMPB
    v(0x35, TOV, 0x6E, TOV, true), // 16 TIMER0 OVF
    v(0x4D, 0x80, 0x4C, 0x80, false), // 17 SPI STC
    v(UCSR0A as u16, 0x80, UCSR0B as u16, 0x80, false), // 18 USART RX
    v(UCSR0A as u16, 0x20, UCSR0B as u16, 0x20, false), // 19 USART UDRE
    v(UCSR0A as u16, 0x40, UCSR0B as u16, 0x40, true), // 20 USART TX
    v(ADCSRA as u16, 0x10, ADCSRA as u16, 0x08, true), // 21 ADC
    v(0, 0, 0, 0, false), // 22 EE READY (tratado à parte)
    v(0x50, 0x10, 0x50, 0x08, true), // 23 ANALOG COMP
    v(0xBC, 0x80, 0xBC, 0x01, false), // 24 TWI
    v(0x57, 0x80, 0x57, 0x80, true), // 25 SPM READY
];

/// Tamanho máximo da fila de eventos de GPIO sem ninguém consumir.
const LIMITE_EVENTOS: usize = 1 << 20;

/// O microcontrolador ATmega328P (Arduino Uno/Nano).
pub struct Atmega328p {
    pub(crate) dados: Box<[u8; TAM_DADOS]>,
    pub(crate) flash: Vec<u16>,
    pub(crate) pc: u32,
    pub(crate) ciclos: u64,
    pub(crate) instrucoes: u64,
    pub(crate) desconhecidas: u64,
    freq: u32,
    pub(crate) pendentes: u32,
    pub(crate) irq_suja: bool,
    pub(crate) irq_adiada: bool,
    pub(crate) dormindo: bool,
    proximo_evento: u64,
    proximo_sujo: bool,
    /// Ciclos de CPU em que o acesso de memória da instrução em curso efetiva (leitura).
    pub(crate) desloc_leitura: u8,
    /// Idem para escrita.
    pub(crate) desloc_escrita: u8,
    pub(crate) ciclos_extras: u32,
    portas: [EstadoPorta; 3],
    timers: [Timer; 3],
    usart: Usart,
    adc: Adc,
    eeprom: Eeprom,
    eventos: Vec<EventoGpio>,
    eventos_perdidos: u64,
    efeitos: Vec<EfeitoPino>,
}

impl Default for Atmega328p {
    fn default() -> Self {
        Self::novo()
    }
}

impl Atmega328p {
    /// ATmega328P a 16 MHz (Arduino Uno/Nano).
    pub fn novo() -> Self {
        Self::com_frequencia(16_000_000)
    }

    /// ATmega328P com outra frequência de clock (Hz).
    pub fn com_frequencia(freq: u32) -> Self {
        let mut m = Atmega328p {
            dados: Box::new([0; TAM_DADOS]),
            flash: vec![0xFFFF; FLASH_PALAVRAS],
            pc: 0,
            ciclos: 0,
            instrucoes: 0,
            desconhecidas: 0,
            freq,
            pendentes: 0,
            irq_suja: false,
            irq_adiada: false,
            dormindo: false,
            proximo_evento: u64::MAX,
            proximo_sujo: true,
            desloc_leitura: 0,
            desloc_escrita: 0,
            ciclos_extras: 0,
            portas: [
                EstadoPorta::nova(),
                EstadoPorta::nova(),
                EstadoPorta::nova(),
            ],
            timers: [
                Timer::novo(&CFG_TIMER0),
                Timer::novo(&CFG_TIMER1),
                Timer::novo(&CFG_TIMER2),
            ],
            usart: Usart::nova(),
            adc: Adc::novo(),
            eeprom: Eeprom::nova(freq),
            eventos: Vec::new(),
            eventos_perdidos: 0,
            efeitos: Vec::new(),
        };
        m.reiniciar();
        m
    }

    /// Reinicia CPU e periféricos. Flash, EEPROM e o que está ligado nos pinos de fora ficam.
    pub fn reiniciar(&mut self) {
        let ext: Vec<(u8, u8)> = self
            .portas
            .iter()
            .map(|p| (p.ext_valor, p.ext_ativo))
            .collect();
        self.dados.fill(0);
        self.pc = 0;
        self.ciclos = 0;
        self.instrucoes = 0;
        self.pendentes = 0;
        self.irq_suja = false;
        self.irq_adiada = false;
        self.dormindo = false;
        self.ciclos_extras = 0;
        self.eventos.clear();
        self.efeitos.clear();
        for (p, (v, a)) in self.portas.iter_mut().zip(ext) {
            *p = EstadoPorta::nova();
            p.ext_valor = v;
            p.ext_ativo = a;
        }
        for t in &mut self.timers {
            t.reiniciar();
        }
        self.usart.reiniciar(&mut self.dados);
        self.adc.reiniciar();
        self.eeprom.reiniciar();
        let sp = FIM_SRAM;
        self.dados[SPL] = sp as u8;
        self.dados[SPH] = (sp >> 8) as u8;
        for p in 0..3 {
            self.atualizar_pin(p, 0);
        }
        self.proximo_sujo = true;
    }

    // ---------- Informações ----------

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

    /// Instruções que o ATmega328P não tem (opcodes inexistentes); executam como NOP.
    pub fn instrucoes_desconhecidas(&self) -> u64 {
        self.desconhecidas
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
        self.dados.get(addr as usize).copied().unwrap_or(0)
    }

    /// Escreve direto no espaço de dados (para montar estados de teste), sem passar pelos periféricos.
    pub fn poke_dados(&mut self, addr: u16, v: u8) {
        if let Some(b) = self.dados.get_mut(addr as usize) {
            *b = v;
        }
    }

    pub fn dormindo(&self) -> bool {
        self.dormindo
    }

    /// Valor atual do contador de um timer (0, 1 ou 2), sem efeito colateral.
    pub fn contador_timer(&self, timer: usize) -> u16 {
        self.timers[timer].contador()
    }

    // ---------- Carga de programa ----------

    pub fn flash(&self) -> &[u16] {
        &self.flash
    }

    /// Carrega bytes (little-endian, como no .bin) a partir do endereço 0 e reinicia.
    pub fn carregar_binario(&mut self, bytes: &[u8]) -> Result<(), ErroCarga> {
        if bytes.len() > FLASH_PALAVRAS * 2 {
            return Err(ErroCarga::GrandeDemais { bytes: bytes.len() });
        }
        self.flash.fill(0xFFFF);
        self.escrever_flash_bytes(0, bytes);
        self.reiniciar();
        Ok(())
    }

    /// Carrega um arquivo Intel HEX e reinicia. Devolve quantos bytes de programa entraram.
    pub fn carregar_hex(&mut self, texto: &str) -> Result<usize, ErroCarga> {
        let blocos = ler_hex(texto, FLASH_PALAVRAS * 2)?;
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
            if self.pendentes != 0 {
                self.dormindo = false;
            } else {
                // Dorme até o próximo evento (ou até o limite pedido).
                let mut alvo = self.proximo_evento.min(limite).max(self.ciclos + 1);
                if alvo == u64::MAX {
                    alvo = self.ciclos + 1;
                }
                self.ciclos = alvo;
                return (self.ciclos - antes) as u32;
            }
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
        p = p.min(self.usart.proximo_ciclo());
        p = p.min(self.adc.proximo_ciclo());
        p = p.min(self.eeprom.proximo_ciclo());
        self.proximo_evento = p;
        self.proximo_sujo = false;
    }

    fn processar_eventos(&mut self) {
        let agora = self.ciclos;
        for i in 0..3 {
            self.timers[i].sincronizar(agora, &mut self.dados, &mut self.efeitos);
        }
        self.aplicar_efeitos();
        self.usart.processar(agora, &mut self.dados);
        self.adc.processar(agora, &mut self.dados);
        self.eeprom.processar(agora, &mut self.dados);
        self.irq_suja = true;
        self.proximo_sujo = true;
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

    // ---------- Interrupções ----------

    pub(crate) fn recalcular_pendentes(&mut self) {
        self.irq_suja = false;
        let mut p = 0u32;
        for (n, vet) in VETORES.iter().enumerate().skip(1) {
            let ativo = match n {
                VET_EE_READY => {
                    self.dados[EECR] & (1 << 3) != 0 && self.dados[EECR] & (1 << 1) == 0
                }
                VET_INT0 | VET_INT1 => {
                    let i = n - VET_INT0;
                    let mascara = 1u8 << i;
                    let habilitada = self.dados[EIMSK] & mascara != 0;
                    let isc = (self.dados[EICRA] >> (2 * i)) & 3;
                    if isc == 0 {
                        // Nível baixo: pede interrupção enquanto o pino estiver em 0.
                        habilitada && self.dados[PIN[2]] & (4 << i) == 0
                    } else {
                        habilitada && self.dados[EIFR] & mascara != 0
                    }
                }
                _ => {
                    vet.flag_mascara != 0
                        && self.dados[vet.flag_reg as usize] & vet.flag_mascara != 0
                        && self.dados[vet.hab_reg as usize] & vet.hab_mascara != 0
                }
            };
            if ativo {
                p |= 1 << n;
            }
        }
        self.pendentes = p;
    }

    fn atender_interrupcao(&mut self) {
        let n = self.pendentes.trailing_zeros() as usize;
        let vet = &VETORES[n];
        if vet.limpa && vet.flag_mascara != 0 {
            self.dados[vet.flag_reg as usize] &= !vet.flag_mascara;
        }
        let pc = self.pc;
        self.empilhar_pc(pc);
        self.dados[SREG] &= !FLAG_I;
        self.pc = (n as u32) * 2;
        self.ciclos += 4;
        self.irq_suja = true;
    }

    // ---------- Acesso à memória de dados ----------

    pub(crate) fn ciclo_leitura(&self) -> u64 {
        self.ciclos + self.desloc_leitura as u64
    }

    pub(crate) fn ciclo_escrita(&self) -> u64 {
        self.ciclos + self.desloc_escrita as u64
    }

    /// Leitura pelo caminho das instruções (com efeitos colaterais dos periféricos).
    #[inline]
    pub(crate) fn ler_dados(&mut self, addr: u16) -> u8 {
        let a = addr as usize;
        if a >= INICIO_SRAM {
            return self.dados.get(a).copied().unwrap_or(0);
        }
        if a < 0x20 {
            return self.dados[a];
        }
        self.ler_io(a)
    }

    fn ler_io(&mut self, a: usize) -> u8 {
        match a {
            0x35..=0x37 | 0x46 | 0x84 | 0x85 | 0xB2 => {
                let ciclo = self.ciclo_leitura();
                let i = timer_do_endereco(a).unwrap_or(0);
                let r = self.timers[i].ler(a, ciclo, &mut self.dados, &mut self.efeitos);
                self.aplicar_efeitos();
                self.irq_suja = true;
                r.unwrap_or(self.dados[a])
            }
            UDR0 => {
                let v = self.usart.ler_udr(&mut self.dados);
                self.irq_suja = true;
                v
            }
            _ => self.dados[a],
        }
    }

    /// Escrita pelo caminho das instruções. `mascara` só importa para SBI/CBI em registradores
    /// de "escrever 1 para agir" (flags e PINx).
    #[inline]
    pub(crate) fn escrever_dados(&mut self, addr: u16, v: u8, mascara: u8) {
        let a = addr as usize;
        if a >= INICIO_SRAM {
            if a < TAM_DADOS {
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
        match a {
            0x23 | 0x26 | 0x29 => {
                // PINx: escrever 1 inverte o bit de PORTx.
                let p = (a - 0x23) / 3;
                self.dados[PORT[p]] ^= v & mascara;
                self.gpio_escrito(p, ciclo);
            }
            0x24 | 0x27 | 0x2A => {
                let p = (a - 0x24) / 3;
                self.dados[a] = v;
                self.gpio_escrito(p, ciclo);
            }
            0x25 | 0x28 | 0x2B => {
                let p = (a - 0x25) / 3;
                self.dados[a] = v;
                self.gpio_escrito(p, ciclo);
            }
            PCIFR | EIFR => {
                self.dados[a] &= !v;
                self.irq_suja = true;
            }
            EIMSK | PCICR | EICRA | 0x6B | 0x6C | 0x6D => {
                self.dados[a] = v;
                self.irq_suja = true;
            }
            EECR => {
                let extra = self.eeprom.escrever_eecr(v, ciclo, &mut self.dados);
                self.ciclos_extras += extra;
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            ADCSRA => {
                self.adc.escrever_adcsra(v, ciclo, &mut self.dados);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            UCSR0A => {
                self.usart.escrever_ucsra(v, &mut self.dados);
                self.irq_suja = true;
            }
            UCSR0B => {
                self.usart.escrever_ucsrb(v, &mut self.dados);
                self.irq_suja = true;
            }
            UDR0 => {
                self.usart.escrever_udr(v, ciclo, &mut self.dados);
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            0x35..=0x37 | 0x44..=0x48 | 0x6E..=0x70 | 0x80..=0x8B | 0xB0..=0xB4 => {
                let i = timer_do_endereco(a).unwrap_or(0);
                self.timers[i].escrever(a, v, ciclo, &mut self.dados, &mut self.efeitos);
                self.aplicar_efeitos();
                self.irq_suja = true;
                self.proximo_sujo = true;
            }
            _ => self.dados[a] = v,
        }
    }

    /// Empilha o PC (palavras) como o hardware: byte baixo em SP, alto em SP-1.
    pub(crate) fn empilhar_pc(&mut self, pc: u32) {
        let sp = self.sp();
        self.escrever_pilha(sp, pc as u8);
        self.escrever_pilha(sp.wrapping_sub(1), (pc >> 8) as u8);
        self.definir_sp(sp.wrapping_sub(2));
    }

    pub(crate) fn desempilhar_pc(&mut self) -> u32 {
        let sp = self.sp().wrapping_add(2);
        self.definir_sp(sp);
        let alto = self
            .dados
            .get(sp.wrapping_sub(1) as usize)
            .copied()
            .unwrap_or(0);
        let baixo = self.dados.get(sp as usize).copied().unwrap_or(0);
        (((alto as u32) << 8) | baixo as u32) & (FLASH_PALAVRAS as u32 - 1)
    }

    #[inline]
    pub(crate) fn escrever_pilha(&mut self, addr: u16, v: u8) {
        if let Some(b) = self.dados.get_mut(addr as usize) {
            *b = v;
        }
    }

    #[inline]
    pub(crate) fn definir_sp(&mut self, sp: u16) {
        self.dados[SPL] = sp as u8;
        self.dados[SPH] = (sp >> 8) as u8;
    }

    // ---------- GPIO ----------

    /// PORTx/DDRx/PINx foi escrito: recalcula o que a porta dirige.
    fn gpio_escrito(&mut self, p: usize, ciclo: u64) {
        let port = self.dados[PORT[p]];
        let ddr = self.dados[DDR[p]];
        let e = &mut self.portas[p];
        let novo = (((port & e.ov_mascara) | e.ov_valor) & ddr) | (port & !ddr);
        if novo != e.ultimo_valor || ddr != e.ultimo_ddr {
            let anterior = e.ultimo_valor;
            e.ultimo_valor = novo;
            e.ultimo_ddr = ddr;
            if self.eventos.len() < LIMITE_EVENTOS {
                self.eventos.push(EventoGpio {
                    ciclo,
                    porta: Porta::do_indice(p),
                    valor: novo,
                    anterior,
                    ddr,
                });
            } else {
                self.eventos_perdidos += 1;
            }
        }
        self.atualizar_pin(p, ciclo);
    }

    /// Recalcula PINx (o que os pinos "leem") e dispara as interrupções de pino.
    fn atualizar_pin(&mut self, p: usize, ciclo: u64) {
        let ddr = self.dados[DDR[p]];
        let port = self.dados[PORT[p]];
        let e = &mut self.portas[p];
        let entrada = (e.ext_valor & e.ext_ativo) | (port & !e.ext_ativo);
        let novo = (entrada & !ddr) | (e.ultimo_valor & ddr);
        self.dados[PIN[p]] = novo;
        let velho = e.ultimo_pin;
        if novo != velho {
            e.ultimo_pin = novo;
            let mudou = novo ^ velho;
            for bit in 0..8u8 {
                if mudou & (1 << bit) != 0 {
                    self.pino_mudou(p, bit, novo & (1 << bit) != 0, ciclo);
                }
            }
        }
    }

    fn pino_mudou(&mut self, p: usize, bit: u8, nivel: bool, ciclo: u64) {
        self.irq_suja = true;
        // Interrupção externa INT0 (PD2) e INT1 (PD3): borda grava a flag.
        if p == 2 && (bit == 2 || bit == 3) {
            let i = bit - 2;
            let isc = (self.dados[EICRA] >> (2 * i)) & 3;
            let dispara = match isc {
                1 => true,
                2 => !nivel,
                3 => nivel,
                _ => false,
            };
            if dispara {
                self.dados[EIFR] |= 1 << i;
            }
        }
        // Mudança de pino: PCMSKx habilita o pino; a flag PCIFx sobe.
        if self.dados[PCMSK[p]] & (1 << bit) != 0 {
            self.dados[PCIFR] |= 1 << p;
        }
        // Clock externo dos timers 0 (T0 = PD4) e 1 (T1 = PD5).
        if p == 2 && (bit == 4 || bit == 5) {
            let t = (bit - 4) as usize;
            self.timers[t].borda_externa(nivel, ciclo, &mut self.dados, &mut self.efeitos);
            self.aplicar_efeitos();
            self.proximo_sujo = true;
        }
    }

    /// Um timer mexe no pino de comparação (OCnA/OCnB).
    fn sobrepor_pino(&mut self, p: usize, pino: u8, modo: Override, ciclo: u64) {
        let mascara = 1u8 << pino;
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
                        e.ov_valor |= self.dados[PORT[p]] & mascara;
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

    /// Estado elétrico do pino, como o circuito de fora o enxerga.
    pub fn estado_pino(&self, porta: Porta, pino: u8) -> EstadoPino {
        let p = porta.indice();
        let m = 1u8 << (pino & 7);
        let ddr = self.dados[DDR[p]];
        let port = self.dados[PORT[p]];
        if ddr & m != 0 {
            if self.portas[p].ultimo_valor & m != 0 {
                EstadoPino::Alto
            } else {
                EstadoPino::Baixo
            }
        } else if port & m != 0 {
            EstadoPino::EntradaPullUp
        } else {
            EstadoPino::Entrada
        }
    }

    /// Nível lido no pino (o que o registrador PINx mostra).
    pub fn nivel_pino(&self, porta: Porta, pino: u8) -> bool {
        self.dados[PIN[porta.indice()]] & (1 << (pino & 7)) != 0
    }

    /// Liga o circuito de fora ao pino: `Some(nivel)` força o nível; `None` solta (pino flutuando,
    /// que lê o pull-up se estiver ligado).
    pub fn definir_pino(&mut self, porta: Porta, pino: u8, nivel: Option<bool>) {
        let p = porta.indice();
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
        let agora = self.ciclos;
        self.usart.receber(bytes, agora, &self.dados);
        self.proximo_sujo = true;
    }

    /// Retira os bytes que o firmware enviou pela UART0, datados no fim do último bit.
    pub fn serial_saida(&mut self) -> Vec<ByteSerial> {
        self.sincronizar();
        std::mem::take(&mut self.usart.saida)
    }

    /// Como `serial_saida`, só os bytes (texto).
    pub fn serial_texto(&mut self) -> Vec<u8> {
        self.serial_saida().into_iter().map(|b| b.byte).collect()
    }

    /// Baud rate que o firmware configurou na UART0.
    pub fn baud_serial(&self) -> u32 {
        Usart::baud(&self.dados, self.freq)
    }

    // ---------- ADC ----------

    /// Tensão (V) no canal ADC0..ADC7 (A0..A5 no Arduino Uno).
    pub fn adc_definir_canal(&mut self, canal: usize, tensao: f32) {
        if canal < 8 {
            self.adc.canais[canal] = tensao;
        }
    }

    /// Tensões de AVCC e AREF (padrão 5 V).
    pub fn adc_definir_referencias(&mut self, avcc: f32, aref: f32) {
        self.adc.avcc = avcc;
        self.adc.aref = aref;
    }
}

/// Qual timer (0, 1, 2) cuida do endereço de dados.
fn timer_do_endereco(a: usize) -> Option<usize> {
    match a {
        0x35 | 0x44..=0x48 | 0x6E => Some(0),
        0x36 | 0x6F | 0x80..=0x8B => Some(1),
        0x37 | 0x70 | 0xB0..=0xB4 => Some(2),
        _ => None,
    }
}
