//! Segredo por sessão da API local e pasta privada do usuário (EMU-SA-02 e EMU-SA-04,
//! docs/seguranca/auditoria-03-12-2026.md; docs/11 e docs/14).
//!
//! O `127.0.0.1` é comum a todos os usuários do computador. Por isso a API (`/api/*` e `/ws`)
//! exige um segredo aleatório criado a cada sessão. Ele vai para a interface pela URL que o CLI
//! abre (`/?chave=...`, trocada na hora por um cookie) e para o MCP Remoto por um arquivo que só o
//! dono lê.
//!
//! Pasta (sem `EMULADOR_SESSAO_DIR`):
//! - Windows: `%LOCALAPPDATA%\emulador-mcu` (o perfil do usuário já é só dele);
//! - Linux/macOS: `$XDG_RUNTIME_DIR/emulador-mcu`, senão `$XDG_DATA_HOME/emulador-mcu`, senão
//!   `~/.local/share/emulador-mcu`, criada com 0700, conferindo dono e link simbólico.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Bytes do segredo (vira 64 caracteres hexadecimais).
pub const BYTES_CHAVE: usize = 32;

/// Gera um segredo novo com o gerador do sistema operacional.
pub fn gerar() -> Result<String, String> {
    let mut b = [0u8; BYTES_CHAVE];
    getrandom::fill(&mut b).map_err(|e| format!("gerador aleatório do sistema falhou: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Compara em tempo constante (o tempo não depende de onde está a primeira diferença).
pub fn iguais(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Prova de posse da chave (EMU-SA-12): HMAC-SHA256 da chave sobre o desafio, em hexadecimal.
///
/// O MCP Remoto manda um desafio aleatório a `GET /api/prova` e só envia a chave e o comando se
/// a resposta bater. Quem ocupou a porta depois de o app morrer não conhece a chave e não passa;
/// o app verdadeiro não revela a chave (só um HMAC de um desafio).
pub fn prova(chave: &str, desafio: &str) -> String {
    use sha2::{Digest, Sha256};
    const BLOCO: usize = 64;
    let mut k = [0u8; BLOCO];
    if chave.len() > BLOCO {
        k[..32].copy_from_slice(&Sha256::digest(chave.as_bytes()));
    } else {
        k[..chave.len()].copy_from_slice(chave.as_bytes());
    }
    let mut dentro = Sha256::new();
    dentro.update(k.map(|b| b ^ 0x36));
    dentro.update(b"emulador-mcu/prova/v1:");
    dentro.update(desafio.as_bytes());
    let mut fora = Sha256::new();
    fora.update(k.map(|b| b ^ 0x5c));
    fora.update(dentro.finalize());
    fora.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

/// Desafio bem formado: 64 caracteres hexadecimais (o mesmo formato da chave).
pub fn desafio_valido(d: &str) -> bool {
    chave_bem_formada(d)
}

fn chave_bem_formada(c: &str) -> bool {
    c.len() == BYTES_CHAVE * 2 && c.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Pasta privada do usuário para o segredo da sessão e os esboços do editor (sem criá-la).
pub fn pasta_do_usuario() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("EMULADOR_SESSAO_DIR").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    let absoluta = |v: &str| {
        std::env::var_os(v)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        absoluta("LOCALAPPDATA")
    } else {
        absoluta("XDG_RUNTIME_DIR")
            .or_else(|| absoluta("XDG_DATA_HOME"))
            .or_else(|| absoluta("HOME").map(|h| h.join(".local").join("share")))
    };
    base.map(|b| b.join("emulador-mcu"))
        .ok_or_else(|| "não sei onde fica a pasta de dados do usuário".to_string())
}

/// Cria (ou confere) a pasta como privada do usuário: não pode ser link simbólico e, no
/// Linux/macOS, tem de ser do usuário atual e fica com 0700.
pub fn garantir_pasta_privada(pasta: &Path) -> Result<(), String> {
    let erro = |e: std::io::Error| format!("não consegui preparar {}: {e}", pasta.display());
    match std::fs::symlink_metadata(pasta) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(pai) = pasta.parent() {
                std::fs::create_dir_all(pai).map_err(erro)?;
            }
            #[cfg(unix)]
            let criada =
                std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
                    .create(pasta);
            #[cfg(not(unix))]
            let criada = std::fs::DirBuilder::new().create(pasta);
            match criada {
                Ok(()) => {}
                // Outro processo criou ao mesmo tempo: a conferência abaixo decide.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(erro(e)),
            }
        }
        Err(e) => return Err(erro(e)),
    }
    let meta = std::fs::symlink_metadata(pasta).map_err(erro)?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "{} é um link simbólico; por segurança, não uso essa pasta",
            pasta.display()
        ));
    }
    if !meta.is_dir() {
        return Err(format!("{} não é uma pasta", pasta.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // SAFETY: geteuid não tem pré-condições e não falha.
        let eu = unsafe { libc::geteuid() };
        if meta.uid() != eu {
            return Err(format!(
                "{} pertence a outro usuário (uid {}); por segurança, não uso essa pasta",
                pasta.display(),
                meta.uid()
            ));
        }
        if meta.mode() & 0o077 != 0 {
            std::fs::set_permissions(pasta, std::fs::Permissions::from_mode(0o700))
                .map_err(erro)?;
        }
    }
    Ok(())
}

/// Arquivo do segredo da sessão na porta dada.
pub fn arquivo_chave(pasta: &Path, porta: u16) -> PathBuf {
    pasta.join(format!("sessao-{porta}.chave"))
}

/// Grava o segredo num arquivo novo, só do usuário (0600 no Linux/macOS). Devolve o caminho.
pub fn gravar_chave(pasta: &Path, porta: u16, chave: &str) -> Result<PathBuf, String> {
    garantir_pasta_privada(pasta)?;
    let arq = arquivo_chave(pasta, porta);
    // Sobra de uma sessão que não terminou direito: apaga e cria de novo (create_new não segue
    // link simbólico).
    match std::fs::remove_file(&arq) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("não consegui apagar {}: {e}", arq.display())),
    }
    let mut op = std::fs::OpenOptions::new();
    op.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut op, 0o600);
    let mut f = op
        .open(&arq)
        .map_err(|e| format!("não consegui criar {}: {e}", arq.display()))?;
    f.write_all(chave.as_bytes())
        .map_err(|e| format!("não consegui gravar {}: {e}", arq.display()))?;
    Ok(arq)
}

/// Lê o segredo da sessão aberta na porta dada (pasta padrão se `pasta` for `None`).
pub fn ler_chave(pasta: Option<&Path>, porta: u16) -> Result<String, String> {
    let pasta = match pasta {
        Some(p) => p.to_path_buf(),
        None => pasta_do_usuario()?,
    };
    let arq = arquivo_chave(&pasta, porta);
    let meta = std::fs::symlink_metadata(&arq).map_err(|e| {
        format!(
            "não consegui ler a chave da sessão em {} ({e}). Abra o emulador com \
             `emulador-mcu abrir --porta {porta}` com o mesmo usuário deste processo",
            arq.display()
        )
    })?;
    if !meta.is_file() {
        return Err(format!(
            "{} não é um arquivo comum; por segurança, não leio",
            arq.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid não tem pré-condições e não falha.
        let eu = unsafe { libc::geteuid() };
        if meta.uid() != eu || meta.mode() & 0o077 != 0 {
            return Err(format!(
                "{} não é só deste usuário (dono {}, modo {:o}); por segurança, não uso",
                arq.display(),
                meta.uid(),
                meta.mode() & 0o777
            ));
        }
    }
    let txt = std::fs::read_to_string(&arq)
        .map_err(|e| format!("não consegui ler {}: {e}", arq.display()))?;
    let chave = txt.trim().to_string();
    if !chave_bem_formada(&chave) {
        return Err(format!("{} não tem uma chave válida", arq.display()));
    }
    Ok(chave)
}

/// Apaga o arquivo do segredo ao ser descartada (fim de `servir`), se ainda for desta sessão.
pub struct ArquivoChave {
    caminho: PathBuf,
    chave: String,
}

impl ArquivoChave {
    pub fn gravar(pasta: &Path, porta: u16, chave: &str) -> Result<Self, String> {
        let caminho = gravar_chave(pasta, porta, chave)?;
        Ok(ArquivoChave {
            caminho,
            chave: chave.to_string(),
        })
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }
}

impl Drop for ArquivoChave {
    fn drop(&mut self) {
        let nossa = std::fs::read_to_string(&self.caminho)
            .map(|t| iguais(t.trim(), &self.chave))
            .unwrap_or(false);
        if nossa {
            let _ = std::fs::remove_file(&self.caminho);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_teste(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "emu-sessao-{}-{nome}-{}",
            std::process::id(),
            gerar().unwrap().get(..8).unwrap()
        ));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn chave_tem_64_hex_e_muda_a_cada_sessao() {
        let a = gerar().unwrap();
        let b = gerar().unwrap();
        assert!(chave_bem_formada(&a), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn comparacao() {
        assert!(iguais("abc", "abc"));
        assert!(!iguais("abc", "abd"));
        assert!(!iguais("abc", "abcd"));
        assert!(!iguais("", "a"));
    }

    #[test]
    fn grava_le_e_apaga_o_arquivo_da_chave() {
        let pasta = pasta_teste("arquivo").join("emulador-mcu");
        let chave = gerar().unwrap();
        {
            let g = ArquivoChave::gravar(&pasta, 4999, &chave).unwrap();
            assert!(g.caminho().ends_with("sessao-4999.chave"));
            assert_eq!(ler_chave(Some(&pasta), 4999).unwrap(), chave);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let modo = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
                assert_eq!(modo(g.caminho()), 0o600);
                assert_eq!(modo(&pasta), 0o700);
            }
            // Gravar de novo (sobra de sessão anterior) substitui.
            let outra = gerar().unwrap();
            gravar_chave(&pasta, 4998, &outra).unwrap();
            assert_eq!(ler_chave(Some(&pasta), 4998).unwrap(), outra);
        }
        // Ao descartar, o arquivo some.
        assert!(!arquivo_chave(&pasta, 4999).exists());
        let e = ler_chave(Some(&pasta), 4999).unwrap_err();
        assert!(e.contains("emulador-mcu abrir"), "{e}");
        let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
    }

    #[test]
    fn arquivo_com_lixo_nao_vale_como_chave() {
        let pasta = pasta_teste("lixo");
        garantir_pasta_privada(&pasta).unwrap();
        std::fs::write(arquivo_chave(&pasta, 4997), "curta").unwrap();
        assert!(ler_chave(Some(&pasta), 4997).is_err());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// EMU-SA-04: a pasta privada não aceita link simbólico e fecha as permissões.
    #[cfg(unix)]
    #[test]
    fn pasta_privada_recusa_link_e_fecha_permissoes() {
        use std::os::unix::fs::PermissionsExt;
        let base = pasta_teste("link");
        std::fs::create_dir_all(&base).unwrap();
        let alvo = base.join("alvo");
        std::fs::create_dir(&alvo).unwrap();
        let link = base.join("emulador-mcu");
        std::os::unix::fs::symlink(&alvo, &link).unwrap();
        let e = garantir_pasta_privada(&link).unwrap_err();
        assert!(e.contains("link simbólico"), "{e}");
        // Pasta aberta (0755) vira 0700.
        std::fs::set_permissions(&alvo, std::fs::Permissions::from_mode(0o755)).unwrap();
        garantir_pasta_privada(&alvo).unwrap();
        let modo = std::fs::metadata(&alvo).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo, 0o700);
        // Arquivo da chave com permissão aberta não é lido.
        std::fs::write(arquivo_chave(&alvo, 4996), gerar().unwrap()).unwrap();
        std::fs::set_permissions(
            arquivo_chave(&alvo, 4996),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        assert!(ler_chave(Some(&alvo), 4996).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn pasta_do_usuario_nao_e_a_temporaria_comum() {
        // EMU-SA-04: no Linux, /tmp é de todos; a pasta do usuário fica fora dela (salvo
        // quando o próprio usuário aponta EMULADOR_SESSAO_DIR para lá).
        if std::env::var_os("EMULADOR_SESSAO_DIR").is_some() {
            return;
        }
        let p = pasta_do_usuario().unwrap();
        assert!(p.ends_with("emulador-mcu"));
        assert!(!p.starts_with(std::env::temp_dir()), "{}", p.display());
    }
}
