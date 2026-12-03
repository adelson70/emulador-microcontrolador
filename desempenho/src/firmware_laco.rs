//! Bootloader sintético que só roda um laço (100% de CPU, sem espera).
//!
//! Não há compilador Xtensa no CI, então montamos à mão uma imagem de bootloader do ESP32 com um
//! segmento de 8 bytes (duas instruções do conjunto Xtensa, escritos em código de máquina):
//!
//! ```text
//! 0x40080400:  addi a2, a2, 1     ; 22 C2 01
//! 0x40080403:  j    0x40080400    ; 46 FE FF   (deslocamento -7 a partir de PC+4)
//! ```
//!
//! A ROM carrega o "bootloader" em 0x1000, confere o checksum e salta para a entrada: o chip fica
//! preso no laço, sem `WAITI`, sem timer, sem acesso à memória. É o pior caso para o tempo de
//! CPU (nunca há tempo ocioso para pular) e o melhor caso para o interpretador (laço de 2
//! instruções, cache de blocos sempre quente). Serve para medir o **teto** de instruções por
//! segundo, não o desempenho de um firmware real — o docs/13 diz isso ao lado dos números.

/// Onde o segmento é carregado (IRAM do ESP32) e onde fica a entrada.
const ENDERECO: u32 = 0x4008_0400;
/// `addi a2, a2, 1` e `j .-7` (laço de 7 bytes) mais 1 byte de enchimento para fechar 8.
const CODIGO: [u8; 8] = [0x22, 0xC2, 0x01, 0x46, 0xFE, 0xFF, 0x00, 0x00];

/// Imagem de bootloader (formato do `esptool elf2image`) com o laço, sem digest SHA-256.
pub fn bootloader_laco() -> Vec<u8> {
    let mut img = vec![0xE9, 1, 0x02, 0x20]; // magia, 1 segmento, DIO, 4 MB a 40 MHz
    img.extend_from_slice(&ENDERECO.to_le_bytes()); // entrada
    img.extend_from_slice(&[0xEE, 0, 0, 0, 0, 0, 0, 0]); // wp_pin, drive, chip_id = ESP32, rev
    img.extend_from_slice(&[0, 0xFF, 0xFF, 0, 0, 0, 0, 0]); // rev máxima; byte 23 = sem digest
    debug_assert_eq!(img.len(), 24);
    img.extend_from_slice(&ENDERECO.to_le_bytes());
    img.extend_from_slice(&(CODIGO.len() as u32).to_le_bytes());
    img.extend_from_slice(&CODIGO);
    // Enchimento até o último byte de um bloco de 16, que guarda o checksum (XOR com 0xEF).
    while img.len() % 16 != 15 {
        img.push(0);
    }
    img.push(CODIGO.iter().fold(0xEF, |a, b| a ^ b));
    img
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn imagem_tem_cabecalho_e_checksum() {
        let img = bootloader_laco();
        assert_eq!(img[0], 0xE9);
        assert_eq!(img.len() % 16, 0);
        assert_eq!(img[23], 0, "sem digest");
        let soma = CODIGO.iter().fold(0xEF, |a, b| a ^ b);
        assert_eq!(*img.last().unwrap(), soma);
    }

    #[test]
    fn laco_pula_para_si_mesmo() {
        // j: opcode 0x6 nos 6 bits baixos, deslocamento de 18 bits em complemento de 2.
        let j = u32::from_le_bytes([CODIGO[3], CODIGO[4], CODIGO[5], 0]);
        assert_eq!(j & 0x3F, 0x06);
        let desloc = ((j >> 6) as i32) << 14 >> 14; // estende o sinal de 18 bits
        assert_eq!(3 + 4 + desloc, 0, "o j volta ao início do laço");
    }
}
