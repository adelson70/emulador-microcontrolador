# Detalhe dos achados confirmados (run-1)

## EMU-SA-01 — firmware comanda o emulador pelo NAT (alta)

- Caminho: `Gateway::preparar_syn` (rede/src/gateway.rs:304) → `destino_real` (:213-225) leva
  `10.0.N.2` a `127.0.0.1` em qualquer porta, e `127.x` cai no `else` → `poll_tcp` (:696) abre o relay →
  `origem_local` (servidor/src/lib.rs:369) aceita Host `127.0.0.1:<porta>` sem Origin →
  `laboratorio_salvar` (:209-218) / `laboratorio_exportar` (:269-281) gravam no caminho pedido.
- Condição: roteador Wi-Fi no Mapa (NAT é o padrão, execucao/src/rede_lab.rs:255) e um ESP32 rodando
  firmware hostil ou comprometido.
- Reprodução: `cargo test -p servidor --test seguranca_rede` (uma estação da rede virtual manda
  `POST /api/comando` para `10.0.2.2:<porta>` e o arquivo aparece no PC).
- Correção: `ConfigRede/ConfigGateway::portas_pc_bloqueadas`; `App::novo` bloqueia a própria porta em
  `RedeLaboratorio::bloquear_porta_do_pc`; `destino_real(ip, porta)` recusa porta bloqueada e destino
  `127.x`. Testes: `porta_do_app_bloqueada_no_nat`, `a_rede_do_lab_bloqueia_a_porta_da_api`,
  `loopback_do_pc_so_pelo_roteador_e_fora_das_portas_bloqueadas`.
- Resíduo: outro emulador aberto em outra porta do mesmo PC continua alcançável (EMU-SA-02 resolve).

## EMU-SA-02 — API local sem segredo (média)

- `127.0.0.1` é comum a todos os usuários do computador. Sem segredo, qualquer processo local passa em
  `origem_local` e usa os comandos de arquivo com a conta do dono. O MCP Remoto
  (mcp/src/lib.rs:45-53) conecta sem segredo e confia em quem está na porta.
- Condição: computador com vários usuários ativos ao mesmo tempo e o app aberto.
- Correção proposta (não aplicada): segredo aleatório por sessão. O CLI abre
  `http://127.0.0.1:<porta>/?chave=<segredo>`; o servidor troca por cookie `HttpOnly; SameSite=Strict` e
  exige o cookie (ou cabeçalho) em `/api/*` e `/ws`; o MCP Remoto lê o segredo de um arquivo só do
  usuário. Muda CLI, interface, MCP e os testes com Obscura de outras fases.

## EMU-SA-03 — estado por remetente UDP sem teto (baixa)

- `poll_udp` (rede/src/gateway.rs:600-611) cria entrada para todo remetente novo de porta publicada.
- Correção: `MAX_REMETENTES_UDP = 256` por publicação; remetente novo acima disso é ignorado.
  Teste `udp_publicado_limita_remetentes_distintos` (sem o teto: 257 ≠ 256).
