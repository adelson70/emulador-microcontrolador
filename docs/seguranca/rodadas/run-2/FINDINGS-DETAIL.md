# Achados confirmados — detalhe (run-2)

## EMU-SA-05 — Publicação de porta (inclusive para a LAN) sobrevive à troca de laboratório e reabre no dispositivo de mesmo id do arquivo novo

- Fingerprint: `execucao/src/rede_lab.rs:aplicar_publicacoes:publicacao-lan-persiste-entre-laboratorios`
- Severidade: low (probabilidade low, impacto low); confiança medium

rede_publicar é um consentimento do dono para o laboratório que está aberto (o contrato em servidor/src/rede_lab.rs diz que abrir um projeto não abre porta). Mas a lista Interno.publicacoes, chaveada pelo id de texto do dispositivo, não é limpa ao abrir ou criar outro laboratório. Quando a rede do roteador é refeita, atualizar zera p.id e aplicar_publicacoes reabre a porta no dispositivo de mesmo id do laboratório novo. Os ids padrão colidem (roteador-1, servidor-1). Se o arquivo novo, escrito por um autor de menor confiança, põe um membro em modo Publicada, checar_publicacao aceita alcance lan e o gateway faz bind em 0.0.0.0. Assim uma máquina da LAN alcança, na porta que o dono tinha publicado antes, o serviço do dispositivo virtual do arquivo novo, sem novo consentimento do dono.

**Causa:** O consentimento de publicação (Interno.publicacoes) tem o ciclo de vida do processo, não o do laboratório aberto. Ele é casado com o laboratório novo só pelo id de texto do dispositivo, e aplicar_publicacoes reabre a porta sempre que o dispositivo existe e p.id é None.

**Comportamento esperado:** Cada publicação vale só para o laboratório em que o dono a abriu. Abrir ou criar outro laboratório, ou substituí-lo, descarta as publicações e fecha as portas; o dono publica de novo, de propósito, no laboratório novo.

**Caminho:**
- entrypoint `servidor/src/lib.rs:296` (Comando::LaboratorioAbrir (e LaboratorioNovo) em App::executar): O dono abre um arquivo de laboratório de outro autor (ou cria um novo). O laboratório inteiro é substituído, e lab_novo marca a troca.
- propagation `servidor/src/lib.rs:418` (App::executar): Com lab_novo definido, chama atualizar_sessoes (servidor/src/exec.rs:302), que chama rede.atualizar(&lab) sem esquecer as publicações do laboratório anterior.
- propagation `execucao/src/rede_lab.rs:445` (RedeLaboratorio::atualizar): Se a rede do roteador é refeita (membros mudaram), p.id das publicações dessa rede vira None. As publicações em si ficam em Interno.publicacoes.
- propagation `execucao/src/rede_lab.rs:471` (RedeLaboratorio::atualizar): Chama i.aplicar_publicacoes() depois de definir o modo da rede pelo arquivo novo (um membro em Publicada força Modo::Publicada).
- propagation `execucao/src/rede_lab.rs:308` (Interno::aplicar_publicacoes): Para cada publicação antiga, procura self.membros.get(&p.dispositivo), isto é, o dispositivo do laboratório novo de mesmo id, e reabre a porta com o alcance guardado (lan inclusive).
- propagation `rede/src/rede.rs:566` (Rede::checar_publicacao): Só confere o modo da rede atual: Publicada aceita alcance lan. O modo vem do arquivo novo.
- sink `rede/src/gateway.rs:470` (Gateway::publicar_tcp): Alcance::Lan resolve para Ipv4Addr::UNSPECIFIED e faz TcpListener::bind em 0.0.0.0:porta_pc, abrindo a porta do PC para toda a LAN, apontada para o dispositivo virtual do arquivo novo.

**Observado:** No código antigo o teste falhou: 'publicação do laboratório anterior reaberta: [{"alcance":"local","ativa":true,"dispositivo":"servidor-1","porta":80,"porta_pc":64550,...}]'. Depois da correção passou. O alcance lan não foi exercitado, para não abrir porta na LAN. Para lan, o que vale é a leitura da fonte: checar_publicacao aceita lan no modo Publicada e gateway.rs:470 faz bind em 0.0.0.0.

**Correção:** Descartar as publicações (e fechar os listeners) sempre que o laboratório for substituído por laboratorio_abrir, laboratorio_novo, importação ou desfazer/refazer que troque o laboratório. A correção do worktree faz isso com RedeLaboratorio::esquecer_publicacoes. A publicação só passa a existir de novo por um rede_publicar explícito. Opcionalmente, também chavear a publicação por um identificador do laboratório aberto, e não só pelo id do dispositivo.

## EMU-SA-06 — Leitor de zip sem orçamento total: entrada guardada e entradas sobrepostas multiplicam a memória

- Fingerprint: `importar/src/zip.rs:ler_entrada:sem-orcamento-total-e-guardado-sem-limite`
- Severidade: low (probabilidade low, impacto low); confiança medium

O leitor de zip em memória confere o limite por entrada só contra o tamanho declarado no diretório central (e, no deflate, com decompress_to_vec_with_limit). Na entrada guardada (método 0) devolve e.comprimido bytes sem conferir contra o limite nem contra o tamanho declarado. Não há orçamento total, e vários registros do diretório central podem apontar para o mesmo cabeçalho local. Um .zip de projeto (até 64 MiB, até 256 entradas codigo/*.ino) ou um .fzz (até 10 MiB, até 500 .fzp) feito por terceiros faz o app alocar e reter na memória algo da ordem de 16 GiB (256 x 64 MiB, projeto) ou 5 GiB (500 x 10 MiB, .fzz). O resultado é fim do processo por falta de memória ao abrir o arquivo. Os números são estimativas pela aritmética do código; a falha medida é a aceitação além do limite.

**Causa:** ler_entrada confia no tamanho declarado no diretório central e devolve e.comprimido bytes na entrada guardada. extrair_todas acumula todos os resultados sem teto total, e entradas() não rejeita duas entradas no mesmo cabeçalho local, então o mesmo conteúdo é contado várias vezes.

**Comportamento esperado:** O limite por entrada vale para os bytes realmente lidos: a entrada guardada tem de ter tamanho real igual ao declarado e dentro do limite. Cada conteúdo é lido uma vez (cabeçalhos locais distintos). Há um teto total de memória por extração.

**Caminho:**
- entrypoint `servidor/src/lib.rs:75` (ler_arquivo (ramo .zip)): Abre um projeto .zip que pode ter vindo de outra pessoa. Só confere o tamanho do arquivo (64 MiB) e o entrega a spawn_blocking(desempacotar).
- propagation `importar/src/projeto.rs:84` (desempacotar): Chama zip::extrair_todas com filtro codigo/*.ino, limite de 1 MiB por entrada e no máximo 256 entradas. O filtro vale só para o nome no diretório central, que o remetente controla. O caminho .fzz equivale: importar/src/lib.rs:266 (ler_fzz) com 10 MiB e 500 entradas.
- propagation `importar/src/zip.rs:113` (extrair_todas): Percorre as entradas que casam com o filtro e guarda todos os conteúdos em um Vec, sem orçamento total. Só o número de entradas é limitado.
- propagation `importar/src/zip.rs:27` (entradas): Lê o diretório central sem rejeitar registros que apontam para o mesmo cabeçalho local (campo local, linha 51). O mesmo trecho do arquivo vira várias entradas.
- sink `importar/src/zip.rs:81` (ler_entrada): No método 0, dados.to_vec() copia e.comprimido bytes (até o tamanho do arquivo) sem conferir contra limite. A checagem da linha 67 usa só e.tamanho, que o zip declara livremente.

**Observado:** No código antigo o teste falhou: 'zip::testes::zip_de_terceiros_respeita_os_limites ... FAILED', panic em importar\src\zip.rs:288 'guardada passou do limite'. A entrada guardada de 4 KiB, declarada com 1 byte, foi aceita com limite de 1 KiB. Depois da correção: test result ok, 37 passed (sa06-depois.txt). A memória de 16 GiB ou 5 GiB não foi medida: é a multiplicação limite x número de entradas lida no código.

**Correção:** Exigir que a entrada guardada tenha tamanho real igual ao declarado (comprimido == tamanho) e dentro do limite. Rejeitar duas entradas no mesmo cabeçalho local. Impor um teto total (64 MiB) de bytes extraídos por chamada, reduzindo o limite de cada leitura pelo restante. O mesmo código corrigido já está no worktree (importar/src/zip.rs: entradas, ler_entrada e extrair_todas com TOTAL_MAXIMO) e impõe a invariante no ponto único de leitura, sem mover a confiança para os chamadores.

## EMU-SA-10 — Log de requisições HTTP e de publicações MQTT, retidas e filtros crescem sem teto, por firmware ou por máquina da LAN

- Fingerprint: `rede/src/http.rs:ServidorHttp::dados:log-de-requisicoes-e-publicacoes-sem-teto`
- Severidade: low (probabilidade low, impacto low); confiança high

ServidorHttp.requisicoes (um Vec<Requisicao> que guarda cada requisição inteira, com corpo de até 256 KiB) e Broker.publicacoes (guarda cada PUBLISH com carga), além de Broker.retidas (um tópico novo por mensagem retida) e Cliente.filtros (um filtro por SUBSCRIBE), acumulam sem limite. Esses servidores são os dispositivos servidor-http e broker-mqtt de rede_lab.rs. Qualquer cliente que os alcança pode crescer a memória do emulador sem fim: o firmware do laboratório aberto e, quando o dono publicou a porta do servidor para a LAN (modo Publicada, alcance lan), qualquer máquina da LAN, por gateway.rs poll_publicacoes -> servico.rs -> AppTcp::dados.

**Causa:** Estruturas de registro para teste e painel (requisicoes, publicacoes) e estados do broker (retidas, filtros) foram feitas sem capacidade máxima nem política de descarte. O limite de 256 KiB cobre só a requisição única em andamento.

**Comportamento esperado:** Todo estado que cresce por mensagem de um cliente da rede virtual tem teto (contagem e bytes), com descarte do mais antigo ou recusa de itens novos, de modo que um cliente não consiga esgotar a memória do PC do dono.

**Caminho:**
- entrypoint `rede/src/gateway.rs:660` (Gateway::poll_publicacoes): Com a porta do servidor publicada para a LAN (0.0.0.0), qualquer máquina da LAN conecta e é encaminhada ao dispositivo servidor-http ou broker-mqtt. O firmware do laboratório alcança os mesmos servidores direto pela rede virtual.
- propagation `rede/src/servico.rs:194` (ServidorTcp::poll): Os bytes da conexão chegam à aplicação por self.app.dados(c.id, ...) sem limite de requisições por cliente.
- propagation `rede/src/http.rs:211` (ServidorHttp::dados): Cada requisição completa é guardada em self.requisicoes.push(req), sem teto.
- sink `rede/src/mqtt.rs:169` (Broker::entregar): Cada PUBLISH vai a self.publicacoes.push(Publicacao{carga,...}) sem teto, e a retida cria uma chave nova em retidas (mqtt.rs:166). SUBSCRIBE acrescenta a Cliente.filtros (mqtt.rs:314) sem limite.

**Observado:** No código antigo os testes falharam com 356 requisições HTTP e 1124 publicações MQTT guardadas além do teto esperado (sem descarte). Depois da correção, os dois passam com a lista limitada.

**Correção:** Dar teto a requisicoes e publicacoes (contagem e bytes, descartando as mais antigas, como um anel), a retidas (número de tópicos e bytes) e a filtros por cliente. Opcionalmente, limitar a taxa de requisições e SUBSCRIBE por conexão. É o que o worktree faz.

## EMU-SA-09 — Fila de quadros atrasados sem teto, com latência/variação de arquivo sem validação (overflow em debug, retenção e crescimento sem fim em release)

- Fingerprint: `rede/src/rede.rs:Rede::injetar:fila-de-atrasados-sem-teto-e-falha-de-arquivo-sem-validar`
- Severidade: low (probabilidade low, impacto low); confiança medium

FalhaRede::validar (limite de 0 a 10000 ms) só roda no comando rede_falha. Quando um laboratorio.json ou .zip é aberto, ler_arquivo só faz serde_json::from_str e nada valida d.rede.falha. execucao/src/rede_lab.rs converte latencia_ms e variacao_ms em microssegundos com 'as u64', sem limite. Rede::injetar soma agora_us + f.atraso_us + extra sem saturação e empilha em Rede.atrasados, um Vec sem teto. Em build de depuração valores altos dão panic 'attempt to add with overflow' (sob o lock da rede). Em release a soma dá a volta (um atraso saturado em u64::MAX vira agora-1, e o quadro sai na hora). Com um valor alto sem overflow (por exemplo latencia_ms de 1e9) os quadros nunca chegam ao instante de soltar. Cada quadro que o firmware envia fica retido para sempre, e soltar_atrasados reordena o Vec inteiro a cada passo.

**Causa:** O limite de 0 a 10000 ms está só no comando rede_falha, não na carga do laboratório nem na camada da rede. Rede.atrasados não tem capacidade máxima, e a soma de instantes é feita sem saturação.

**Comportamento esperado:** Latência e variação de qualquer origem ficam em 0 a 10 s. A soma de instantes satura. A fila de atrasados tem capacidade máxima. Um arquivo de laboratório com falha de rede fora do intervalo é recusado ao abrir.

**Caminho:**
- entrypoint `servidor/src/lib.rs:95` (ler_arquivo (laboratorio_abrir de .json/.zip)): O JSON do laboratório de outro autor é desserializado com serde_json::from_str sem chamar FalhaRede::validar. Nada em ler_arquivo valida a rede dos dispositivos.
- propagation `execucao/src/rede_lab.rs:483` (RedeLaboratorio::atualizar): latencia_ms * 1000.0 as u64 e variacao_ms * 1000.0 as u64 viram atraso_us e variacao_us sem limite, e são aplicados à porta por definir_falha.
- propagation `rede/src/rede.rs:379` (Rede::injetar): extra = sortear() * (variacao_us + 1) as f64. A soma f.variacao_us + 1 pode estourar, e extra pode ser enorme.
- sink `rede/src/rede.rs:387` (Rede::injetar): self.atrasados.push((agora_us + atraso, ...)) com f.atraso_us + extra e agora_us + atraso sem saturação, num Vec sem teto. Em debug, panic de overflow. Em release, a soma dá a volta, ou o quadro fica retido para sempre e a fila cresce a cada quadro enviado pelo firmware.

**Observado:** No código antigo, em depuração, o teste deu panic 'attempt to add with overflow' em rede/src/rede.rs:384. Depois da correção, 10000 quadros não passam de ATRASADOS_MAX e a fila esvazia em 21 s. O efeito em release (retenção e crescimento da fila para valores altos sem overflow) vem da leitura da fonte, não foi observado: o teste só provou o overflow em depuração.

**Correção:** Validar a rede de todo dispositivo ao abrir um laboratório (.json e .zip), com o mesmo FalhaRede::validar do comando rede_falha, e recusar o arquivo se falhar. Defesa em profundidade na camada da rede: limitar atraso e variação a 10 s por parcela com saturating_add, e dar à fila de atrasados uma capacidade máxima (ATRASADOS_MAX), descartando o quadro além dela. É o que o worktree faz.

## EMU-SA-08 — Checagem de ligação do roteiro faz busca exponencial de caminho (negação de serviço local)

- Fingerprint: `sessao/src/aula.rs:buscar:busca-de-caminho-exponencial-por-roteiro`
- Severidade: low (probabilidade low, impacto low); confiança medium

checar_ligacao chama buscar com limite igual ao número de passando_por do roteiro, e a busca em profundidade percorre todos os caminhos simples sem teto. Com um laboratório de k estágios de dois resistores em paralelo, e um roteiro que exige k+1 resistores (nenhum caminho serve), a busca varre 2^k caminhos. A medição local com k = 22 levou 133,9 s no código antigo (build de teste, thread única) e dobra a cada estágio a mais. Isso trava a correção da aula (aula_corrigir, em spawn_blocking), mesmo sem firmware carregado.

**Causa:** A DFS exaustiva de buscar (sessao/src/aula.rs) não tem orçamento de passos, e o limite de profundidade é controlado pelo roteiro (passando_por), sem teto. O número de caminhos simples cresce exponencialmente com a estrutura do laboratório.

**Comportamento esperado:** A busca de caminho tem orçamento fixo de passos. Ao estourar, a checagem falha com mensagem clara (ou é recusada) em vez de travar a correção.

**Caminho:**
- entrypoint `servidor/src/aula.rs:175` (aula_abrir): Abre um roteiro vindo de outra pessoa (arquivo ou JSON). Roteiro::de_json não limita o tamanho de passando_por nem o número de checagens.
- propagation `servidor/src/aula.rs:306` (corrigir_aula (spawn_blocking)): aula_corrigir roda corrigir (sem firmware) ou corrigir_executando numa thread bloqueante, que não é cancelada. A checagem de ligação roda nos dois casos.
- propagation `sessao/src/aula.rs:360` (checar (Regra::Ligacao)): Despacha para checar_ligacao com passando_por vindo do roteiro.
- propagation `sessao/src/aula.rs:595` (checar_ligacao): Monta as arestas com as peças de dois pinos do laboratório e chama buscar(..., Some(&pedido), ...) e até 3 buscas por checagem.
- sink `sessao/src/aula.rs:621` (buscar (passo recursivo)): DFS exaustiva: limite = len(exigir); itera todas as arestas em cada nó, sem orçamento. Em k estágios em paralelo o custo é 2^k.

**Observado:** No código antigo o teste falhou: 'busca levou 133.9073989s' (aula.rs:745), com test result: FAILED, 3 failed, finished in 133.91s. Depois da correção: 3 passed em 1,40 s (sa07-08-depois.txt). A medição é do buscar isolado (build de teste); o caminho completo com laboratório e roteiro forjados não foi montado, mas a ligação entre eles é direta no código.

**Correção:** Dar à DFS um orçamento fixo de passos (ORCAMENTO = 100 000), decrementado a cada visita. Ao estourar, a busca devolve falha e a checagem reporta que passou do limite. O mesmo código já está no worktree (aula.rs:638-722), e a invariante fica no único ponto da recursão. Opcionalmente, limitar também o tamanho de passando_por em Roteiro::de_json.

## EMU-SA-07 — Gravação ou roteiro de terceiros com tempo emulado sem teto trava o app em laço (negação de serviço local)

- Fingerprint: `sessao/src/ensaio.rs:avancar_ate:tempo-emulado-do-arquivo-sem-teto`
- Severidade: low (probabilidade low, impacto low); confiança medium

Gravacao::de_json aceitava fim_ns, passo_ns e t_ns sem teto, e Roteiro::de_json aceitava duracao_s sem teto (inclusive valores gigantes). Ensaio::avancar_ate anda passo a passo até o alvo, sem teto nem cancelamento. Reproduzir uma gravação com fim_ns de 4e18 e passo de 1 ns, ou corrigir com duracao_s de 1e12, mantém uma thread do pool de spawn_blocking girando por prazo que na prática não termina. A chamada da ferramenta fica pendurada e um núcleo de CPU fica ocupado até o app ser encerrado.

**Causa:** Os valores de tempo vindos do arquivo (fim_ns, passo_ns, t_ns, duracao_s) não eram validados na leitura, e avancar_ate itera de forma linear em alvo/passo, sem teto de passos.

**Comportamento esperado:** Gravação e roteiro de outra pessoa são validados na leitura: passo e tempo emulado com teto (1 h, passos máximos) e duracao_s finito e dentro do teto. Reproduzir ou corrigir nunca fica sem fim.

**Caminho:**
- entrypoint `servidor/src/aula.rs:261` (sessao_reproduzir (comando)): Lê *.sessao.json da pasta de sessões (arquivo que pode ter vindo de outra pessoa) com ler_limitado e Gravacao::de_json. O limite de 8 MiB é de tamanho, não de tempo emulado.
- propagation `sessao/src/gravacao.rs:148` (Gravacao::de_json): Desserializa o JSON e confere só formato e versão. passo_ns, fim_ns e entradas[].t_ns passam como vierem (u64). A validação de roteiro equivalente está em Roteiro::de_json (sessao/src/aula.rs:117) para duracao_s.
- propagation `servidor/src/aula.rs:266` (spawn_blocking(reproduzir)): Executa reproduzir numa thread bloqueante, que não pode ser cancelada. aula_corrigir faz o mesmo em corrigir_aula (linha 306).
- propagation `sessao/src/reproducao.rs:40` (reproduzir): Chama e.avancar_ate(Instante(original.fim_ns)) com o valor do arquivo (as entradas passam por comando_em, que também chama avancar_ate).
- sink `sessao/src/ensaio.rs:242` (Ensaio::avancar_ate): while self.agora < alvo.ns(): avança uma grade de passo_ns por volta, avançando cada bancada e observando. Sem teto de passos nem verificação de cancelamento.

**Observado:** No código antigo os dois testes falharam: 'assertion failed: com("fim_ns", 4_000_000_000_000_000_000u64.into()).is_err()' (gravacao.rs:247) e 'duracao_s 1e12 aceita' (aula.rs:720). Depois da correção o resultado foi ok (3 passed em sessao, sa07-08-depois.txt). O laço em si não foi executado até o fim: o custo é derivado do código, com cerca de 4e12 voltas a 1 ms.

**Correção:** Validar na leitura (de_json), que é o ponto único de entrada dos arquivos: passo_ns de PASSO_MINIMO_NS a PASSO_MAXIMO_NS, tempo emulado (fim_ns e maior t_ns) de no máximo 1 h e no máximo PASSOS_MAXIMOS passos; duracao_s finito e de 0 a DURACAO_MAXIMA_S. Esse é o caminho já aplicado no worktree (gravacao.rs e aula.rs), e vale para todo consumidor de Gravacao e Roteiro, não só o servidor.
