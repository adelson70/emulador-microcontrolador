//! `cargo bench -p desempenho`: roda todos os cenários em modo completo (3 rodadas) e imprime a
//! tabela. Sem harness do libtest: a comparação com a linha de base e o JSON ficam no binário
//! `desempenho medir` (é o que o CI usa).

use desempenho::cenarios::{self, Opcoes};
use desempenho::relatorio;

fn main() {
    let resultados = cenarios::rodar(&Opcoes::default(), &mut |n| eprintln!("rodando {n}..."));
    print!("{}", relatorio::texto(&resultados));
}
