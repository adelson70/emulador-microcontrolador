//! `desempenho medir`: roda os cenários, imprime a tabela e, se pedido, grava o JSON, compara com a
//! linha de base (falha se piorar mais que o limite) ou atualiza a linha de base.
//!
//! ```text
//! desempenho medir [--saida ARQ.json] [--comparar docs/desempenho/linha-de-base.json]
//!                  [--limite 10] [--perfil NOME] [--exigir-linha-de-base]
//!                  [--atualizar-linha-de-base ARQ.json] [--repeticoes N] [--so a,b] [--rapido]
//! desempenho adotar RESULTADO.json LINHA-DE-BASE.json   (grava o resultado como o perfil dele)
//! desempenho listar
//! ```
//!
//! Código de saída: 0 ok; 1 regressão (ou ROM ausente com `EMULADOR_EXIGIR_ROM=1`); 2 uso errado.

use desempenho::cenarios::{self, Opcoes};
use desempenho::relatorio::{self, Ambiente};
use serde_json::Value;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("medir") => medir(&args[1..]),
        Some("adotar") => adotar(&args[1..]),
        Some("listar") => {
            for c in cenarios::TODOS {
                println!("{c}");
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{}", include_str!("uso.txt"));
            ExitCode::from(2)
        }
    }
}

#[derive(Default)]
struct Args {
    saida: Option<String>,
    comparar: Option<String>,
    atualizar: Option<String>,
    perfil: Option<String>,
    limite: Option<f64>,
    exigir_base: bool,
    opcoes: Opcoes,
}

fn ler_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut valor = |nome: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{nome} precisa de um valor"))
        };
        match arg.as_str() {
            "--saida" => a.saida = Some(valor("--saida")?),
            "--comparar" => a.comparar = Some(valor("--comparar")?),
            "--atualizar-linha-de-base" => a.atualizar = Some(valor("--atualizar-linha-de-base")?),
            "--perfil" => a.perfil = Some(valor("--perfil")?),
            "--limite" => {
                a.limite = Some(
                    valor("--limite")?
                        .parse()
                        .map_err(|_| "--limite precisa de um número (% de piora tolerada)")?,
                )
            }
            "--repeticoes" => {
                a.opcoes.repeticoes = valor("--repeticoes")?
                    .parse()
                    .map_err(|_| "--repeticoes precisa de um número inteiro")?
            }
            "--so" => {
                a.opcoes.so = valor("--so")?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .collect();
                for s in &a.opcoes.so {
                    if !cenarios::TODOS.contains(&s.as_str()) {
                        return Err(format!("cenário '{s}' não existe; use `desempenho listar`"));
                    }
                }
            }
            "--rapido" => a.opcoes.repeticoes = 1,
            "--exigir-linha-de-base" => a.exigir_base = true,
            outro => return Err(format!("argumento desconhecido: {outro}")),
        }
    }
    Ok(a)
}

fn medir(args: &[String]) -> ExitCode {
    let a = match ler_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("erro: {e}\n\n{}", include_str!("uso.txt"));
            return ExitCode::from(2);
        }
    };
    if cfg!(debug_assertions) {
        eprintln!(
            "AVISO: build de depuração; os números só valem em --release \
             (cargo run --release -p desempenho -- medir)."
        );
    }
    let amb = ambiente(a.perfil.clone());
    eprintln!(
        "perfil: {} | {} | {} núcleos",
        amb.perfil, amb.cpu, amb.nucleos
    );
    let resultados = cenarios::rodar(&a.opcoes, &mut |n| eprintln!("rodando {n}..."));
    print!("\n{}", relatorio::texto(&resultados));
    let rodada = relatorio::para_json(&amb, &resultados);
    let mut codigo = ExitCode::SUCCESS;

    if let Some(arq) = &a.saida {
        if let Err(e) = gravar(arq, &rodada) {
            eprintln!("erro: {e}");
            return ExitCode::from(2);
        }
        eprintln!("resultado gravado em {arq}");
    }
    if std::env::var_os("EMULADOR_EXIGIR_ROM").is_some()
        && resultados.iter().any(|r| r.pulado.is_some())
    {
        eprintln!("ERRO: há cenários pulados e EMULADOR_EXIGIR_ROM está ligado");
        codigo = ExitCode::FAILURE;
    }
    if let Some(arq) = &a.atualizar {
        let mut lb = ler_json(arq).unwrap_or_else(|_| serde_json::json!({}));
        relatorio::atualizar_linha_de_base(&mut lb, &amb.perfil, &rodada);
        if let Err(e) = gravar(arq, &lb) {
            eprintln!("erro: {e}");
            return ExitCode::from(2);
        }
        eprintln!("linha de base '{}' atualizada em {arq}", amb.perfil);
    }
    if let Some(arq) = &a.comparar {
        let lb = match ler_json(arq) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("erro: {e}");
                return ExitCode::from(2);
            }
        };
        let limite = a.limite.unwrap_or(10.0);
        let v = relatorio::comparar(&lb, &amb.perfil, &resultados, limite);
        let texto = relatorio::texto_veredito(&v, &amb.perfil, limite);
        println!("\n{texto}");
        resumo_do_github(&texto);
        if v.perfil_ausente && a.exigir_base {
            eprintln!(
                "ERRO: sem linha de base para '{}' e --exigir-linha-de-base",
                amb.perfil
            );
            codigo = ExitCode::FAILURE;
        }
        let n = v.regressoes().count();
        if n > 0 {
            eprintln!("ERRO: {n} cenário(s) pioraram mais de {limite}% contra a linha de base");
            codigo = ExitCode::FAILURE;
        }
    }
    codigo
}

/// `adotar`: pega o JSON de uma rodada (artefato do CI, por exemplo) e grava na linha de base,
/// no perfil que a própria rodada declara.
fn adotar(args: &[String]) -> ExitCode {
    let [resultado, linha] = args else {
        eprintln!("{}", include_str!("uso.txt"));
        return ExitCode::from(2);
    };
    let rodada = match ler_json(resultado) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("erro: {e}");
            return ExitCode::from(2);
        }
    };
    let Some(perfil) = rodada["perfil"].as_str().map(str::to_string) else {
        eprintln!("erro: {resultado} não tem o campo \"perfil\"");
        return ExitCode::from(2);
    };
    let mut lb = ler_json(linha).unwrap_or_else(|_| serde_json::json!({}));
    relatorio::atualizar_linha_de_base(&mut lb, &perfil, &rodada);
    if let Err(e) = gravar(linha, &lb) {
        eprintln!("erro: {e}");
        return ExitCode::from(2);
    }
    eprintln!("perfil '{perfil}' gravado em {linha}");
    ExitCode::SUCCESS
}

fn ler_json(arq: &str) -> Result<Value, String> {
    let t = std::fs::read_to_string(arq).map_err(|e| format!("não consegui ler {arq}: {e}"))?;
    serde_json::from_str(&t).map_err(|e| format!("{arq} não é JSON válido: {e}"))
}

fn gravar(arq: &str, v: &Value) -> Result<(), String> {
    let mut texto = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    texto.push('\n');
    std::fs::write(arq, texto).map_err(|e| format!("não consegui gravar {arq}: {e}"))
}

/// No GitHub Actions, acrescenta a comparação ao resumo do job.
fn resumo_do_github(texto: &str) {
    if let Some(caminho) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(caminho)
        {
            let _ = writeln!(f, "{texto}");
        }
    }
}

fn ambiente(perfil: Option<String>) -> Ambiente {
    let so = std::env::consts::OS;
    let arq = std::env::consts::ARCH;
    let origem = if std::env::var_os("GITHUB_ACTIONS").is_some() {
        "ci"
    } else {
        "local"
    };
    Ambiente {
        perfil: perfil.unwrap_or_else(|| format!("{origem}-{so}-{arq}")),
        versao: env!("CARGO_PKG_VERSION").into(),
        commit: commit(),
        data: data_utc(),
        cpu: nome_da_cpu(),
        nucleos: std::thread::available_parallelism().map_or(1, |n| n.get()),
        so: so.into(),
        arquitetura: arq.into(),
    }
}

fn commit() -> String {
    if let Ok(sha) = std::env::var("GITHUB_SHA") {
        return sha.chars().take(10).collect();
    }
    std::process::Command::new("git")
        .args(["rev-parse", "--short=10", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "desconhecido".into())
}

fn nome_da_cpu() -> String {
    if let Ok(t) = std::fs::read_to_string("/proc/cpuinfo") {
        for chave in ["model name", "Model", "Hardware"] {
            if let Some(l) = t.lines().find(|l| l.starts_with(chave)) {
                if let Some((_, v)) = l.split_once(':') {
                    return v.trim().to_string();
                }
            }
        }
    }
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "desconhecida".into())
}

/// Data e hora UTC (AAAA-MM-DDThh:mm:ssZ) sem biblioteca de datas (algoritmo de Howard Hinnant).
fn data_utc() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (dias, resto) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}
