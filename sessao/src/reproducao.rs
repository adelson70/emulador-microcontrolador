//! Reproduzir uma sessão gravada e conferir que deu o mesmo resultado.

use crate::ensaio::{Ensaio, Fabrica};
use crate::gravacao::{eventos_iguais, valores_iguais, Gravacao};
use nucleo::Instante;

/// Resultado de uma reprodução.
#[derive(Clone, Debug)]
pub struct Reproducao {
    /// O que a reprodução gravou (mesmo formato da original).
    pub gravacao: Gravacao,
    pub eventos_iguais: bool,
    pub estado_final_igual: bool,
    /// Primeira diferença encontrada, em texto.
    pub divergencia: Option<String>,
}

impl Reproducao {
    /// Deu exatamente o mesmo: mesmos eventos nos mesmos instantes e mesmo estado final.
    pub fn igual(&self) -> bool {
        self.eventos_iguais && self.estado_final_igual
    }
}

/// Reaplica as entradas da gravação nos mesmos instantes emulados, anda até o mesmo fim e
/// compara eventos e estado final. A `fabrica` tem de criar os mesmos chips da gravação.
pub fn reproduzir<F: Fabrica>(original: &Gravacao, fabrica: F) -> Reproducao {
    let mut e = Ensaio::com_passo(
        original.laboratorio_inicial.clone(),
        fabrica,
        original.passo_ns,
    );
    for o in &original.observar {
        e.observar_pino(&o.dispositivo, &o.pino);
    }
    for entrada in &original.entradas {
        // a resposta (ok ou erro) já fica gravada como evento e entra na comparação
        let _ = e.comando_em(Instante(entrada.t_ns), entrada.comando.clone());
    }
    e.avancar_ate(Instante(original.fim_ns));
    let mut nova = e.terminar();
    nova.nome.clone_from(&original.nome);

    let mut divergencia = None;
    let n = original.eventos.len().max(nova.eventos.len());
    let mut eventos_ok = true;
    for i in 0..n {
        match (original.eventos.get(i), nova.eventos.get(i)) {
            (Some(a), Some(b)) if eventos_iguais(a, b) => {}
            (a, b) => {
                eventos_ok = false;
                let txt = |e: Option<&crate::Evento>| {
                    e.map_or("(nada)".to_string(), |e| {
                        serde_json::to_string(e).unwrap_or_default()
                    })
                };
                divergencia = Some(format!(
                    "evento #{i}: gravado {}, reproduzido {}",
                    txt(a),
                    txt(b)
                ));
                break;
            }
        }
    }
    let estado_ok = valores_iguais(&original.estado_final, &nova.estado_final);
    if !estado_ok && divergencia.is_none() {
        divergencia = Some("o estado final é diferente".into());
    }
    Reproducao {
        gravacao: nova,
        eventos_iguais: eventos_ok,
        estado_final_igual: estado_ok,
        divergencia,
    }
}
