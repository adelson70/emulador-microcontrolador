//! Gravador de PNG mínimo, sem dependências: deflate só com blocos "armazenados" (sem
//! compressão). Basta para exportar o framebuffer do OLED; o arquivo fica maior que o ideal.

fn crc32(dados: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in dados {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

fn adler32(dados: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in dados {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
    saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
    let inicio = saida.len();
    saida.extend_from_slice(tipo);
    saida.extend_from_slice(dados);
    let crc = crc32(&saida[inicio..]);
    saida.extend_from_slice(&crc.to_be_bytes());
}

/// PNG em tons de cinza de 8 bits; `pixels` tem `largura * altura` bytes, linha a linha.
pub fn cinza(largura: u32, altura: u32, pixels: &[u8]) -> Vec<u8> {
    assert_eq!(
        pixels.len(),
        (largura * altura) as usize,
        "tamanho dos pixels não bate com a imagem"
    );
    codificar(largura, altura, 0, 1, pixels)
}

/// PNG RGB de 8 bits; `pixels` tem `largura * altura * 3` bytes.
pub fn rgb(largura: u32, altura: u32, pixels: &[u8]) -> Vec<u8> {
    assert_eq!(
        pixels.len(),
        (largura * altura * 3) as usize,
        "tamanho dos pixels não bate com a imagem"
    );
    codificar(largura, altura, 2, 3, pixels)
}

fn codificar(largura: u32, altura: u32, tipo_cor: u8, canais: usize, pixels: &[u8]) -> Vec<u8> {
    // cada linha ganha o byte de filtro 0 (sem filtro)
    let linha = largura as usize * canais;
    let mut bruto = Vec::with_capacity((linha + 1) * altura as usize);
    for y in 0..altura as usize {
        bruto.push(0);
        bruto.extend_from_slice(&pixels[y * linha..(y + 1) * linha]);
    }
    // zlib: cabeçalho 78 01, blocos armazenados de até 65535 bytes, Adler-32
    let mut z = vec![0x78, 0x01];
    let mut pedacos = bruto.chunks(65535).peekable();
    if pedacos.peek().is_none() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(p) = pedacos.next() {
        z.push(u8::from(pedacos.peek().is_none()));
        z.extend_from_slice(&(p.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(p.len() as u16)).to_le_bytes());
        z.extend_from_slice(p);
    }
    z.extend_from_slice(&adler32(&bruto).to_be_bytes());

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[8, tipo_cor, 0, 0, 0]);
    bloco(&mut png, b"IHDR", &ihdr);
    bloco(&mut png, b"IDAT", &z);
    bloco(&mut png, b"IEND", &[]);
    png
}
