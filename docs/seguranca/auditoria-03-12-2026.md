# Auditoria de segurança — 03/12/2026

| Campo | Valor |
|---|---|
| Skill | `security-audit` da Cloudflare (commit c1c8a8c), auditoria completa, perfil **quick** |
| Alvo | `main` 6b037e3, cópia por `git archive` (somente leitura) |
| Rodada | `~/security-audit-skill/emulador-microcontrolador/run-1` (primeira deste repositório) |
| Validadores | `validate-findings.cjs` PASS (8 registros) · `validate-coverage-ledger.cjs` PASS (14 unidades) |
| Correções | ramo `fase/auditoria` |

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
| EMU-SA-02 | média | A API não tem segredo. O `127.0.0.1` é comum a todos os usuários do computador: outro usuário comanda o app e lê/grava arquivos com a conta do dono. O MCP Remoto também confia em quem ocupar a porta. | **Pendente** (decisão do dono) |
| EMU-SA-03 | baixa | Porta UDP publicada criava estado para todo remetente novo, sem teto (modo Publicada, LAN). | **Corrigido** |
| EMU-SA-04 | — (validar) | No Linux, o sketch do editor vai para `/tmp/emulador-mcu/...`, pasta comum a todos: link simbólico ou troca do `.ino` por outro usuário. | **Precisa validação** |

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

**Endurecimento (não é achado)**

- `rede/src/ponte.rs`: o Npcap só é carregado de `%SystemRoot%\System32\Npcap\wpcap.dll` ou
  `%SystemRoot%\System32\wpcap.dll`. Antes havia um `"wpcap.dll"` solto, procurado primeiro na pasta do exe.

## O que ficou pendente ou aceito

- **EMU-SA-02 (pendente):** proposta de segredo por sessão. O CLI abre
  `http://127.0.0.1:<porta>/?chave=<segredo>`; o servidor troca por cookie `HttpOnly; SameSite=Strict` e
  exige o cookie (ou cabeçalho) em `/api/*` e `/ws`; o MCP Remoto lê o segredo de um arquivo só do
  usuário (0600). Muda CLI, interface, MCP e os testes com Obscura das outras fases, então precisa de ok
  do dono. Até lá, o risco existe só em computador com vários usuários ativos ao mesmo tempo.
- **EMU-SA-04 (validar):** reproduzir num Linux com dois usuários. Correção sugerida: pasta por usuário
  (`$XDG_RUNTIME_DIR` ou pasta de dados do app) com 0700 e conferência de dono.
- **Adiados pelo crítico final:** (1) o docs/12 promete bloquear os modos 3–5 em rede pública e avisar;
  não achei isso no código; (2) limites de corpo e de mensagem do WebSocket seguem o padrão do axum;
  (3) saída serial e nomes de arquivo importado chegam ao agente MCP como texto (injeção de prompt
  indireta) — não analisado.
