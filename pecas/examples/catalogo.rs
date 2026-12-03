//! Imprime em Markdown a lista de peças (pinos e propriedades) para o catálogo e a doc.
//! Uso: `cargo run -p pecas --example catalogo`.

fn main() {
    for t in pecas::tipos() {
        println!("### {} (`{}`)\n", t.nome, t.id);
        println!(
            "Pinos: {}\n",
            t.pinos
                .iter()
                .map(|p| format!("`{p}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if t.propriedades.is_empty() {
            println!("Sem propriedades.\n");
            continue;
        }
        println!("| Propriedade | Padrão | Faixa | Unidade | O que faz |\n|---|---|---|---|---|");
        for p in t.propriedades {
            println!(
                "| `{}` | {} | {} a {} | {} | {} |",
                p.nome, p.padrao, p.min, p.max, p.unidade, p.descricao
            );
        }
        println!();
    }
}
