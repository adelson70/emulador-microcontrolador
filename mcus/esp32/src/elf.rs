//! Firmware em ELF.
//!
//! Dois caminhos, escolhidos pelo conteúdo do ELF:
//!
//! 1. **Só RAM** (todos os segmentos em IRAM/DRAM): os segmentos vão direto para a RAM e a CPU
//!    começa no ponto de entrada. Não precisa de ROM nem de bootloader. Serve a testes e a
//!    programas pequenos de baixo nível.
//! 2. **Com flash** (segmentos em DROM/IROM, como todo build do ESP-IDF, Arduino e esp-hal): o
//!    ELF vira uma imagem de app, como o `esptool elf2image`, e é gravada em `0x10000`. No ESP32
//!    clássico entra com o bootloader e a tabela de partições embutidos (`dados/classico/`).
//!
//! A conversão para imagem segue o formato documentado pela Espressif (cabeçalho `0xE9`, cabeçalho
//! estendido, segmentos com endereço e tamanho, soma de verificação, SHA-256) e o alinhamento de 64
//! KiB entre endereço virtual e posição na flash que o bootloader exige.

use crate::Chip;
use sha2::{Digest, Sha256};

/// `e_machine` do Xtensa.
const MAQUINA_XTENSA: u16 = 94;
/// Alinhamento de página do mapeamento da flash (MMU).
const ALINHAMENTO_FLASH: usize = 0x1_0000;
/// Máximo de segmentos de uma imagem de app (limite do bootloader).
const MAX_SEGMENTOS: usize = 16;

/// Um trecho do ELF a carregar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentoElf {
    pub endereco: u32,
    /// Bytes do arquivo.
    pub dados: Vec<u8>,
    /// Tamanho na memória (>= `dados.len()`; o resto é bss, zerado).
    pub tamanho_mem: u32,
}

/// O que o emulador usa de um ELF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElfApp {
    pub entrada: u32,
    pub segmentos: Vec<SegmentoElf>,
}

/// Lê um ELF32 little-endian de Xtensa. Recusa outras arquiteturas com uma mensagem clara.
pub fn analisar(bytes: &[u8]) -> Result<ElfApp, String> {
    if bytes.len() < 52 || !bytes.starts_with(b"\x7fELF") {
        return Err("não é um arquivo ELF".into());
    }
    let maquina = u16::from_le_bytes([bytes[18], bytes[19]]);
    if maquina != MAQUINA_XTENSA {
        return Err(format!(
            "o ELF é de outra arquitetura (e_machine {maquina}); ESP32 e ESP32-S3 usam Xtensa \
             (e_machine {MAQUINA_XTENSA}). Chips RISC-V (C3, C6) ainda não são suportados"
        ));
    }
    let elf = esp_soc::elf::parse(bytes).map_err(|e| format!("ELF inválido: {e}"))?;
    let segmentos: Vec<SegmentoElf> = elf
        .segments
        .into_iter()
        .map(|s| SegmentoElf {
            endereco: s.vaddr,
            dados: s.data,
            tamanho_mem: s.memsz,
        })
        .collect();
    if segmentos.is_empty() {
        return Err("o ELF não tem segmentos carregáveis".into());
    }
    Ok(ElfApp {
        entrada: elf.entry,
        segmentos,
    })
}

/// Faixas de endereço mapeadas da flash (DROM e IROM) no chip.
fn faixas_flash(chip: Chip) -> [(u32, u32); 2] {
    match chip {
        Chip::Esp32 => [(0x3F40_0000, 0x3F80_0000), (0x400D_0000, 0x4040_0000)],
        Chip::Esp32S3 => [(0x3C00_0000, 0x3E00_0000), (0x4200_0000, 0x4400_0000)],
        // RISC-V: o ELF ainda é recusado antes de chegar aqui (o leitor é só Xtensa).
        Chip::Esp32C3 => [(0x3C00_0000, 0x3C80_0000), (0x4200_0000, 0x4280_0000)],
        Chip::Esp32C6 => [(0x4200_0000, 0x4300_0000), (0x4200_0000, 0x4300_0000)],
    }
}

fn na_flash(chip: Chip, endereco: u32) -> bool {
    faixas_flash(chip)
        .iter()
        .any(|&(ini, fim)| (ini..fim).contains(&endereco))
}

impl ElfApp {
    /// O ELF só tem segmentos de RAM? Então dá para carregar direto, sem bootloader.
    pub fn so_ram(&self, chip: Chip) -> bool {
        !self
            .segmentos
            .iter()
            .any(|s| !s.dados.is_empty() && na_flash(chip, s.endereco))
    }
}

/// Pedaço da imagem: endereço de carga e bytes (múltiplo de 4).
struct Trecho {
    endereco: u32,
    dados: Vec<u8>,
}

fn completar_a_4(dados: &mut Vec<u8>) {
    while !dados.len().is_multiple_of(4) {
        dados.push(0);
    }
}

/// Junta trechos vizinhos (fim de um = começo do próximo) para ficar abaixo do limite de segmentos.
fn juntar_vizinhos(mut trechos: Vec<Trecho>) -> Vec<Trecho> {
    trechos.sort_by_key(|t| t.endereco);
    let mut saida: Vec<Trecho> = Vec::new();
    for t in trechos {
        match saida.last_mut() {
            Some(ant) if ant.endereco as usize + ant.dados.len() == t.endereco as usize => {
                ant.dados.extend_from_slice(&t.dados)
            }
            _ => saida.push(t),
        }
    }
    saida
}

fn escrever_segmento(imagem: &mut Vec<u8>, endereco: u32, dados: &[u8], soma: &mut u8) {
    imagem.extend_from_slice(&endereco.to_le_bytes());
    imagem.extend_from_slice(&(dados.len() as u32).to_le_bytes());
    imagem.extend_from_slice(dados);
    for &b in dados {
        *soma ^= b;
    }
}

/// Converte o ELF numa imagem de app (`firmware.bin`), como o `esptool elf2image`.
pub fn para_imagem_app(chip: Chip, elf: &ElfApp) -> Result<Vec<u8>, String> {
    let (mut flash, mut ram) = (Vec::new(), Vec::new());
    for s in elf.segmentos.iter().filter(|s| !s.dados.is_empty()) {
        if s.endereco % 4 != 0 {
            return Err(format!(
                "segmento em {:#x} não está alinhado a 4 bytes",
                s.endereco
            ));
        }
        let mut dados = s.dados.clone();
        completar_a_4(&mut dados);
        let t = Trecho {
            endereco: s.endereco,
            dados,
        };
        if na_flash(chip, s.endereco) {
            flash.push(t)
        } else {
            ram.push(t)
        }
    }
    if flash.is_empty() && ram.is_empty() {
        return Err("o ELF não tem dados para gravar".into());
    }
    let flash = juntar_vizinhos(flash);
    let ram = juntar_vizinhos(ram);

    let mut img: Vec<u8> = Vec::new();
    // Cabeçalho: magia, nº de segmentos (preenchido no fim), modo DIO, 4 MB a 40 MHz, entrada.
    img.extend_from_slice(&[0xE9, 0, 2, 0x20]);
    img.extend_from_slice(&elf.entrada.to_le_bytes());
    // Cabeçalho estendido (16 bytes): wp_pin, drv, chip_id, revisões, reservado, hash anexado.
    let chip_id: u16 = match chip {
        Chip::Esp32 => 0,
        Chip::Esp32S3 => 9,
        Chip::Esp32C3 => 5,
        Chip::Esp32C6 => 13,
    };
    img.extend_from_slice(&[0xEE, 0, 0, 0]);
    img.extend_from_slice(&chip_id.to_le_bytes());
    img.push(0); // revisão mínima
    img.extend_from_slice(&0u16.to_le_bytes()); // revisão mínima (completa)
    img.extend_from_slice(&0xFFFFu16.to_le_bytes()); // revisão máxima (completa)
    img.extend_from_slice(&[0; 4]);
    img.push(1); // SHA-256 anexado
    debug_assert_eq!(img.len(), 24);

    let mut soma: u8 = 0xEF;
    let mut n_segmentos = 0usize;
    for mut t in flash {
        // O endereço virtual e a posição na flash têm de coincidir módulo 64 KiB. Se não
        // coincidem, um segmento de enchimento (endereço 0) empurra os dados.
        let quer = t.endereco as usize % ALINHAMENTO_FLASH;
        let tem = (img.len() + 8) % ALINHAMENTO_FLASH;
        if quer != tem {
            let enchimento =
                (quer as i64 - img.len() as i64 - 16).rem_euclid(ALINHAMENTO_FLASH as i64) as usize;
            escrever_segmento(&mut img, 0, &vec![0; enchimento], &mut soma);
            n_segmentos += 1;
        }
        // Contorno do bootloader do ESP-IDF: a última página mapeada precisa ter 0x24 bytes ou mais.
        let resto = (img.len() + t.dados.len() + 8) % ALINHAMENTO_FLASH;
        if resto < 0x24 {
            t.dados
                .resize(t.dados.len() + (0x24 - resto).div_ceil(4) * 4, 0);
        }
        escrever_segmento(&mut img, t.endereco, &t.dados, &mut soma);
        n_segmentos += 1;
    }
    for t in ram {
        escrever_segmento(&mut img, t.endereco, &t.dados, &mut soma);
        n_segmentos += 1;
    }
    if n_segmentos > MAX_SEGMENTOS {
        return Err(format!(
            "o ELF gera {n_segmentos} segmentos; o bootloader aceita no máximo {MAX_SEGMENTOS}"
        ));
    }
    img[1] = n_segmentos as u8;
    // Soma de verificação: último byte do bloco de 16 bytes que fecha os segmentos.
    let falta = 15 - (img.len() % 16);
    img.extend(std::iter::repeat_n(0u8, falta));
    img.push(soma);
    let sha = Sha256::digest(&img);
    img.extend_from_slice(&sha);
    Ok(img)
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    use crate::amostras::elf_minimo as elf_de_teste;

    #[test]
    fn le_o_que_o_emulador_usa() {
        let elf = elf_de_teste(0x4008_0404, &[(0x4008_0400, &[1, 2, 3, 4], 8)]);
        let e = analisar(&elf).unwrap();
        assert_eq!(e.entrada, 0x4008_0404);
        assert_eq!(e.segmentos.len(), 1);
        assert_eq!(e.segmentos[0].dados, [1, 2, 3, 4]);
        assert_eq!(e.segmentos[0].tamanho_mem, 8);
        assert!(e.so_ram(Chip::Esp32));
    }

    #[test]
    fn recusa_outra_arquitetura_e_lixo() {
        let mut elf = elf_de_teste(0, &[(0x4008_0400, &[0; 4], 4)]);
        elf[18] = 243; // RISC-V
        elf[19] = 0;
        assert!(analisar(&elf).unwrap_err().contains("RISC-V"));
        assert!(analisar(b"nada").is_err());
    }

    #[test]
    fn segmento_na_flash_tira_o_elf_do_caminho_so_ram() {
        let elf = elf_de_teste(
            0x400D_0100,
            &[(0x400D_0020, &[0; 8], 8), (0x3FFB_0000, &[0; 4], 16)],
        );
        assert!(!analisar(&elf).unwrap().so_ram(Chip::Esp32));
        let s3 = elf_de_teste(0x4200_0100, &[(0x4200_0020, &[0; 8], 8)]);
        assert!(!analisar(&s3).unwrap().so_ram(Chip::Esp32S3));
    }

    /// Relê uma imagem: devolve (entrada, [(endereco, deslocamento_dos_dados, tamanho)]) e confere
    /// soma e SHA-256.
    pub(crate) fn ler_imagem(img: &[u8]) -> (u32, Vec<(u32, usize, usize)>) {
        assert_eq!(img[0], 0xE9);
        assert_eq!(img[23], 1, "hash anexado");
        let n = img[1] as usize;
        let entrada = u32::from_le_bytes(img[4..8].try_into().unwrap());
        let mut pos = 24;
        let mut segs = Vec::new();
        let mut soma = 0xEFu8;
        for _ in 0..n {
            let end = u32::from_le_bytes(img[pos..pos + 4].try_into().unwrap());
            let tam = u32::from_le_bytes(img[pos + 4..pos + 8].try_into().unwrap()) as usize;
            assert_eq!(tam % 4, 0);
            for &b in &img[pos + 8..pos + 8 + tam] {
                soma ^= b;
            }
            segs.push((end, pos + 8, tam));
            pos += 8 + tam;
        }
        let fim_soma = pos + (15 - pos % 16);
        assert_eq!(img[fim_soma], soma, "soma de verificação");
        assert_eq!(img.len(), fim_soma + 1 + 32);
        assert_eq!(
            &img[fim_soma + 1..],
            &Sha256::digest(&img[..fim_soma + 1])[..],
            "SHA-256"
        );
        (entrada, segs)
    }

    #[test]
    fn imagem_so_com_ram_fecha_soma_e_hash() {
        let elf = analisar(&elf_de_teste(
            0x4008_0404,
            &[
                (0x4008_0400, &[1, 2, 3, 4, 5, 6], 6), // 6 bytes: completa a 8
                (0x3FFB_0000, &[9, 9, 9, 9], 4),
            ],
        ))
        .unwrap();
        let img = para_imagem_app(Chip::Esp32, &elf).unwrap();
        let (entrada, segs) = ler_imagem(&img);
        assert_eq!(entrada, 0x4008_0404);
        assert_eq!(segs.len(), 2);
        assert_eq!(
            segs[0].0, 0x3FFB_0000,
            "ordenado por endereço dentro da RAM"
        );
        assert_eq!(segs[1], (0x4008_0400, segs[1].1, 8));
        assert_eq!(&img[segs[1].1..segs[1].1 + 8], &[1, 2, 3, 4, 5, 6, 0, 0]);
        assert_eq!(
            u16::from_le_bytes([img[12], img[13]]),
            0,
            "chip_id do ESP32"
        );
    }

    #[test]
    fn segmentos_de_flash_chegam_alinhados_a_64_kib() {
        let drom: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
        let irom: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
        let elf = analisar(&elf_de_teste(
            0x4008_0404,
            &[
                (0x3F40_0020, &drom, 300),
                (0x400D_0030, &irom, 1000),
                (0x4008_0400, &[1, 2, 3, 4], 4),
            ],
        ))
        .unwrap();
        for chip_elf in [Chip::Esp32] {
            let img = para_imagem_app(chip_elf, &elf).unwrap();
            let (_, segs) = ler_imagem(&img);
            let mut achou = 0;
            for &(end, desloc, tam) in &segs {
                if end == 0 {
                    continue; // enchimento
                }
                if na_flash(chip_elf, end) {
                    assert_eq!(end as usize % 0x10000, desloc % 0x10000, "seg {end:#x}");
                    achou += 1;
                }
                assert!(desloc + tam <= img.len());
            }
            assert_eq!(achou, 2);
            // O conteúdo do DROM está no lugar.
            let drom_seg = segs.iter().find(|s| s.0 == 0x3F40_0020).unwrap();
            assert_eq!(&img[drom_seg.1..drom_seg.1 + 300], &drom[..]);
        }
    }

    #[test]
    fn s3_usa_o_chip_id_9() {
        let elf = analisar(&elf_de_teste(0x4037_0000, &[(0x4037_0000, &[0; 8], 8)])).unwrap();
        let img = para_imagem_app(Chip::Esp32S3, &elf).unwrap();
        assert_eq!(u16::from_le_bytes([img[12], img[13]]), 9);
    }
}
