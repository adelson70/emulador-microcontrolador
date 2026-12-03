//! Netlist da bancada e avisos elétricos (o "assistente de montagem", O3 de docs/10).

use crate::catalogo::{detalhes_de, placa_de, tipo_dispositivo, tipo_peca, Furo, TipoPlaca};
use crate::modelo::{Laboratorio, Meio};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Aviso {
    /// `erro`, `alerta` ou `info`.
    pub nivel: &'static str,
    pub dispositivo: String,
    /// Peça, fio ou pino relacionado (para a interface destacar).
    pub alvo: Option<String>,
    pub mensagem: String,
}

/// Union-find simples sobre nomes de nós.
#[derive(Default)]
struct Uniao {
    pai: BTreeMap<String, String>,
}

impl Uniao {
    fn raiz(&mut self, x: &str) -> String {
        let p = self
            .pai
            .entry(x.to_string())
            .or_insert_with(|| x.to_string())
            .clone();
        if p == x {
            return p;
        }
        let r = self.raiz(&p);
        self.pai.insert(x.to_string(), r.clone());
        r
    }
    fn unir(&mut self, a: &str, b: &str) {
        let (ra, rb) = (self.raiz(a), self.raiz(b));
        if ra != rb {
            self.pai.insert(ra, rb);
        }
    }
}

/// Converte um ponto de ligação no nó elétrico correspondente.
/// `placa:GND2` → `placa:GND` (todos os GND são o mesmo nó); `protoboard:a12` → `pb:12:topo`.
pub fn no_eletrico(ponto: &str) -> String {
    if let Some(furo) = ponto.strip_prefix("protoboard:").and_then(Furo::ler) {
        return furo.no();
    }
    if ponto.strip_prefix("placa:").is_some_and(TipoPlaca::eh_gnd) {
        return "placa:GND".to_string();
    }
    ponto.to_string()
}

/// Nós elétricos de um dispositivo: raiz → membros (pinos da placa e de peças).
pub fn nos(lab: &Laboratorio, dispositivo: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut u = Uniao::default();
    let mut membros: BTreeSet<String> = BTreeSet::new();
    for p in lab.pecas.iter().filter(|p| p.dispositivo == dispositivo) {
        if let Some(t) = tipo_peca(&p.tipo) {
            for pino in t.pinos {
                let nome = format!("{}:{}", p.id, pino);
                u.raiz(&nome);
                membros.insert(nome.clone());
                if let Some(furo) = p.encaixe.get(*pino) {
                    let no = no_eletrico(&format!("protoboard:{furo}"));
                    membros.insert(no.clone());
                    u.unir(&nome, &no);
                }
            }
        }
    }
    for f in lab.fios.iter().filter(|f| f.dispositivo == dispositivo) {
        for ponto in [&f.de, &f.para] {
            membros.insert(no_eletrico(ponto));
        }
        u.unir(&no_eletrico(&f.de), &no_eletrico(&f.para));
    }
    let mut grupos: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for m in membros {
        let r = u.raiz(&m);
        grupos.entry(r).or_default().insert(m);
    }
    grupos
}

fn alimentacao(placa: &TipoPlaca, m: &str) -> bool {
    m.strip_prefix("placa:")
        .is_some_and(|p| placa.tensao_do_pino(p).is_some())
}

/// Nome do pino de E/S da placa (`GPIO2`, `D13`, `GP25`), se o membro for um.
fn gpio<'a>(placa: &TipoPlaca, m: &'a str) -> Option<&'a str> {
    m.strip_prefix("placa:").filter(|p| placa.eh_io(p))
}

/// Verifica o circuito de um dispositivo (ou de todos, se `None`).
pub fn verificar(lab: &Laboratorio, dispositivo: Option<&str>) -> Vec<Aviso> {
    let mut avisos = vec![];
    for d in lab
        .dispositivos
        .iter()
        .filter(|d| dispositivo.is_none_or(|id| id == d.id))
    {
        let Some(tipo) = tipo_dispositivo(&d.tipo) else {
            continue;
        };
        if tipo.bancada {
            avisos.extend(verificar_bancada(lab, &d.id));
            let tem_link = lab.links.iter().any(|l| l.a == d.id || l.b == d.id);
            if tipo.recebe_ip && !tem_link {
                avisos.push(Aviso {
                    nivel: "info",
                    dispositivo: d.id.clone(),
                    alvo: None,
                    mensagem: format!(
                        "{} está sem rede: ligue-o a um roteador no Mapa para ganhar IP.",
                        d.nome
                    ),
                });
            }
        }
    }
    avisos
}

fn verificar_bancada(lab: &Laboratorio, disp: &str) -> Vec<Aviso> {
    let Some(placa) = lab.dispositivo(disp).and_then(|d| placa_de(&d.tipo)) else {
        return vec![];
    };
    // Detalhes elétricos da placa (família ESP32): strapping, só-entrada, ADC2, I2C padrão.
    let detalhes = detalhes_de(placa.dispositivo);
    let grupos = nos(lab, disp);
    let mut avisos = vec![];
    let aviso = |nivel, alvo: Option<String>, mensagem: String| Aviso {
        nivel,
        dispositivo: disp.to_string(),
        alvo,
        mensagem,
    };

    // nó de cada pino de peça
    let mut no_de: BTreeMap<&str, &BTreeSet<String>> = BTreeMap::new();
    for membros in grupos.values() {
        for m in membros {
            no_de.insert(m.as_str(), membros);
        }
    }
    let tem = |membros: &BTreeSet<String>, f: &dyn Fn(&str) -> bool| membros.iter().any(|m| f(m));

    for membros in grupos.values() {
        let gnd = membros.contains("placa:GND");
        if gnd && tem(membros, &|m| alimentacao(placa, m)) {
            avisos.push(aviso(
                "erro",
                None,
                "Curto-circuito: alimentação ligada direto ao GND.".into(),
            ));
        }
        let tensoes: BTreeSet<u64> = membros
            .iter()
            .filter_map(|m| m.strip_prefix("placa:"))
            .filter_map(|p| placa.tensao_do_pino(p))
            .map(|v| (v * 10.0) as u64)
            .collect();
        if tensoes.len() > 1 {
            avisos.push(aviso(
                "alerta",
                None,
                "Alimentações de tensões diferentes (3V3, 5V, VIN…) estão no mesmo nó.".into(),
            ));
        }
        // pino de strapping preso no nível que impede o boot normal
        for st in detalhes.map_or(&[][..], |d| d.strapping) {
            let alvo = format!("placa:{}", st.pino);
            let preso = if st.alto {
                tem(membros, &|m| alimentacao(placa, m))
            } else {
                gnd
            };
            if membros.contains(&alvo) && preso {
                avisos.push(aviso(st.nivel, Some(alvo), st.mensagem.into()));
            }
        }
    }

    let wifi = lab
        .links
        .iter()
        .any(|l| (l.a == disp || l.b == disp) && l.meio == Meio::Wifi);

    for p in lab.pecas.iter().filter(|p| p.dispositivo == disp) {
        let Some(t) = tipo_peca(&p.tipo) else {
            continue;
        };
        let no = |pino: &str| no_de.get(format!("{}:{}", p.id, pino).as_str()).copied();

        // pino solto, ou ligado só a furos/trilhas que não levam a nada
        for pino in t.pinos.iter().filter(|x| **x != "NC") {
            let uteis = no(pino).map_or(0, |m| m.iter().filter(|x| !x.starts_with("pb:")).count());
            let na_protoboard = no(pino).is_some_and(|m| m.iter().any(|x| x.starts_with("pb:")));
            if uteis <= 1 {
                let msg = if na_protoboard {
                    format!("{}: pino {} só chega a furos/trilhas da protoboard que não levam a nada (trilha sem alimentação?).", p.id, pino)
                } else {
                    format!("{}: pino {} está solto.", p.id, pino)
                };
                avisos.push(aviso("info", Some(p.id.clone()), msg));
            }
        }
        // dois pinos da mesma peça no mesmo nó (ex.: LED com as duas pernas na mesma coluna)
        let raizes: Vec<_> = t
            .pinos
            .iter()
            .filter(|x| **x != "NC")
            .filter_map(|x| no(x).map(|m| (x, m)))
            .collect();
        for (i, (pa, ma)) in raizes.iter().enumerate() {
            for (pb, mb) in raizes.iter().skip(i + 1) {
                if std::ptr::eq(*ma, *mb) {
                    avisos.push(aviso(
                        "alerta",
                        Some(p.id.clone()),
                        format!("{}: pinos {pa} e {pb} estão em curto (mesmo nó — mesma coluna da protoboard?).", p.id),
                    ));
                }
            }
        }

        match p.tipo.as_str() {
            "led" => {
                let (a, k) = (no("A"), no("K"));
                if let (Some(a), Some(k)) = (a, k) {
                    let positivo = |m: &BTreeSet<String>| {
                        tem(m, &|x| alimentacao(placa, x) || gpio(placa, x).is_some())
                    };
                    if positivo(a) && k.contains("placa:GND") {
                        avisos.push(aviso("alerta", Some(p.id.clone()), format!("{}: LED sem resistor — use 220 Ω em série para não queimar o LED nem o pino.", p.id)));
                    }
                    if a.contains("placa:GND") && positivo(k) {
                        avisos.push(aviso(
                            "alerta",
                            Some(p.id.clone()),
                            format!(
                                "{}: LED invertido — o ânodo (A, perna longa) vai no positivo.",
                                p.id
                            ),
                        ));
                    }
                }
            }
            "ssd1306" if detalhes.is_some() => {
                let d = detalhes.expect("conferido no guarda");
                let (sda, scl) = d.i2c_padrao;
                let ok_sda = no("SDA").is_some_and(|m| m.contains(&format!("placa:{sda}")));
                let ok_scl = no("SCL").is_some_and(|m| m.contains(&format!("placa:{scl}")));
                if !(ok_sda && ok_scl) {
                    avisos.push(aviso("info", Some(p.id.clone()), format!("{}: o padrão do Wire no {} é SDA = {sda} e SCL = {scl} (outros pinos exigem Wire.begin(sda, scl)).", p.id, d.chip_nome)));
                }
            }
            "hc-sr04"
                if placa.vdd < 4.0
                    && no("ECHO").is_some_and(|m| tem(m, &|x| gpio(placa, x).is_some())) =>
            {
                avisos.push(aviso("alerta", Some(p.id.clone()), format!("{}: ECHO sai em 5 V; use divisor de tensão (ex.: 1 kΩ + 2 kΩ) antes do GPIO.", p.id)));
            }
            _ => {}
        }

        // saída em pino só-entrada
        let saidas: &[&str] = match p.tipo.as_str() {
            "led" => &["A", "K"],
            "buzzer" => &["+"],
            "rele" => &["IN"],
            "servo" => &["PWM"],
            "hc-sr04" => &["TRIG"],
            "led-rgb" => &["R", "G", "B"],
            _ => &[],
        };
        let so_entrada = detalhes.map_or(&[][..], |d| d.so_entrada);
        for s in saidas {
            if let Some(m) = no(s) {
                for g in m.iter().filter_map(|x| gpio(placa, x)) {
                    if so_entrada.contains(&g) {
                        avisos.push(aviso(
                            "erro",
                            Some(p.id.clone()),
                            format!(
                                "{}: {g} é só de entrada e não consegue acionar o pino {s}.",
                                p.id
                            ),
                        ));
                    }
                }
            }
        }

        // pino que a placa já usa (USB nativo, console)
        for pino in t.pinos.iter().filter(|x| **x != "NC") {
            for g in no(pino)
                .into_iter()
                .flatten()
                .filter_map(|x| gpio(placa, x))
            {
                let reservado = detalhes.and_then(|d| d.reservados.iter().find(|(r, _)| *r == g));
                if let Some((_, motivo)) = reservado {
                    avisos.push(aviso(
                        "info",
                        Some(p.id.clone()),
                        format!("{}: {g} {motivo}.", p.id),
                    ));
                }
            }
        }

        // ADC2 com Wi-Fi
        if let Some(d) = detalhes.filter(|_| wifi) {
            let analogicos: &[&str] = match p.tipo.as_str() {
                "potenciometro" => &["SIG"],
                "ldr" => &["1", "2"],
                _ => &[],
            };
            for s in analogicos {
                if let Some(m) = no(s) {
                    for g in m.iter().filter_map(|x| gpio(placa, x)) {
                        if d.adc2.contains(&g) {
                            avisos.push(aviso(
                                "alerta",
                                Some(p.id.clone()),
                                format!(
                                    "{}: {g} é ADC2, que não funciona com o Wi-Fi ligado; use {}.",
                                    p.id, d.adc1_sugestao
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }
    avisos
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{aplicar, Comando};
    use serde_json::json;

    fn lab(tipo: &str, comandos: &[serde_json::Value]) -> (Laboratorio, String) {
        let mut lab = Laboratorio::novo("teste");
        let r = aplicar(
            &mut lab,
            serde_json::from_value::<Comando>(json!({"acao":"dispositivo_adicionar","tipo":tipo}))
                .unwrap(),
        )
        .unwrap();
        let id = lab.dispositivos[0].id.clone();
        let _ = r;
        for c in comandos {
            let mut c = c.clone();
            c["dispositivo"] = json!(id);
            aplicar(&mut lab, serde_json::from_value::<Comando>(c).unwrap()).unwrap();
        }
        (lab, id)
    }

    fn mensagens(lab: &Laboratorio, id: &str) -> Vec<String> {
        verificar(lab, Some(id))
            .into_iter()
            .map(|a| format!("{} {}", a.nivel, a.mensagem))
            .collect()
    }

    #[test]
    fn strapping_de_cada_chip() {
        // S3: GPIO45 na alimentação impede o boot; GPIO0 em GND entra em gravação.
        let (l, id) = lab(
            "esp32-s3-devkitc-1",
            &[
                json!({"acao":"fio_ligar","de":"placa:45","para":"placa:3V3"}),
                json!({"acao":"fio_ligar","de":"placa:BOOT","para":"placa:GND2"}),
            ],
        );
        let m = mensagens(&l, &id);
        assert!(m.iter().any(|x| x.starts_with("erro GPIO45")), "{m:?}");
        assert!(
            m.iter().any(|x| x.starts_with("alerta GPIO0 em GND")),
            "{m:?}"
        );
        assert!(!m.iter().any(|x| x.contains("GPIO12")), "{m:?}");

        // C3: GPIO9 (BOOT) e GPIO2 em GND.
        let (l, id) = lab(
            "esp32-c3-devkitm-1",
            &[
                json!({"acao":"fio_ligar","de":"placa:9","para":"placa:GND3"}),
                json!({"acao":"fio_ligar","de":"placa:IO2","para":"placa:GND"}),
            ],
        );
        let m = mensagens(&l, &id);
        assert!(m.iter().any(|x| x.contains("GPIO9 em GND")), "{m:?}");
        assert!(m.iter().any(|x| x.contains("GPIO2 em GND")), "{m:?}");

        // O ESP32 clássico mantém o aviso do GPIO12.
        let (l, id) = lab(
            "esp32-devkit-v1",
            &[json!({"acao":"fio_ligar","de":"placa:D12","para":"placa:3V3"})],
        );
        let m = mensagens(&l, &id);
        assert!(m.iter().any(|x| x.starts_with("erro GPIO12")), "{m:?}");
    }

    #[test]
    fn so_entrada_adc2_e_i2c_seguem_a_placa() {
        // No S3 não há pino só-entrada: LED no GPIO35 não gera erro (no clássico geraria).
        let (l, id) = lab(
            "esp32-s3-devkitc-1",
            &[
                json!({"acao":"peca_adicionar","tipo":"led","encaixe":{"A":"a5","K":"a6"}}),
                json!({"acao":"fio_ligar","de":"placa:35","para":"protoboard:b5"}),
                json!({"acao":"peca_adicionar","tipo":"ssd1306"}),
                json!({"acao":"fio_ligar","de":"placa:21","para":"ssd1306-1:SDA"}),
                json!({"acao":"fio_ligar","de":"placa:20","para":"ssd1306-1:SCL"}),
            ],
        );
        let m = mensagens(&l, &id);
        assert!(!m.iter().any(|x| x.contains("só de entrada")), "{m:?}");
        assert!(
            m.iter()
                .any(|x| x.contains("ESP32-S3 é SDA = GPIO8 e SCL = GPIO9")),
            "{m:?}"
        );
        assert!(
            m.iter().any(|x| x.contains("GPIO20 é do USB nativo")),
            "{m:?}"
        );
    }
}
