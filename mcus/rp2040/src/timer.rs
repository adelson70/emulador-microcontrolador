//! Portado de rp2040js (MIT, https://github.com/wokwi/rp2040js, commit
//! a4068f7b65aafd313a9bf41c1256252f7a0df0c6): `src/peripherals/timer.ts`.
//! Copyright (c) 2021 Uri Shaked.
//!
//! TIMER de 64 bits em microssegundos com 4 alarmes. A hora é a do simulador (ps → µs).

const TIMEHW: u32 = 0x00;
const TIMELW: u32 = 0x04;
const TIMEHR: u32 = 0x08;
const TIMELR: u32 = 0x0c;
const ALARME0: u32 = 0x10;
const ALARME3: u32 = 0x1c;
const ARMED: u32 = 0x20;
const TIMERAWH: u32 = 0x24;
const TIMERAWL: u32 = 0x28;
const DBGPAUSE: u32 = 0x2c;
const PAUSE: u32 = 0x30;
const INTR: u32 = 0x34;
const INTE: u32 = 0x38;
const INTF: u32 = 0x3c;
const INTS: u32 = 0x40;

#[derive(Debug, Clone, Copy, Default)]
struct Alarme {
    armado: bool,
    alvo: u32,
    /// Instante absoluto (µs do timer) em que dispara.
    dispara_us: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Timer {
    alarmes: [Alarme; 4],
    latch_alto: u32,
    escrita_baixa: u32,
    /// Deslocamento somado à hora do simulador (escrita em TIMEHW/TIMELW).
    deslocamento_us: u64,
    intr: u32,
    inte: u32,
    intf: u32,
    pausado: bool,
    dbgpause: u32,
}

impl Timer {
    pub fn novo() -> Self {
        Timer {
            dbgpause: 0b111,
            ..Default::default()
        }
    }

    fn agora_us(&self, tempo_ps: u64) -> u64 {
        (tempo_ps / 1_000_000).wrapping_add(self.deslocamento_us)
    }

    pub fn status_int(&self) -> u32 {
        (self.intr & self.inte) | self.intf
    }

    /// Nível da linha de interrupção do alarme `i`.
    pub fn irq(&self, i: usize) -> bool {
        self.status_int() & (1 << i) != 0
    }

    pub fn ler(&mut self, off: u32, tempo_ps: u64) -> u32 {
        let agora = self.agora_us(tempo_ps);
        match off {
            TIMEHR => self.latch_alto,
            TIMELR => {
                self.latch_alto = (agora >> 32) as u32;
                agora as u32
            }
            TIMERAWH => (agora >> 32) as u32,
            TIMERAWL => agora as u32,
            ALARME0..=ALARME3 => self.alarmes[((off - ALARME0) / 4) as usize].alvo,
            ARMED => self
                .alarmes
                .iter()
                .enumerate()
                .fold(0, |m, (i, a)| m | (u32::from(a.armado) << i)),
            DBGPAUSE => self.dbgpause,
            PAUSE => u32::from(self.pausado),
            INTR => self.intr,
            INTE => self.inte,
            INTF => self.intf,
            INTS => self.status_int(),
            _ => 0,
        }
    }

    pub fn escrever(&mut self, off: u32, valor: u32, bruto: u32, tempo_ps: u64) {
        let agora = self.agora_us(tempo_ps);
        match off {
            TIMELW => self.escrita_baixa = valor,
            TIMEHW => {
                let novo = (u64::from(valor) << 32) | u64::from(self.escrita_baixa);
                let base = tempo_ps / 1_000_000;
                self.deslocamento_us = novo.wrapping_sub(base);
                // os alarmes seguem o novo relógio: recalcula quando dispara
                let novo_agora = self.agora_us(tempo_ps);
                for a in self.alarmes.iter_mut().filter(|a| a.armado) {
                    a.dispara_us =
                        novo_agora.wrapping_add(u64::from(a.alvo.wrapping_sub(novo_agora as u32)));
                }
            }
            ALARME0..=ALARME3 => {
                let a = &mut self.alarmes[((off - ALARME0) / 4) as usize];
                let delta = valor.wrapping_sub(agora as u32);
                a.armado = true;
                a.alvo = valor;
                a.dispara_us = agora + u64::from(delta);
            }
            // escrever 1 desarma o alarme
            ARMED => {
                for (i, a) in self.alarmes.iter_mut().enumerate() {
                    if bruto & (1 << i) != 0 {
                        a.armado = false;
                    }
                }
            }
            DBGPAUSE => self.dbgpause = valor & 0b111,
            // a pausa só é guardada; o tempo continua correndo (pendente)
            PAUSE => self.pausado = valor & 1 != 0,
            INTR => self.intr &= !bruto,
            INTE => self.inte = valor & 0xf,
            INTF => self.intf = valor & 0xf,
            _ => {}
        }
    }

    /// Dispara os alarmes vencidos.
    pub fn avancar(&mut self, tempo_ps: u64) {
        let agora = self.agora_us(tempo_ps);
        for (i, a) in self.alarmes.iter_mut().enumerate() {
            if a.armado && agora >= a.dispara_us {
                a.armado = false;
                self.intr |= 1 << i;
            }
        }
    }

    /// Instante (ps do simulador) do próximo alarme armado.
    pub fn proximo_ps(&self) -> Option<u64> {
        self.alarmes
            .iter()
            .filter(|a| a.armado)
            .map(|a| {
                a.dispara_us
                    .wrapping_sub(self.deslocamento_us)
                    .saturating_mul(1_000_000)
            })
            .min()
    }
}
