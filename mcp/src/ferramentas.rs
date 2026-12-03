//! Ferramentas MCP. O nome de cada ferramenta é o `acao` do comando do laboratório, então os
//! argumentos vão direto para o servidor.

use serde_json::{json, Value};

fn s(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}
fn n(desc: &str) -> Value {
    json!({ "type": "number", "description": desc })
}

fn ferramenta(
    nome: &str,
    titulo: &str,
    descricao: &str,
    props: Value,
    obrigatorios: &[&str],
    so_leitura: bool,
) -> Value {
    json!({
        "name": nome,
        "title": titulo,
        "description": descricao,
        "inputSchema": { "type": "object", "properties": props, "required": obrigatorios },
        "annotations": { "title": titulo, "readOnlyHint": so_leitura, "destructiveHint": nome.ends_with("_remover") || nome == "laboratorio_novo" },
    })
}

pub fn lista() -> Vec<Value> {
    let encaixe = json!({
        "type": "object",
        "additionalProperties": { "type": "string" },
        "description": "Pino da peça → furo da protoboard onde a perna entra. Ex.: LED {\"A\":\"e12\",\"K\":\"e13\"}; resistor {\"1\":\"c13\",\"2\":\"c17\"}. Furos a–e de uma coluna são o mesmo nó; f–j também; o canal separa e de f. Trilhas: t+N, t-N, b+N, b-N.",
    });
    let propriedades = json!({ "type": "object", "description": "Propriedades da peça (ex.: {\"cor\":\"verde\"} no LED, {\"ohms\":330} no resistor, {\"temperatura\":30} no DHT22). Veja catalogo." });
    vec![
        ferramenta("laboratorio_estado", "Ver o laboratório",
            "Estado completo: dispositivos (com IP/MAC/modo de rede), peças, fios, links de rede e avisos elétricos. Use antes de editar para saber ids e posições.",
            json!({}), &[], true),
        ferramenta("catalogo", "Catálogo",
            "Tipos de dispositivos e peças, pinos de cada peça, pinos da placa ESP32 DevKit V1, furos da protoboard, formato dos pontos de ligação, coordenadas e cores de fio.",
            json!({}), &[], true),
        ferramenta("circuito_verificar", "Verificar circuito",
            "Avisos elétricos (LED sem resistor, curto, pino só-entrada, strapping GPIO12, ADC2 com Wi-Fi, pino solto, I2C fora do padrão…). Sem dispositivo = todos.",
            json!({ "dispositivo": s("id do dispositivo (opcional)") }), &[], true),
        ferramenta("laboratorio_novo", "Novo laboratório", "Apaga tudo e começa um laboratório vazio (dá para desfazer).",
            json!({ "nome": s("nome do laboratório") }), &[], false),
        ferramenta("laboratorio_renomear", "Renomear laboratório", "Muda o nome do laboratório.",
            json!({ "nome": s("novo nome") }), &["nome"], false),
        ferramenta("laboratorio_salvar", "Salvar", "Salva o laboratório em um arquivo .json. Sem caminho, salva no arquivo já aberto. Depois de salvo, cada mudança é gravada automaticamente.",
            json!({ "caminho": s("caminho do arquivo .json (opcional)") }), &[], false),
        ferramenta("laboratorio_abrir", "Abrir", "Abre um laboratório de um arquivo .json.",
            json!({ "caminho": s("caminho do arquivo .json") }), &["caminho"], false),
        ferramenta("laboratorio_importar", "Importar projeto",
            "Importa um projeto de outro simulador como um ESP32 NOVO no laboratório (o que já existe fica; dá para desfazer). Formatos: wokwi (diagram.json ou pasta com sketch.ino/libraries.txt); fritzing (.fzz/.fz: peças do núcleo e de terceiros, furos da protoboard e fios); simulide (.sim1/.simu: componentes e ligações); arduino (pasta do sketch com .ino e abas; sketch.yaml dá a placa); platformio (pasta ou platformio.ini: placa, framework, bibliotecas e src/). Arduino e PlatformIO não descrevem circuito: criam um ESP32 vazio e informam a placa em dados.placa. Peça sem equivalente volta em dados.nao_importadas e o que foi ignorado em dados.avisos. O código é lido e resumido em dados.codigo, mas ainda não é guardado (o firmware entra na fase 1). Velxio: sem formato público, não suportado.",
            json!({ "formato": json!({ "type": "string", "enum": ["wokwi", "fritzing", "simulide", "arduino", "platformio", "auto"], "description": "auto (padrão) decide pela extensão, pela pasta ou pelo conteúdo" }),
                    "caminho": s("arquivo (diagram.json, .fzz, .fz, .sim1, .simu, platformio.ini, .ino) ou pasta do projeto"),
                    "conteudo": s("texto do arquivo principal (alternativa ao caminho): diagram.json, .fz, .sim1, platformio.ini ou o .ino") }),
            &[], false),
        ferramenta("laboratorio_exportar", "Exportar projeto",
            "Exporta a bancada de um ESP32 sem alterar o laboratório. wokwi: diagram.json (ida e volta com laboratorio_importar). kicad: netlist .net (S-expression do KiCad 6+) com as redes pela ligação elétrica real, para desenhar a placa no Pcbnew. O texto volta em dados.conteudo; com 'caminho' também é gravado em arquivo. Peça sem equivalente no formato de destino vem em dados.avisos.",
            json!({ "formato": json!({ "type": "string", "enum": ["wokwi", "kicad"], "description": "wokwi = diagram.json; kicad = netlist .net" }),
                    "dispositivo": s("id do ESP32 (opcional se houver só um)"),
                    "caminho": s("arquivo de destino, ou pasta (opcional; grava <dispositivo>.json ou <dispositivo>.net)") }),
            &["formato"], false),
        ferramenta("desfazer", "Desfazer", "Desfaz a última mudança (do agente ou do usuário).", json!({}), &[], false),
        ferramenta("dispositivo_adicionar", "Adicionar dispositivo",
            "Coloca um dispositivo no Mapa: esp32-devkit-v1, roteador-wifi, switch, broker-mqtt, servidor-http, pc-virtual, celular, nuvem-internet, nuvem-rede-pc. Sem x/y, escolhe um lugar livre. Devolve o id (ex.: esp32-1).",
            json!({ "tipo": s("tipo (ver catalogo)"), "nome": s("nome visível (opcional)"), "x": n("posição no Mapa, 0–1400"), "y": n("posição no Mapa, 0–800") }),
            &["tipo"], false),
        ferramenta("dispositivo_editar", "Editar dispositivo", "Renomeia ou move um dispositivo no Mapa.",
            json!({ "id": s("id do dispositivo"), "nome": s("novo nome"), "x": n("x no Mapa"), "y": n("y no Mapa") }), &["id"], false),
        ferramenta("dispositivo_remover", "Remover dispositivo", "Remove o dispositivo com suas peças, fios e links.",
            json!({ "id": s("id do dispositivo") }), &["id"], false),
        ferramenta("dispositivo_clonar", "Clonar dispositivo",
            "Cria N cópias do dispositivo com a mesma bancada (peças e fios) e os mesmos links de rede; cada cópia ganha MAC e IP próprios.",
            json!({ "id": s("id do dispositivo"), "quantidade": json!({ "type": "integer", "minimum": 1, "maximum": 100 }) }), &["id"], false),
        ferramenta("peca_adicionar", "Adicionar peça",
            "Coloca uma peça na bancada de um microcontrolador. Com 'encaixe' a peça entra nos furos da protoboard (como na vida real); sem encaixe fica solta e liga-se por fios. Tipos: led, resistor, botao, potenciometro, buzzer, led-rgb, dht22, ssd1306, hc-sr04, servo, rele, ldr. Devolve o id (ex.: led-1).",
            json!({ "dispositivo": s("id do microcontrolador"), "tipo": s("tipo da peça"), "encaixe": encaixe, "propriedades": propriedades,
                    "x": n("x na bancada (peça solta)"), "y": n("y na bancada (peça solta)"), "rotacao": n("graus") }),
            &["dispositivo", "tipo"], false),
        ferramenta("peca_editar", "Editar peça", "Move, gira, muda o encaixe na protoboard ou as propriedades de uma peça.",
            json!({ "id": s("id da peça"), "encaixe": encaixe, "propriedades": propriedades, "x": n("x"), "y": n("y"), "rotacao": n("graus") }),
            &["id"], false),
        ferramenta("peca_remover", "Remover peça", "Remove a peça e os fios ligados a ela.",
            json!({ "id": s("id da peça") }), &["id"], false),
        ferramenta("fio_ligar", "Ligar fio",
            "Liga um fio (jumper) entre dois pontos da mesma bancada. Pontos: placa:<pino> (placa:GPIO2, placa:D4, placa:GND, placa:3V3, placa:VIN), protoboard:<furo> (protoboard:a12, protoboard:t-1) ou <peça>:<pino> (led-1:A). Cor automática (GND preto, alimentação vermelho) se omitida.",
            json!({ "dispositivo": s("id do microcontrolador"), "de": s("ponto de origem"), "para": s("ponto de destino"),
                    "cor": s("vermelho, preto, amarelo, verde, azul, laranja, branco, roxo, cinza") }),
            &["dispositivo", "de", "para"], false),
        ferramenta("fio_remover", "Remover fio", "Remove um fio.", json!({ "id": s("id do fio") }), &["id"], false),
        ferramenta("rede_conectar", "Conectar na rede",
            "Liga dois dispositivos no Mapa (Wi-Fi ou cabo). Ligar a um roteador dá IP por DHCP (10.0.2.15…; cada roteador tem sua sub-rede); switch é transparente; ligar à nuvem-rede-pc põe o dispositivo em modo ponte com a LAN real.",
            json!({ "a": s("id do dispositivo"), "b": s("id do outro dispositivo"), "meio": json!({ "type": "string", "enum": ["wifi", "cabo"] }) }),
            &["a", "b"], false),
        ferramenta("rede_desconectar", "Desconectar", "Desfaz um link de rede.", json!({ "id": s("id do link (ex.: link-1)") }), &["id"], false),
        ferramenta("rede_configurar", "Configurar rede do dispositivo",
            "Modo de rede (isolada, nat, publicada, ponte — ver docs/12) e IP fixo; ip \"dhcp\" volta ao automático.",
            json!({ "dispositivo": s("id"), "modo": json!({ "type": "string", "enum": ["isolada", "nat", "publicada", "ponte"] }), "ip": s("IP fixo ou 'dhcp'") }),
            &["dispositivo"], false),
        ferramenta("vista_mostrar", "Mostrar vista", "Leva a tela do usuário para o Mapa ou para a bancada de um microcontrolador (as outras ferramentas já fazem isso sozinhas).",
            json!({ "vista": json!({ "type": "string", "enum": ["mapa", "bancada"] }), "dispositivo": s("id do microcontrolador (para bancada)") }),
            &["vista"], false),
        ferramenta("dizer", "Falar com o usuário", "Mostra um balão junto ao cursor do agente explicando o que ele vai fazer (narração ao vivo). Use frases curtas.",
            json!({ "texto": s("mensagem curta") }), &["texto"], false),
    ]
}
