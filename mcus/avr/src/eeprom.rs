//! EEPROM (1 KB no ATmega328P, 4 KB no ATmega2560): leitura, apagar, gravar, janela do EEMPE e interrupção de "pronta".
//!
//! Baseado no modelo `AVREEPROM` do avr8js (MIT, Uri Shaked; ver THIRD_PARTY_LICENSES). O tempo
//! de gravação segue o datasheet: 1,8 ms para só apagar ou só gravar, 3,6 ms para os dois.

use crate::regs::*;

const EERE: u8 = 1 << 0;
const EEPE: u8 = 1 << 1;
const EEMPE: u8 = 1 << 2;
const EERIE: u8 = 1 << 3;
const EEPM0: u8 = 1 << 4;
const EEPM1: u8 = 1 << 5;

pub(crate) struct Eeprom {
    pub memoria: Vec<u8>,
    /// Limite do EEMPE (4 ciclos depois de escrito).
    empe_fim: u64,
    /// Fim da gravação em curso.
    escrita_fim: u64,
    pendente: Option<(usize, u8, u8)>,
    /// Ciclos para 1,8 ms na frequência de CPU em uso.
    ciclos_1_8ms: u64,
}

impl Eeprom {
    pub fn nova(freq: u32, bytes: usize) -> Self {
        Eeprom {
            memoria: vec![0xFF; bytes],
            empe_fim: u64::MAX,
            escrita_fim: u64::MAX,
            pendente: None,
            ciclos_1_8ms: freq as u64 * 18 / 10_000,
        }
    }

    pub fn reiniciar(&mut self) {
        self.empe_fim = u64::MAX;
        self.escrita_fim = u64::MAX;
        self.pendente = None;
    }

    pub fn proximo_ciclo(&self) -> u64 {
        self.empe_fim.min(self.escrita_fim)
    }

    /// Escrita em EECR. Devolve os ciclos extras de CPU parada (4 numa leitura).
    pub fn escrever_eecr(&mut self, v: u8, ciclo: u64, dados: &mut [u8; TAM_DADOS]) -> u32 {
        let antigo = dados[EECR];
        let mut novo = (antigo & (EEPE | EEMPE)) | (v & (EERIE | EEPM0 | EEPM1));
        let ocupado = self.escrita_fim != u64::MAX;
        let mut extra = 0;
        if v & EEMPE != 0 {
            novo |= EEMPE;
            self.empe_fim = ciclo + 4;
        }
        let addr = ((((dados[EEARH] & 0x0F) as usize) << 8) | dados[EEARL] as usize)
            & (self.memoria.len() - 1);
        if v & EERE != 0 && !ocupado {
            dados[EEDR] = self.memoria[addr];
            extra = 4;
        }
        if v & EEPE != 0 && novo & EEMPE != 0 && ciclo <= self.empe_fim && !ocupado {
            let modo = (v >> 4) & 3;
            let mut duracao = 0;
            if modo & 2 == 0 {
                duracao += self.ciclos_1_8ms; // apagar
            }
            if modo & 1 == 0 {
                duracao += self.ciclos_1_8ms; // gravar
            }
            self.pendente = Some((addr, dados[EEDR], modo));
            self.escrita_fim = ciclo + duracao.max(1);
            novo &= !EEMPE;
            novo |= EEPE;
            self.empe_fim = u64::MAX;
        }
        dados[EECR] = novo;
        extra
    }

    pub fn processar(&mut self, agora: u64, dados: &mut [u8; TAM_DADOS]) {
        if self.empe_fim <= agora {
            dados[EECR] &= !EEMPE;
            self.empe_fim = u64::MAX;
        }
        if self.escrita_fim <= agora {
            if let Some((addr, valor, modo)) = self.pendente.take() {
                if modo & 2 == 0 {
                    self.memoria[addr] = 0xFF;
                }
                if modo & 1 == 0 {
                    self.memoria[addr] &= valor;
                }
            }
            self.escrita_fim = u64::MAX;
            dados[EECR] &= !EEPE;
        }
    }
}
