//! Flash persistente: um arquivo que espelha a flash do chip.
//!
//! O chip guarda a flash na memória. Este módulo cuida do arquivo:
//!
//! - ao abrir, devolve o conteúdo do arquivo (completado com `0xFF` até o tamanho da flash);
//! - `salvar` compara a flash com o que já está no arquivo, setor de 4 KiB por setor, e grava só
//!   o que mudou. Chamar de tempos em tempos custa pouco: o que é guardado são 8 bytes de hash
//!   por setor, não uma cópia da flash.
//!
//! O tamanho do arquivo é o da flash da placa. Um arquivo maior que a flash é recusado (cortar
//! em silêncio perderia dados); um menor é aceito e cresce no primeiro `salvar`.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Granularidade da comparação (setor de apagamento da flash).
pub const SETOR: usize = 4096;

/// O arquivo que espelha a flash.
#[derive(Debug)]
pub struct ArquivoFlash {
    caminho: PathBuf,
    /// Hash do que o arquivo tem em cada setor; `None` = o arquivo ainda não tem esse setor.
    gravado: Vec<Option<u64>>,
}

/// FNV-1a de 64 bits: barato e suficiente para detectar mudança de setor.
fn hash(dados: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in dados {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl ArquivoFlash {
    /// Abre (ou prepara a criação de) o arquivo para uma flash de `tamanho` bytes.
    ///
    /// Devolve o espelho e o conteúdo inicial da flash: `None` se o arquivo não existe ou está
    /// vazio (flash apagada), `Some(bytes)` com exatamente `tamanho` bytes caso contrário.
    pub fn abrir(caminho: &Path, tamanho: usize) -> Result<(Self, Option<Vec<u8>>), String> {
        let n_setores = tamanho.div_ceil(SETOR);
        let mut espelho = ArquivoFlash {
            caminho: caminho.to_path_buf(),
            gravado: vec![None; n_setores],
        };
        let mut conteudo = Vec::new();
        match File::open(caminho) {
            Ok(mut f) => {
                f.read_to_end(&mut conteudo)
                    .map_err(|e| format!("não consegui ler a flash {}: {e}", caminho.display()))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "não consegui abrir a flash {}: {e}",
                    caminho.display()
                ))
            }
        }
        if conteudo.is_empty() {
            return Ok((espelho, None));
        }
        if conteudo.len() > tamanho {
            return Err(format!(
                "o arquivo de flash {} tem {} bytes e a flash da placa só {} ({} MB): \
                 escolha outra placa ou outro arquivo",
                caminho.display(),
                conteudo.len(),
                tamanho,
                tamanho >> 20
            ));
        }
        let tinha = conteudo.len();
        conteudo.resize(tamanho, 0xFF);
        // O arquivo só "tem" os setores que de fato estão nele.
        for (i, g) in espelho.gravado.iter_mut().enumerate() {
            let ini = i * SETOR;
            if ini + SETOR <= tinha {
                *g = Some(hash(&conteudo[ini..ini + SETOR]));
            }
        }
        Ok((espelho, Some(conteudo)))
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// Grava no arquivo os setores de `flash` que mudaram desde a última vez. Devolve quantos
    /// setores gravou (0 = nada mudou, o arquivo nem é aberto).
    pub fn salvar(&mut self, flash: &[u8]) -> Result<usize, String> {
        let mudou: Vec<usize> = (0..self.gravado.len())
            .filter(|&i| {
                let ini = i * SETOR;
                let fim = (ini + SETOR).min(flash.len());
                Some(hash(&flash[ini..fim])) != self.gravado[i]
            })
            .collect();
        if mudou.is_empty() {
            return Ok(0);
        }
        let erro = |e: std::io::Error| format!("flash {}: {e}", self.caminho.display());
        let mut f: File = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.caminho)
            .map_err(erro)?;
        // Agrupa setores vizinhos numa escrita só.
        let mut k = 0;
        while k < mudou.len() {
            let mut fim = k;
            while fim + 1 < mudou.len() && mudou[fim + 1] == mudou[fim] + 1 {
                fim += 1;
            }
            let ini_b = mudou[k] * SETOR;
            let fim_b = ((mudou[fim] + 1) * SETOR).min(flash.len());
            f.seek(SeekFrom::Start(ini_b as u64)).map_err(erro)?;
            f.write_all(&flash[ini_b..fim_b]).map_err(erro)?;
            k = fim + 1;
        }
        f.flush().map_err(erro)?;
        for &i in &mudou {
            let ini = i * SETOR;
            let fim = (ini + SETOR).min(flash.len());
            self.gravado[i] = Some(hash(&flash[ini..fim]));
        }
        Ok(mudou.len())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn temporario(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("emu-flash-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn arquivo_novo_comeca_apagado_e_e_criado_no_primeiro_salvar() {
        let p = temporario("novo");
        let (mut a, ini) = ArquivoFlash::abrir(&p, 4 * SETOR).unwrap();
        assert!(ini.is_none());
        assert!(!p.exists());
        let mut flash = vec![0xFF; 4 * SETOR];
        flash[SETOR + 5] = 0x42;
        assert_eq!(
            a.salvar(&flash).unwrap(),
            4,
            "tudo é novo no primeiro salvar"
        );
        assert_eq!(std::fs::read(&p).unwrap(), flash);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn salva_so_os_setores_que_mudaram() {
        let p = temporario("diff");
        let (mut a, _) = ArquivoFlash::abrir(&p, 8 * SETOR).unwrap();
        let mut flash = vec![0xFF; 8 * SETOR];
        a.salvar(&flash).unwrap();
        assert_eq!(a.salvar(&flash).unwrap(), 0, "nada mudou");
        flash[2 * SETOR] = 1;
        flash[3 * SETOR + 9] = 2;
        flash[7 * SETOR + SETOR - 1] = 3;
        assert_eq!(a.salvar(&flash).unwrap(), 3);
        assert_eq!(std::fs::read(&p).unwrap(), flash);
        assert_eq!(a.salvar(&flash).unwrap(), 0);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn reabre_o_que_foi_gravado_e_completa_com_ff() {
        let p = temporario("reabrir");
        std::fs::write(&p, [1u8, 2, 3]).unwrap();
        let (mut a, ini) = ArquivoFlash::abrir(&p, 2 * SETOR).unwrap();
        let ini = ini.unwrap();
        assert_eq!(ini.len(), 2 * SETOR);
        assert_eq!(&ini[..4], &[1, 2, 3, 0xFF]);
        // Arquivo curto: o primeiro salvar o completa até o tamanho da flash.
        assert_eq!(a.salvar(&ini).unwrap(), 2);
        assert_eq!(std::fs::read(&p).unwrap().len(), 2 * SETOR);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn recusa_arquivo_maior_que_a_flash() {
        let p = temporario("grande");
        std::fs::write(&p, vec![0u8; 3 * SETOR]).unwrap();
        let e = ArquivoFlash::abrir(&p, 2 * SETOR).unwrap_err();
        assert!(e.contains("só"), "{e}");
        std::fs::remove_file(&p).unwrap();
    }
}
