//! Leitor mínimo de zip (só o que o `.fzz` do Fritzing usa: entradas guardadas ou deflate).
//! Não grava nada em disco: devolve o conteúdo de uma entrada em memória.

const ASS_FIM: u32 = 0x0605_4b50;
const ASS_CENTRAL: u32 = 0x0201_4b50;
const ASS_LOCAL: u32 = 0x0403_4b50;

fn u16_em(b: &[u8], i: usize) -> Option<usize> {
    b.get(i..i + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]) as usize)
}

fn u32_em(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

struct Entrada {
    nome: String,
    metodo: usize,
    comprimido: usize,
    tamanho: usize,
    local: usize,
}

fn entradas(b: &[u8]) -> Result<Vec<Entrada>, String> {
    let ruim = || "zip inválido ou corrompido".to_string();
    if b.len() < 22 {
        return Err(ruim());
    }
    // O fim do diretório central fica nos últimos 22 bytes + comentário (até 64 KiB).
    let inicio_busca = b.len().saturating_sub(22 + 65_535);
    let fim = (inicio_busca..=b.len() - 22)
        .rev()
        .find(|&i| u32_em(b, i) == Some(ASS_FIM))
        .ok_or_else(ruim)?;
    let total = u16_em(b, fim + 10).ok_or_else(ruim)?;
    let mut p = u32_em(b, fim + 16).ok_or_else(ruim)? as usize;
    let mut v = Vec::with_capacity(total);
    for _ in 0..total {
        if u32_em(b, p) != Some(ASS_CENTRAL) {
            return Err(ruim());
        }
        let metodo = u16_em(b, p + 10).ok_or_else(ruim)?;
        let comprimido = u32_em(b, p + 20).ok_or_else(ruim)? as usize;
        let tamanho = u32_em(b, p + 24).ok_or_else(ruim)? as usize;
        let n = u16_em(b, p + 28).ok_or_else(ruim)?;
        let e = u16_em(b, p + 30).ok_or_else(ruim)?;
        let c = u16_em(b, p + 32).ok_or_else(ruim)?;
        let local = u32_em(b, p + 42).ok_or_else(ruim)? as usize;
        let nome = b.get(p + 46..p + 46 + n).ok_or_else(ruim)?;
        v.push(Entrada {
            nome: String::from_utf8_lossy(nome).into_owned(),
            metodo,
            comprimido,
            tamanho,
            local,
        });
        p += 46 + n + e + c;
    }
    Ok(v)
}

fn ler_entrada(b: &[u8], e: &Entrada, limite: usize) -> Result<Vec<u8>, String> {
    let ruim = || "zip inválido ou corrompido".to_string();
    if e.tamanho > limite {
        return Err(format!(
            "'{}' tem {} bytes descomprimido (limite {limite})",
            e.nome, e.tamanho
        ));
    }
    if u32_em(b, e.local) != Some(ASS_LOCAL) {
        return Err(ruim());
    }
    let n = u16_em(b, e.local + 26).ok_or_else(ruim)?;
    let x = u16_em(b, e.local + 28).ok_or_else(ruim)?;
    let ini = e.local + 30 + n + x;
    let dados = b.get(ini..ini + e.comprimido).ok_or_else(ruim)?;
    match e.metodo {
        0 => Ok(dados.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(dados, limite)
            .map_err(|_| format!("não consegui descomprimir '{}'", e.nome)),
        m => Err(format!(
            "'{}' usa compressão {m}, que não é suportada",
            e.nome
        )),
    }
}

/// Conteúdo da primeira entrada cujo nome satisfaz `filtro`. `limite` em bytes descomprimidos.
pub fn extrair(
    b: &[u8],
    filtro: impl Fn(&str) -> bool,
    limite: usize,
) -> Result<Option<(String, Vec<u8>)>, String> {
    let Some(e) = entradas(b)?.into_iter().find(|e| filtro(&e.nome)) else {
        return Ok(None);
    };
    let conteudo = ler_entrada(b, &e, limite)?;
    Ok(Some((e.nome, conteudo)))
}

/// Conteúdo de todas as entradas cujo nome satisfaz `filtro` (no máximo `maximo` entradas).
/// `limite` em bytes descomprimidos, por entrada.
pub fn extrair_todas(
    b: &[u8],
    filtro: impl Fn(&str) -> bool,
    limite: usize,
    maximo: usize,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut v = vec![];
    for e in entradas(b)?.into_iter().filter(|e| filtro(&e.nome)) {
        if v.len() >= maximo {
            break;
        }
        let conteudo = ler_entrada(b, &e, limite)?;
        v.push((e.nome, conteudo));
    }
    Ok(v)
}

/// Monta um zip sem compressão (só para testes).
#[cfg(test)]
pub fn montar_sem_compressao(arquivos: &[(&str, &[u8])]) -> Vec<u8> {
    let mut saida = vec![];
    let mut central = vec![];
    for (nome, dados) in arquivos {
        let local = saida.len() as u32;
        let cab = |assinatura: u32| {
            let mut c = vec![];
            c.extend_from_slice(&assinatura.to_le_bytes());
            c
        };
        let mut l = cab(ASS_LOCAL);
        l.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // versão, flags, método 0, hora, data
        l.extend_from_slice(&0u32.to_le_bytes()); // crc (não conferido)
        l.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        l.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        l.extend_from_slice(&(nome.len() as u16).to_le_bytes());
        l.extend_from_slice(&0u16.to_le_bytes());
        l.extend_from_slice(nome.as_bytes());
        l.extend_from_slice(dados);
        saida.extend(l);
        let mut c = cab(ASS_CENTRAL);
        c.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // versões, flags, método, hora, data
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        c.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        c.extend_from_slice(&(nome.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0; 12]); // extra, comentário, disco, atributos internos e externos
        c.extend_from_slice(&local.to_le_bytes());
        c.extend_from_slice(nome.as_bytes());
        central.extend(c);
    }
    let inicio_central = saida.len() as u32;
    let tam_central = central.len() as u32;
    saida.extend(central);
    saida.extend_from_slice(&ASS_FIM.to_le_bytes());
    saida.extend_from_slice(&[0, 0, 0, 0]);
    saida.extend_from_slice(&(arquivos.len() as u16).to_le_bytes());
    saida.extend_from_slice(&(arquivos.len() as u16).to_le_bytes());
    saida.extend_from_slice(&tam_central.to_le_bytes());
    saida.extend_from_slice(&inicio_central.to_le_bytes());
    saida.extend_from_slice(&0u16.to_le_bytes());
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_entrada_guardada() {
        let z = montar_sem_compressao(&[("a.txt", b"oi"), ("p/b.fz", b"<module/>")]);
        let nomes: Vec<_> = entradas(&z).unwrap().into_iter().map(|e| e.nome).collect();
        assert_eq!(nomes, vec!["a.txt", "p/b.fz"]);
        let (nome, dados) = extrair(&z, |n| n.ends_with(".fz"), 1000).unwrap().unwrap();
        assert_eq!(nome, "p/b.fz");
        assert_eq!(dados, b"<module/>");
        assert!(extrair(&z, |n| n.ends_with(".x"), 1000).unwrap().is_none());
        assert!(extrair(b"lixo que nao e zip nenhum....", |_| true, 10).is_err());
    }
}
