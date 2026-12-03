//! Peças declarativas (D7): JSON + SVG numa pasta do usuário, sem código.
//!
//! Cada peça é um `<nome>.json` com o desenho num `.svg` da mesma pasta. O JSON descreve os
//! pinos (nome e posição no desenho) e um comportamento simples: `led`, `chave` ou
//! `display-segmentos`. O formato está em `exemplos/pecas/README.md`.
//!
//! Depois de `carregar_pasta` (ou `registrar`), `pecas::info(id)` e `pecas::criar(id)` acham a
//! peça como se fosse nativa; o `InfoTipo::criar` dela também funciona (cada peça registrada
//! ocupa uma das `MAX_DECLARATIVAS` vagas, cada vaga com a sua função de criar). O registro é
//! global no processo; registrar de novo o mesmo id troca a definição.
//!
//! Segurança: o SVG é recusado se tiver script, `on…=`, `foreignObject`, DOCTYPE/ENTITY ou
//! referência externa (`href`/`url()` só aceitam `#id` interno, D18). Arquivos com mais de
//! 64 KiB (JSON) ou 256 KiB (SVG), links simbólicos e nomes de arquivo com caminho são
//! recusados.

use crate::json::{self, Valor};
use crate::tipos::*;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub const FORMATO: f64 = 1.0;
pub const MAX_DECLARATIVAS: usize = 64;
pub const MAX_JSON: u64 = 64 * 1024;
pub const MAX_SVG: u64 = 256 * 1024;
pub const MAX_PINOS: usize = 64;

/// Nomes dos segmentos, na ordem dos bits (bit 0 = a … bit 7 = dp).
pub const SEGMENTOS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "dp"];

#[derive(Clone, Debug, PartialEq)]
pub struct PinoDeclarado {
    pub nome: String,
    /// Posição no desenho, nas unidades do `viewBox`.
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Comportamento {
    /// Acende com o ânodo alto e o cátodo baixo. `elemento` = id no SVG que acende.
    Led {
        anodo: usize,
        catodo: usize,
        elemento: String,
        cor: String,
    },
    /// Contato entre `a` e `b`, ligado pela propriedade `ligada`.
    Chave {
        a: usize,
        b: usize,
        elemento: String,
        inicial: bool,
    },
    /// Um dígito de 7 segmentos (+ ponto opcional).
    Segmentos {
        pinos: [Option<usize>; 8],
        comum: usize,
        anodo_comum: bool,
        elementos: Box<[Option<String>; 8]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Definicao {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    /// Nome do arquivo do desenho e o conteúdo dele.
    pub arquivo_svg: String,
    pub svg: String,
    pub largura: f64,
    pub altura: f64,
    pub pinos: Vec<PinoDeclarado>,
    pub comportamento: Comportamento,
}

// ---------------------------------------------------------------------------------------------
// Validação

fn id_valido(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn nome_pino_valido(s: &str) -> bool {
    (1..=16).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | '.'))
}

/// Nome de arquivo sem caminho: letras, dígitos, `-`, `_`, `.`; termina em `.svg`.
fn arquivo_svg_valido(s: &str) -> bool {
    (5..=80).contains(&s.len())
        && !s.starts_with('.')
        && s.to_ascii_lowercase().ends_with(".svg")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !s.contains("..")
}

/// Problemas de segurança e forma num SVG (vazio = aceito).
pub fn validar_svg(svg: &str) -> Vec<String> {
    let mut erros = vec![];
    if svg.len() as u64 > MAX_SVG {
        erros.push(format!("SVG com mais de {} KiB", MAX_SVG / 1024));
        return erros;
    }
    let min = svg.to_ascii_lowercase();
    if !min.contains("<svg") {
        erros.push("o desenho não é SVG (falta <svg>)".into());
    }
    for proibido in [
        "<script",
        "<foreignobject",
        "<!doctype",
        "<!entity",
        "<iframe",
        "<embed",
        "<object",
        "javascript:",
        "@import",
    ] {
        if min.contains(proibido) {
            erros.push(format!("SVG com {proibido} (não permitido)"));
        }
    }
    let b = min.as_bytes();
    // atributos de evento: on<letras> = …
    for i in 0..b.len().saturating_sub(3) {
        let antes_ok = i == 0 || b[i - 1].is_ascii_whitespace();
        if antes_ok && b[i] == b'o' && b[i + 1] == b'n' && b[i + 2].is_ascii_alphabetic() {
            let mut j = i + 2;
            while j < b.len() && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if b.get(j) == Some(&b'=') {
                erros.push(format!(
                    "SVG com atributo de evento ({}…)",
                    &min[i..(i + 12).min(min.len())]
                ));
                break;
            }
        }
    }
    // href="…" e url(…) só para dentro do próprio desenho
    let mut resto = min.as_str();
    while let Some(p) = resto.find("href") {
        let depois = resto[p + 4..].trim_start();
        if let Some(v) = depois.strip_prefix('=') {
            let v = v.trim_start().trim_start_matches(['"', '\'']);
            if !v.starts_with('#') {
                erros.push("SVG com href para fora do desenho (só #id é aceito)".into());
                break;
            }
        }
        resto = &resto[p + 4..];
    }
    let mut resto = min.as_str();
    while let Some(p) = resto.find("url(") {
        let v = resto[p + 4..].trim_start().trim_start_matches(['"', '\'']);
        if !v.starts_with('#') {
            erros.push("SVG com url() para fora do desenho (só #id é aceito)".into());
            break;
        }
        resto = &resto[p + 4..];
    }
    erros
}

/// O SVG tem um elemento com `id="…"`?
pub fn svg_tem_id(svg: &str, id: &str) -> bool {
    svg.contains(&format!("id=\"{id}\"")) || svg.contains(&format!("id='{id}'"))
}

/// Lê e valida uma definição. `ler_svg(nome)` devolve o conteúdo do desenho citado no JSON.
pub fn ler_definicao(
    texto_json: &str,
    ler_svg: impl Fn(&str) -> Result<String, String>,
) -> Result<Definicao, Vec<String>> {
    let v = json::ler(texto_json).map_err(|e| vec![e])?;
    if v.objeto().is_none() {
        return Err(vec!["o JSON tem que ser um objeto".into()]);
    }
    let mut erros: Vec<String> = vec![];
    let texto = |c: &str| v.campo(c).and_then(Valor::texto).map(str::to_string);
    let num = |c: &str| v.campo(c).and_then(Valor::num);

    const CAMPOS: [&str; 9] = [
        "formato",
        "id",
        "nome",
        "descricao",
        "desenho",
        "largura",
        "altura",
        "pinos",
        "comportamento",
    ];
    for (k, _) in v.objeto().unwrap_or(&[]) {
        if !CAMPOS.contains(&k.as_str()) {
            erros.push(format!("campo desconhecido \"{k}\""));
        }
    }
    if num("formato") != Some(FORMATO) {
        erros.push(format!("\"formato\" tem que ser {FORMATO}"));
    }
    let id = texto("id").unwrap_or_default();
    if !id_valido(&id) {
        erros.push("\"id\": 1 a 40 caracteres a-z, 0-9 e '-', começando por letra".into());
    } else if crate::tipos().iter().any(|t| t.id == id) {
        erros.push(format!("\"id\" {id} já é de uma peça nativa"));
    }
    let nome = texto("nome").unwrap_or_default();
    if nome.trim().is_empty() || nome.chars().count() > 80 {
        erros.push("\"nome\": texto de 1 a 80 caracteres".into());
    }
    let descricao = texto("descricao").unwrap_or_default();
    if descricao.chars().count() > 500 {
        erros.push("\"descricao\": no máximo 500 caracteres".into());
    }
    let largura = num("largura").unwrap_or(0.0);
    let altura = num("altura").unwrap_or(0.0);
    for (n, x) in [("largura", largura), ("altura", altura)] {
        if !(x > 0.0 && x <= 2000.0) {
            erros.push(format!("\"{n}\": número de 0 a 2000"));
        }
    }

    // pinos
    let mut pinos: Vec<PinoDeclarado> = vec![];
    match v.campo("pinos").and_then(Valor::lista) {
        Some(l) if !l.is_empty() && l.len() <= MAX_PINOS => {
            for (i, p) in l.iter().enumerate() {
                let nome = p.campo("nome").and_then(Valor::texto).unwrap_or_default();
                let x = p.campo("x").and_then(Valor::num);
                let y = p.campo("y").and_then(Valor::num);
                if !nome_pino_valido(nome) {
                    erros.push(format!("pino {}: nome inválido \"{nome}\"", i + 1));
                } else if pinos.iter().any(|q| q.nome == nome) {
                    erros.push(format!("pino {nome} repetido"));
                }
                match (x, y) {
                    (Some(x), Some(y))
                        if (0.0..=largura).contains(&x) && (0.0..=altura).contains(&y) =>
                    {
                        pinos.push(PinoDeclarado {
                            nome: nome.to_string(),
                            x,
                            y,
                        })
                    }
                    _ => erros.push(format!(
                        "pino {}: x e y têm que estar dentro do desenho",
                        i + 1
                    )),
                }
            }
        }
        _ => erros.push(format!("\"pinos\": lista de 1 a {MAX_PINOS} pinos")),
    }

    // desenho
    let arquivo_svg = texto("desenho").unwrap_or_default();
    let mut svg = String::new();
    if !arquivo_svg_valido(&arquivo_svg) {
        erros.push(
            "\"desenho\": nome de arquivo .svg na mesma pasta (sem caminho, só a-z, 0-9, -, _ e .)"
                .into(),
        );
    } else {
        match ler_svg(&arquivo_svg) {
            Ok(s) => {
                let e = validar_svg(&s);
                if e.is_empty() {
                    svg = s;
                } else {
                    erros.extend(e.into_iter().map(|x| format!("{arquivo_svg}: {x}")));
                }
            }
            Err(e) => erros.push(format!("{arquivo_svg}: {e}")),
        }
    }

    // comportamento
    let pino = |nome: Option<&str>, erros: &mut Vec<String>, papel: &str| -> usize {
        match nome.and_then(|n| pinos.iter().position(|p| p.nome == n)) {
            Some(i) => i,
            None => {
                erros.push(format!("comportamento: \"{papel}\" não é um pino da peça"));
                0
            }
        }
    };
    let elemento = |c: &Valor, campo: &str, erros: &mut Vec<String>| -> String {
        let e = c
            .campo(campo)
            .and_then(Valor::texto)
            .unwrap_or_default()
            .to_string();
        if e.is_empty() {
            erros.push(format!("comportamento: falta \"{campo}\" (id no SVG)"));
        } else if !svg.is_empty() && !svg_tem_id(&svg, &e) {
            erros.push(format!("comportamento: o SVG não tem id=\"{e}\""));
        }
        e
    };
    let c = v.campo("comportamento").cloned().unwrap_or(Valor::Nulo);
    let tipo = c.campo("tipo").and_then(Valor::texto).unwrap_or_default();
    let ctexto = |k: &str| c.campo(k).and_then(Valor::texto);
    let comportamento = match tipo {
        "led" => Some(Comportamento::Led {
            anodo: pino(ctexto("anodo"), &mut erros, "anodo"),
            catodo: pino(ctexto("catodo"), &mut erros, "catodo"),
            elemento: elemento(&c, "elemento", &mut erros),
            cor: ctexto("cor").unwrap_or("#ff0000").to_string(),
        }),
        "chave" => Some(Comportamento::Chave {
            a: pino(ctexto("a"), &mut erros, "a"),
            b: pino(ctexto("b"), &mut erros, "b"),
            elemento: elemento(&c, "elemento", &mut erros),
            inicial: c.campo("inicial").and_then(Valor::bool).unwrap_or(false),
        }),
        "display-segmentos" => {
            let mut ps = [None; 8];
            let mut es: [Option<String>; 8] = Default::default();
            let mapa = c.campo("segmentos").cloned().unwrap_or(Valor::Nulo);
            let elems = c.campo("elementos").cloned().unwrap_or(Valor::Nulo);
            for (i, s) in SEGMENTOS.iter().enumerate() {
                let nome_pino = mapa.campo(s).and_then(Valor::texto);
                if nome_pino.is_none() && i == 7 {
                    continue; // ponto é opcional
                }
                ps[i] = Some(pino(nome_pino, &mut erros, &format!("segmentos.{s}")));
                es[i] = Some(elemento(&elems, s, &mut erros));
            }
            if let Some(o) = mapa.objeto() {
                for (k, _) in o {
                    if !SEGMENTOS.contains(&k.as_str()) {
                        erros.push(format!("segmento desconhecido \"{k}\" (use a..g e dp)"));
                    }
                }
            }
            Some(Comportamento::Segmentos {
                pinos: ps,
                comum: pino(ctexto("comum"), &mut erros, "comum"),
                anodo_comum: c
                    .campo("anodo_comum")
                    .and_then(Valor::bool)
                    .unwrap_or(false),
                elementos: Box::new(es),
            })
        }
        _ => {
            erros.push("\"comportamento.tipo\": led, chave ou display-segmentos".into());
            None
        }
    };

    match comportamento {
        Some(comportamento) if erros.is_empty() => Ok(Definicao {
            id,
            nome,
            descricao,
            arquivo_svg,
            svg,
            largura,
            altura,
            pinos,
            comportamento,
        }),
        _ => Err(erros),
    }
}

// ---------------------------------------------------------------------------------------------
// Registro global

struct Registrada {
    info: &'static InfoTipo,
    def: Arc<Definicao>,
}

static REGISTRO: Mutex<Vec<Registrada>> = Mutex::new(Vec::new());

fn registro() -> std::sync::MutexGuard<'static, Vec<Registrada>> {
    REGISTRO.lock().unwrap_or_else(|e| e.into_inner())
}

fn criar_vaga(i: usize) -> Box<dyn Peca> {
    let (info, def) = {
        let r = registro();
        let x = &r[i];
        (x.info, x.def.clone())
    };
    Box::new(PecaDeclarativa::nova(info, def))
}

macro_rules! criadores {
    ($($i:literal)*) => {
        [$({
            fn f() -> Box<dyn Peca> {
                criar_vaga($i)
            }
            f as fn() -> Box<dyn Peca>
        }),*]
    };
}

/// Uma função de criar por vaga (o `InfoTipo::criar` é um ponteiro sem contexto).
const CRIADORES: [fn() -> Box<dyn Peca>; MAX_DECLARATIVAS] = criadores!(
    0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
    32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61
    62 63
);

fn vazar(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

const PROP_LIGADA: &str = "ligada";

/// Monta o `InfoTipo` estático da definição (a memória fica até o fim do processo; uma vez por
/// registro).
fn info_de(def: &Definicao, vaga: usize) -> &'static InfoTipo {
    let pinos: Vec<&'static str> = def.pinos.iter().map(|p| vazar(&p.nome)).collect();
    let propriedades: Vec<InfoPropriedade> = match def.comportamento {
        Comportamento::Chave { inicial, .. } => vec![InfoPropriedade {
            nome: PROP_LIGADA,
            padrao: f64::from(u8::from(inicial)),
            min: 0.0,
            max: 1.0,
            unidade: "",
            descricao: "1 = contato fechado.",
        }],
        _ => vec![],
    };
    Box::leak(Box::new(InfoTipo {
        id: vazar(&def.id),
        nome: vazar(&def.nome),
        pinos: Box::leak(pinos.into_boxed_slice()),
        propriedades: Box::leak(propriedades.into_boxed_slice()),
        criar: CRIADORES[vaga],
    }))
}

/// Registra uma definição já validada. Mesmo id = troca a definição (na mesma vaga).
pub fn registrar(def: Definicao) -> Result<&'static InfoTipo, String> {
    if crate::tipos().iter().any(|t| t.id == def.id) {
        return Err(format!("{} já é uma peça nativa", def.id));
    }
    let mut r = registro();
    let vaga = match r.iter().position(|x| x.def.id == def.id) {
        Some(i) => i,
        None if r.len() >= MAX_DECLARATIVAS => {
            return Err(format!(
                "limite de {MAX_DECLARATIVAS} peças declarativas por execução"
            ))
        }
        None => r.len(),
    };
    let info = info_de(&def, vaga);
    let nova = Registrada {
        info,
        def: Arc::new(def),
    };
    if vaga == r.len() {
        r.push(nova);
    } else {
        r[vaga] = nova;
    }
    Ok(info)
}

/// Tipos declarativos registrados, na ordem de registro.
pub fn tipos() -> Vec<&'static InfoTipo> {
    registro().iter().map(|x| x.info).collect()
}

pub fn info(id: &str) -> Option<&'static InfoTipo> {
    registro().iter().find(|x| x.def.id == id).map(|x| x.info)
}

/// A definição (desenho, posição dos pinos, ids do SVG) de uma peça registrada.
pub fn definicao(id: &str) -> Option<Arc<Definicao>> {
    registro()
        .iter()
        .find(|x| x.def.id == id)
        .map(|x| x.def.clone())
}

/// Resultado de `carregar_pasta`.
#[derive(Debug, Default)]
pub struct Relatorio {
    /// Ids registrados.
    pub carregadas: Vec<String>,
    /// (arquivo, problemas) dos que foram recusados.
    pub erros: Vec<(String, Vec<String>)>,
}

/// Lê um arquivo pequeno da pasta, recusando link simbólico e tamanho acima do limite.
fn ler_arquivo(pasta: &Path, nome: &str, limite: u64) -> Result<String, String> {
    let caminho = pasta.join(nome);
    let meta = std::fs::symlink_metadata(&caminho).map_err(|e| format!("não abriu: {e}"))?;
    if !meta.file_type().is_file() {
        return Err("não é um arquivo comum (link simbólico ou pasta)".into());
    }
    if meta.len() > limite {
        return Err(format!("arquivo com mais de {} KiB", limite / 1024));
    }
    std::fs::read_to_string(&caminho).map_err(|e| format!("não leu como texto UTF-8: {e}"))
}

/// Lê todos os `*.json` da pasta (sem entrar em subpastas), valida e registra os válidos.
pub fn carregar_pasta(pasta: &Path) -> Result<Relatorio, String> {
    let mut arquivos: Vec<String> = std::fs::read_dir(pasta)
        .map_err(|e| format!("não abriu a pasta {}: {e}", pasta.display()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.to_ascii_lowercase().ends_with(".json"))
        .collect();
    arquivos.sort();
    let mut rel = Relatorio::default();
    for (i, arq) in arquivos.iter().enumerate() {
        if i >= MAX_DECLARATIVAS {
            rel.erros.push((
                arq.clone(),
                vec![format!("mais de {MAX_DECLARATIVAS} arquivos na pasta")],
            ));
            continue;
        }
        let res = ler_arquivo(pasta, arq, MAX_JSON)
            .map_err(|e| vec![e])
            .and_then(|txt| ler_definicao(&txt, |svg| ler_arquivo(pasta, svg, MAX_SVG)))
            .and_then(|def| registrar(def).map_err(|e| vec![e]));
        match res {
            Ok(info) => rel.carregadas.push(info.id.to_string()),
            Err(e) => rel.erros.push((arq.clone(), e)),
        }
    }
    Ok(rel)
}

// ---------------------------------------------------------------------------------------------
// A peça

pub struct PecaDeclarativa {
    info: &'static InfoTipo,
    def: Arc<Definicao>,
    niveis: Vec<Nivel>,
    ligada: bool,
    inicial_pendente: bool,
}

impl PecaDeclarativa {
    pub fn nova(info: &'static InfoTipo, def: Arc<Definicao>) -> Self {
        let n = def.pinos.len();
        let inicial = matches!(
            def.comportamento,
            Comportamento::Chave { inicial: true, .. }
        );
        PecaDeclarativa {
            info,
            def,
            niveis: vec![Nivel::Baixo; n],
            ligada: inicial,
            inicial_pendente: inicial,
        }
    }

    pub fn definicao(&self) -> &Definicao {
        &self.def
    }

    /// LED aceso / chave ligada / algum segmento aceso.
    pub fn aceso(&self) -> bool {
        match &self.def.comportamento {
            Comportamento::Led { anodo, catodo, .. } => {
                self.niveis[*anodo].alto() && !self.niveis[*catodo].alto()
            }
            Comportamento::Chave { .. } => self.ligada,
            Comportamento::Segmentos { .. } => self.segmentos() != 0,
        }
    }

    /// Segmentos acesos agora (bit 0 = a … bit 7 = dp); 0 para outros comportamentos.
    pub fn segmentos(&self) -> u8 {
        let Comportamento::Segmentos {
            pinos,
            comum,
            anodo_comum,
            ..
        } = &self.def.comportamento
        else {
            return 0;
        };
        if self.niveis[*comum].alto() != *anodo_comum {
            return 0;
        }
        pinos
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_some_and(|p| self.niveis[p].alto() != *anodo_comum))
            .fold(0, |a, (i, _)| a | (1 << i))
    }

    /// Ids do SVG que a interface deve mostrar "acesos" agora.
    pub fn elementos_acesos(&self) -> Vec<&str> {
        match &self.def.comportamento {
            Comportamento::Led { elemento, .. } | Comportamento::Chave { elemento, .. } => {
                if self.aceso() {
                    vec![elemento.as_str()]
                } else {
                    vec![]
                }
            }
            Comportamento::Segmentos { elementos, .. } => {
                let s = self.segmentos();
                elementos
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| s & (1 << i) != 0)
                    .filter_map(|(_, e)| e.as_deref())
                    .collect()
            }
        }
    }

    fn contato(&self, t: Ns) -> Option<EventoPeca> {
        match self.def.comportamento {
            Comportamento::Chave { a, b, .. } => Some(EventoPeca::Chave {
                t,
                a,
                b,
                fechada: self.ligada,
            }),
            _ => None,
        }
    }
}

impl Peca for PecaDeclarativa {
    fn info(&self) -> &'static InfoTipo {
        self.info
    }
    como_any!();

    fn propriedade(&self, nome: &str) -> Option<f64> {
        (nome == PROP_LIGADA && matches!(self.def.comportamento, Comportamento::Chave { .. }))
            .then_some(f64::from(u8::from(self.ligada)))
    }

    fn definir_propriedade(
        &mut self,
        t: Ns,
        nome: &str,
        valor: f64,
        saidas: &mut Vec<EventoPeca>,
    ) -> Result<(), String> {
        let v = validar(self.info, nome, valor)? >= 0.5;
        if v != self.ligada {
            self.ligada = v;
            saidas.extend(self.contato(t));
        }
        Ok(())
    }

    fn ao_mudar_pino(&mut self, _t: Ns, pino: usize, nivel: Nivel, _s: &mut Vec<EventoPeca>) {
        if let Some(n) = self.niveis.get_mut(pino) {
            *n = nivel;
        }
    }

    fn avancar(&mut self, ate: Ns, saidas: &mut Vec<EventoPeca>) {
        if self.inicial_pendente {
            self.inicial_pendente = false;
            saidas.extend(self.contato(ate));
        }
    }

    fn proximo_evento(&self) -> Option<Ns> {
        self.inicial_pendente.then_some(0)
    }

    fn estado_visual(&self) -> EstadoVisual {
        match self.def.comportamento {
            Comportamento::Segmentos { .. } => EstadoVisual::Bits {
                largura: 8,
                altura: 1,
                dados: vec![self.segmentos().reverse_bits()],
            },
            _ => EstadoVisual::Ligado(self.aceso()),
        }
    }
}
