//! Desenha `assets/logo.svg` (resvg) nos tamanhos que o Tauri pede e grava em `app/desktop/icons/`:
//! PNGs para Linux e para a janela, `icon.ico` (vários tamanhos) para o Windows. Nada é desenhado à
//! mão: muda o logo, roda de novo.

use std::path::{Path, PathBuf};

/// (arquivo, lado em pixels).
const PNGS: [(&str, u32); 5] = [
    ("32x32.png", 32),
    ("64x64.png", 64),
    ("128x128.png", 128),
    ("128x128@2x.png", 256),
    ("icon.png", 512),
];

/// Tamanhos dentro do `.ico` (o Windows escolhe conforme a tela e o zoom).
const ICO: [u32; 6] = [16, 24, 32, 48, 64, 256];

fn raiz() -> PathBuf {
    // ferramentas/icones -> app/desktop -> raiz do repositório.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

fn desenhar(arvore: &resvg::usvg::Tree, lado: u32) -> resvg::tiny_skia::Pixmap {
    let mut px = resvg::tiny_skia::Pixmap::new(lado, lado).expect("tamanho válido");
    let t = arvore.size();
    let escala = lado as f32 / t.width().max(t.height());
    resvg::render(
        arvore,
        resvg::tiny_skia::Transform::from_scale(escala, escala),
        &mut px.as_mut(),
    );
    px
}

fn main() {
    let raiz = raiz();
    let svg = std::fs::read(raiz.join("assets/logo.svg")).expect("ler assets/logo.svg");
    let arvore = resvg::usvg::Tree::from_data(&svg, &resvg::usvg::Options::default())
        .expect("logo.svg válido");
    let saida = raiz.join("app/desktop/icons");
    std::fs::create_dir_all(&saida).expect("criar app/desktop/icons");

    for (nome, lado) in PNGS {
        let png = desenhar(&arvore, lado).encode_png().expect("codificar PNG");
        std::fs::write(saida.join(nome), png).expect("gravar PNG");
        println!("{nome} ({lado}x{lado})");
    }

    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for lado in ICO {
        // tiny-skia guarda RGBA pré-multiplicado; o .ico quer RGBA comum.
        let px = desenhar(&arvore, lado);
        let rgba: Vec<u8> = px
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        let img = ico::IconImage::from_rgba_data(lado, lado, rgba);
        dir.add_entry(ico::IconDirEntry::encode(&img).expect("codificar entrada do .ico"));
    }
    let arq = std::fs::File::create(saida.join("icon.ico")).expect("criar icon.ico");
    dir.write(arq).expect("gravar icon.ico");
    println!("icon.ico ({ICO:?})");
}
