//! Resultado das medições: tipos, JSON, comparação com a linha de base e texto de terminal.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Versão do formato dos arquivos JSON (resultado e linha de base).
pub const FORMATO: u64 = 1;

/// Para a métrica-chave, maior é melhor ou menor é melhor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentido {
    MaiorMelhor,
    MenorMelhor,
}

impl Sentido {
    pub fn nome(self) -> &'static str {
        match self {
            Sentido::MaiorMelhor => "maior_melhor",
            Sentido::MenorMelhor => "menor_melhor",
        }
    }
}

/// O resultado de um cenário: todas as métricas e qual delas decide a regressão.
#[derive(Clone, Debug)]
pub struct Resultado {
    pub nome: String,
    /// Nome da métrica que entra na comparação com a linha de base.
    pub chave: &'static str,
    pub sentido: Sentido,
    pub metricas: BTreeMap<String, f64>,
    /// Entra na comparação com a linha de base? Falso para o que depende de outros processos
    /// da máquina (ex.: vários chips em threads); o número sai na tabela e no JSON.
    pub comparar: bool,
    /// Motivo de o cenário não ter rodado (ex.: sem ROM); `metricas` fica vazio.
    pub pulado: Option<String>,
}

impl Resultado {
    pub fn novo(nome: &str, chave: &'static str, sentido: Sentido) -> Self {
        Resultado {
            nome: nome.into(),
            chave,
            sentido,
            metricas: BTreeMap::new(),
            comparar: true,
            pulado: None,
        }
    }

    pub fn pulado(nome: &str, motivo: impl Into<String>) -> Self {
        let mut r = Self::novo(nome, "", Sentido::MaiorMelhor);
        r.pulado = Some(motivo.into());
        r
    }

    pub fn com(mut self, metrica: &str, valor: f64) -> Self {
        self.metricas.insert(metrica.into(), valor);
        self
    }

    /// Só informativo: não entra na comparação com a linha de base.
    pub fn informativo(mut self) -> Self {
        self.comparar = false;
        self
    }

    pub fn valor_chave(&self) -> Option<f64> {
        self.metricas.get(self.chave).copied()
    }
}

/// Onde e quando a medição foi feita.
#[derive(Clone, Debug)]
pub struct Ambiente {
    pub perfil: String,
    pub versao: String,
    pub commit: String,
    pub data: String,
    pub cpu: String,
    pub nucleos: usize,
    pub so: String,
    pub arquitetura: String,
}

/// Monta o JSON de uma rodada.
pub fn para_json(amb: &Ambiente, resultados: &[Resultado]) -> Value {
    let mut cenarios = Map::new();
    for r in resultados {
        let v = match &r.pulado {
            Some(motivo) => json!({ "pulado": motivo }),
            None => json!({
                "chave": r.chave,
                "sentido": r.sentido.nome(),
                "comparar": r.comparar,
                "metricas": r.metricas.iter().map(|(k, v)| (k.clone(), arredondar(*v))).collect::<BTreeMap<_, _>>(),
            }),
        };
        cenarios.insert(r.nome.clone(), v);
    }
    json!({
        "formato": FORMATO,
        "perfil": amb.perfil,
        "versao": amb.versao,
        "commit": amb.commit,
        "data": amb.data,
        "maquina": {
            "cpu": amb.cpu,
            "nucleos": amb.nucleos,
            "so": amb.so,
            "arquitetura": amb.arquitetura,
        },
        "cenarios": cenarios,
    })
}

/// 4 algarismos significativos: JSON legível e sem falsa precisão.
fn arredondar(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let casas = 3 - v.abs().log10().floor() as i32;
    let f = 10f64.powi(casas);
    (v * f).round() / f
}

/// Uma linha da comparação.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparacao {
    pub cenario: String,
    pub chave: String,
    pub base: f64,
    pub atual: f64,
    /// Piora em % (positivo = pior, negativo = melhor).
    pub piora_pct: f64,
    pub regrediu: bool,
}

/// O que a comparação concluiu.
#[derive(Debug, Default)]
pub struct Veredito {
    pub linhas: Vec<Comparacao>,
    /// Cenários sem valor na linha de base (ou pulados): só avisados, não falham.
    pub sem_base: Vec<String>,
    /// A linha de base não tem o perfil pedido.
    pub perfil_ausente: bool,
}

impl Veredito {
    pub fn regressoes(&self) -> impl Iterator<Item = &Comparacao> {
        self.linhas.iter().filter(|c| c.regrediu)
    }
}

/// Compara o resultado com o perfil da linha de base. `limite_pct`: piora tolerada (10 = 10%).
pub fn comparar(
    linha_de_base: &Value,
    perfil: &str,
    resultados: &[Resultado],
    limite_pct: f64,
) -> Veredito {
    let mut v = Veredito::default();
    let Some(perfil_base) = linha_de_base["perfis"].get(perfil).filter(|p| !p.is_null()) else {
        v.perfil_ausente = true;
        return v;
    };
    for r in resultados.iter().filter(|r| r.comparar) {
        let Some(atual) = r.valor_chave() else {
            v.sem_base.push(format!("{} (pulado ou sem valor)", r.nome));
            continue;
        };
        let base = perfil_base["cenarios"][&r.nome]["metricas"][r.chave].as_f64();
        let Some(base) = base.filter(|b| *b > 0.0) else {
            v.sem_base.push(r.nome.clone());
            continue;
        };
        let piora = match r.sentido {
            Sentido::MaiorMelhor => (base - atual) / base * 100.0,
            Sentido::MenorMelhor => (atual - base) / base * 100.0,
        };
        v.linhas.push(Comparacao {
            cenario: r.nome.clone(),
            chave: r.chave.into(),
            base,
            atual,
            piora_pct: piora,
            regrediu: piora > limite_pct,
        });
    }
    v
}

/// Grava (ou troca) o perfil na linha de base, mantendo os outros perfis.
pub fn atualizar_linha_de_base(linha_de_base: &mut Value, perfil: &str, rodada: &Value) {
    if !linha_de_base.is_object() {
        *linha_de_base = json!({});
    }
    linha_de_base["formato"] = json!(FORMATO);
    if !linha_de_base["perfis"].is_object() {
        linha_de_base["perfis"] = json!({});
    }
    linha_de_base["perfis"][perfil] = rodada.clone();
}

/// Tabela de texto para o terminal e o resumo do CI.
pub fn texto(resultados: &[Resultado]) -> String {
    let mut s = String::new();
    for r in resultados {
        if let Some(motivo) = &r.pulado {
            s += &format!("{:<22} PULADO: {motivo}\n", r.nome);
            continue;
        }
        let mut partes = Vec::new();
        for (k, v) in &r.metricas {
            let marca = if k == r.chave && r.comparar { "*" } else { "" };
            partes.push(format!("{marca}{k}={}", formatar(*v)));
        }
        s += &format!("{:<22} {}\n", r.nome, partes.join("  "));
    }
    s += "(* = métrica comparada com a linha de base)\n";
    s
}

fn formatar(v: f64) -> String {
    let a = v.abs();
    if a >= 1000.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.3}")
    }
}

/// Texto da comparação (Markdown simples, serve para o resumo do GitHub Actions).
pub fn texto_veredito(v: &Veredito, perfil: &str, limite_pct: f64) -> String {
    if v.perfil_ausente {
        return format!(
            "Linha de base sem o perfil `{perfil}`: nada comparado. Para adotar esta rodada, \
             rode `desempenho medir --atualizar-linha-de-base docs/desempenho/linha-de-base.json \
             --perfil {perfil}` e confirme o arquivo.\n"
        );
    }
    let mut s =
        format!("Comparação com a linha de base (perfil `{perfil}`, limite {limite_pct}%)\n\n");
    s += "| cenário | métrica | base | atual | piora | |\n|---|---|---|---|---|---|\n";
    for c in &v.linhas {
        s += &format!(
            "| {} | {} | {} | {} | {:+.1}% | {} |\n",
            c.cenario,
            c.chave,
            formatar(c.base),
            formatar(c.atual),
            c.piora_pct,
            if c.regrediu { "REGREDIU" } else { "ok" }
        );
    }
    for n in &v.sem_base {
        s += &format!("\nSem valor na linha de base: {n}\n");
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    fn base(valor: f64) -> Value {
        json!({"perfis": {"p": {"cenarios": {"c": {"metricas": {"fator": valor, "ms": valor}}}}}})
    }

    fn res(chave: &'static str, sentido: Sentido, valor: f64) -> Vec<Resultado> {
        vec![Resultado::novo("c", chave, sentido).com(chave, valor)]
    }

    #[test]
    fn maior_melhor_cai_mais_de_10_por_cento_regride() {
        let v = comparar(
            &base(100.0),
            "p",
            &res("fator", Sentido::MaiorMelhor, 89.0),
            10.0,
        );
        assert!(v.linhas[0].regrediu);
        assert!((v.linhas[0].piora_pct - 11.0).abs() < 1e-9);
        let v = comparar(
            &base(100.0),
            "p",
            &res("fator", Sentido::MaiorMelhor, 91.0),
            10.0,
        );
        assert!(!v.linhas[0].regrediu);
    }

    #[test]
    fn menor_melhor_sobe_mais_de_10_por_cento_regride() {
        let v = comparar(
            &base(100.0),
            "p",
            &res("ms", Sentido::MenorMelhor, 111.0),
            10.0,
        );
        assert!(v.linhas[0].regrediu);
        let v = comparar(
            &base(100.0),
            "p",
            &res("ms", Sentido::MenorMelhor, 60.0),
            10.0,
        );
        assert!(!v.linhas[0].regrediu);
        assert!(v.linhas[0].piora_pct < 0.0);
    }

    #[test]
    fn perfil_ou_cenario_ausente_nao_falha() {
        let v = comparar(
            &base(100.0),
            "outro",
            &res("ms", Sentido::MenorMelhor, 1.0),
            10.0,
        );
        assert!(v.perfil_ausente && v.regressoes().count() == 0);
        let r = vec![Resultado::novo("novo", "ms", Sentido::MenorMelhor).com("ms", 1.0)];
        let v = comparar(&base(100.0), "p", &r, 10.0);
        assert_eq!(v.sem_base, vec!["novo".to_string()]);
    }

    #[test]
    fn atualizar_mantem_os_outros_perfis() {
        let mut lb = json!({"formato": 1, "perfis": {"a": {"x": 1}}});
        atualizar_linha_de_base(&mut lb, "b", &json!({"y": 2}));
        assert_eq!(lb["perfis"]["a"]["x"], 1);
        assert_eq!(lb["perfis"]["b"]["y"], 2);
    }

    #[test]
    fn informativo_nao_entra_na_comparacao() {
        let r = vec![Resultado::novo("c", "ms", Sentido::MenorMelhor)
            .com("ms", 500.0)
            .informativo()];
        let v = comparar(&base(100.0), "p", &r, 10.0);
        assert!(v.linhas.is_empty() && v.sem_base.is_empty());
    }

    #[test]
    fn arredonda_com_4_algarismos() {
        assert_eq!(arredondar(123456.0), 123500.0);
        assert_eq!(arredondar(0.0123456), 0.01235);
        assert_eq!(arredondar(0.0), 0.0);
    }

    #[test]
    fn json_ida_e_volta_compara_igual() {
        let amb = Ambiente {
            perfil: "p".into(),
            versao: "0".into(),
            commit: "c".into(),
            data: "d".into(),
            cpu: "x".into(),
            nucleos: 1,
            so: "s".into(),
            arquitetura: "a".into(),
        };
        let rs = res("fator", Sentido::MaiorMelhor, 50.0);
        let rodada = para_json(&amb, &rs);
        let mut lb = json!({});
        atualizar_linha_de_base(&mut lb, "p", &rodada);
        let v = comparar(&lb, "p", &rs, 10.0);
        assert_eq!(v.linhas.len(), 1);
        assert!(v.linhas[0].piora_pct.abs() < 1e-9);
    }
}
