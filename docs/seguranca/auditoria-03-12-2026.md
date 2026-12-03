# Auditoria de segurança — 03/12/2026

| Campo | Valor |
|---|---|
| Skill | `security-audit` da Cloudflare (commit c1c8a8c), auditoria completa, perfil **quick** |
| Alvo | `main` 6b037e3, cópia por `git archive` (somente leitura) |
| Rodada | `~/security-audit-skill/emulador-microcontrolador/run-1` (primeira deste repositório) |
| Validadores | `validate-findings.cjs` PASS (8 registros) · `validate-coverage-ledger.cjs` PASS (14 unidades) |
| Correções | ramo `fase/auditoria` (SA-01, SA-03); ramo `fase/seguranca` (SA-02, SA-04, 03/12/2026) |

## Como foi feito

- Leitura guiada pelo grafo do graphify e depois trechos pontuais.
- Um agente só (sem subagentes, pedido do orquestrador). Por isso a verificação **não é independente**.
- Testes com `cargo test` no worktree, só em loopback. O teste de ataque grava um arquivo no temp e
  apaga no fim. Nada externo foi tocado.
- O `node.exe` do Windows recusa os validadores (não tem O_NOFOLLOW). Rodaram no node Linux da .212.
- Perfil quick = cobertura parcial: foco em servidor local, NAT/Publicada/Ponte, downloads, importadores,
  interface e MCP. Núcleos de CPU, peças, solver elétrico e laboratório ficaram de fora.

## Achados

| ID | Severidade | O quê | Situação |
|---|---|---|---|
| EMU-SA-01 | alta | Firmware emulado abre `10.0.N.2:<porta do app>`, o NAT leva ao `127.0.0.1` do PC e a API aceita (Host forjado, sem Origin). Com `laboratorio_salvar`/`exportar` grava arquivo em qualquer caminho do PC. Destino `127.x` vindo do dispositivo também passava pelo NAT, ignorando `pc_acessivel`. | **Corrigido** |
| EMU-SA-02 | média | A API não tem segredo. O `127.0.0.1` é comum a todos os usuários do computador: outro usuário comanda o app e lê/grava arquivos com a conta do dono. O MCP Remoto também confia em quem ocupar a porta. | **Corrigido** (03/12/2026) |
| EMU-SA-03 | baixa | Porta UDP publicada criava estado para todo remetente novo, sem teto (modo Publicada, LAN). | **Corrigido** |
| EMU-SA-04 | baixa | No Linux, o sketch do editor vai para `/tmp/emulador-mcu/...`, pasta comum a todos: link simbólico ou troca do `.ino` por outro usuário. | **Corrigido** (03/12/2026, sem reprodução com dois usuários) |

Rejeitados: CSRF e DNS rebinding pelo navegador (Host/Origin + corpo JSON); zip slip e bomba no `.fzz`
(leitor só em memória, com limites); download sem integridade (SHA-256 fixado e conferido antes de
extrair); `wpcap.dll` por nome relativo (a feature `ponte` não entra no app — endurecido mesmo assim).

## O que foi corrigido

**EMU-SA-01**

- `rede/src/gateway.rs`: `destino_real(ip, porta)` recusa as portas de `portas_pc_bloqueadas` e qualquer
  destino `127.x` vindo do dispositivo. Vale para TCP (`preparar_syn`, `poll_tcp`) e UDP (`udp_nat`).
- `rede/src/rede.rs`: `ConfigRede::portas_pc_bloqueadas` e `Rede::bloquear_porta_pc`.
- `execucao/src/rede_lab.rs`: `RedeLaboratorio::bloquear_porta_do_pc` (vale para as redes já montadas e
  as próximas) e `portas_pc_bloqueadas`.
- `servidor/src/lib.rs`: `App::novo` bloqueia a própria porta.
- Testes: `servidor/testes/seguranca_rede.rs` (controle sem bloqueio grava; com bloqueio não grava),
  `a_rede_do_lab_bloqueia_a_porta_da_api` (servidor) e
  `loopback_do_pc_so_pelo_roteador_e_fora_das_portas_bloqueadas` (rede). Sem a linha `is_loopback`, o
  teste da rede falha.
- Resíduo aceito: um segundo emulador aberto em outra porta do mesmo PC continua alcançável pelo firmware
  do primeiro. O EMU-SA-02 resolve.

**EMU-SA-03**

- `rede/src/gateway.rs`: `MAX_REMETENTES_UDP = 256` por porta publicada; remetente novo além disso é
  ignorado; quem já está segue. Teste `udp_publicado_limita_remetentes_distintos` (sem o teto: 257 ≠ 256).

**EMU-SA-02** (03/12/2026, ramo `fase/seguranca`)

- `servidor/src/sessao.rs` (novo): `gerar` (32 bytes de `getrandom`, em hexadecimal), `iguais`
  (comparação em tempo constante), `pasta_do_usuario`, `garantir_pasta_privada`, `gravar_chave`/
  `ler_chave` e `ArquivoChave` (apaga o arquivo ao ser descartado, se ainda for desta sessão).
- `servidor/src/lib.rs`: `App::novo` gera o segredo (`App::chave`, `App::url_com_chave`).
  `servir` grava `sessao-<porta>.chave` na pasta privada antes de servir (só quem é dono da porta
  grava; assim um teste ou um segundo `abrir` não pisa no arquivo do app aberto) e apaga ao
  terminar. A rota `/` troca `?chave=` válida por cookie `emu_sessao_<porta>`
  (`HttpOnly; SameSite=Strict; Path=/`) e redireciona com 303 para `/`; sem chave nem cookie, 401
  com página que manda abrir pelo `emulador-mcu abrir`. `/api/*` e `/ws` passam pelo middleware
  `exigir_chave`: Host/Origin locais (403) e cookie ou `Authorization: Bearer` (401). O
  `/api/catalogo`, antes aberto, também ficou protegido.
- `mcp/src/lib.rs`: `Executor::Remoto { porta, pasta }` lê a chave a cada chamada e manda
  `Authorization: Bearer`; arquivo ausente ou ilegível e 401 viram erro explicado.
- `app/cli/src/main.rs`: `abrir` e `mcp` abrem `/?chave=`; no Linux/macOS por uma página local
  0600 que redireciona (a linha de comando do navegador aparece no `ps` de todos); o endereço com a
  chave sai no terminal (para `--sem-navegador`). `abrir` com o app já aberto lê a chave do
  arquivo. Ctrl+C no `abrir` encerra `servir` e apaga o arquivo.
- A interface não mudou: `fetch` e WebSocket da mesma origem levam o cookie (inclusive o polling
  HTTP de fallback). Roteiros do Obscura (`app/ui/testes/obscura-execucao.mjs`,
  `docs/progresso/integracao-final/roteiro-mcp.mjs`, `docs/progresso/docs-site/telas-site.mjs`)
  leem a chave do arquivo.
- Testes: `api_exige_o_segredo_da_sessao` (sem segredo → 401 em `/api/estado`, `/api/catalogo`,
  `/api/comando` e `/ws`; chave errada → 401; cookie → 200 e WebSocket 101; Bearer → 200; Host
  estranho com chave → 403; `/?chave=` → 303 com o cookie; `/` sem nada → 401),
  `servir_grava_a_chave_e_apaga_ao_sair`, `remoto_le_a_chave_do_arquivo` (sem arquivo → erro claro;
  chave velha → 401; chave certa → funciona), `sessao::testes::*`. O teste do EMU-SA-01 agora manda
  o Bearer (pior caso: o firmware conhece a chave) e continua provando o bloqueio do NAT.
- Ponta a ponta (Windows, porta 4970): `curl.exe` sem segredo → 401 em `/api/estado` e `/ws`;
  chave errada → 401; Bearer do arquivo → 200; `/?chave=` → 303 + `set-cookie` com `HttpOnly;
  SameSite=Strict; Path=/`. `emulador-mcu mcp --porta 4970` (Remoto) respondeu
  `laboratorio_estado` e `dispositivo_adicionar` pelo segredo do arquivo. Obscura: `/?chave=`
  carregou a bancada, URL final sem a chave, cookie invisível ao JS, WebSocket da página aberto,
  `fetch('/api/estado')` 200, comando do agente apareceu na tela; WebSocket do node sem cookie
  recusado e com cookie aberto. `roteiro-mcp.mjs` (MCP local + Obscura, cursor do agente): 13/13.
  O arquivo da chave some quando o `mcp` local termina.
- Resíduos aceitos: (1) cookie não separa portas: um servidor de outro usuário em
  `127.0.0.1:<outra porta>`, aberto pelo dono no mesmo navegador, recebe o cookie; (2) o MCP
  Remoto ainda manda a chave a quem ocupa a porta (só vale se for o app do dono; se o app morreu
  sem apagar o arquivo, a chave já é de sessão morta); (3) processo morto à força (sem Ctrl+C)
  deixa o arquivo, com chave que já não vale.

**EMU-SA-04** (03/12/2026)

- `servidor/src/exec.rs`: `gravar_esboco` usa `<pasta privada do usuário>/esbocos/` (a mesma do
  segredo: Windows `%LOCALAPPDATA%\emulador-mcu`; Linux `$XDG_RUNTIME_DIR/emulador-mcu` ou
  `~/.local/share/emulador-mcu`). `garantir_pasta_privada` cria com 0700, recusa link simbólico e
  pasta de outro dono (`geteuid`) e fecha permissões abertas.
- Testes: `esboco_do_editor_vai_para_pasta_com_nome_valido` (fora do temporário comum),
  `esboco_vai_para_pasta_privada_e_recusa_link`, `pasta_privada_recusa_link_e_fecha_permissoes` e
  `pasta_do_usuario_nao_e_a_temporaria_comum`. As partes só de Linux (0700, link) compilam e passam
  no clippy para `x86_64-unknown-linux-gnu`, mas não rodaram: a verificação foi no Windows.
- Não reproduzido com dois usuários reais; a correção vale independentemente.

**Endurecimento (não é achado)**

- `rede/src/ponte.rs`: o Npcap só é carregado de `%SystemRoot%\System32\Npcap\wpcap.dll` ou
  `%SystemRoot%\System32\wpcap.dll`. Antes havia um `"wpcap.dll"` solto, procurado primeiro na pasta do exe.

## O que ficou pendente ou aceito

- **EMU-SA-02:** corrigido em 03/12/2026 (ver acima); ficam os resíduos listados lá.
- **EMU-SA-04:** corrigido em 03/12/2026 sem reproduzir; os testes só de Linux não rodaram nesta
  máquina (Windows). Rodar `cargo test -p servidor` num Linux antes da release.
- **Adiados pelo crítico final:** (1) o docs/12 promete bloquear os modos 3–5 em rede pública e avisar;
  não achei isso no código; (2) limites de corpo e de mensagem do WebSocket seguem o padrão do axum;
  (3) saída serial e nomes de arquivo importado chegam ao agente MCP como texto (injeção de prompt
  indireta) — não analisado.
