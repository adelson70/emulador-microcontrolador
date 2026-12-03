# Auditoria de segurança — emulador-microcontrolador — run-1 (03/12/2026)

- Alvo: `main` 6b037e3 (cópia `git archive`, somente leitura). Perfil **quick**: cobertura parcial.
- Sem rodadas anteriores deste repositório.
- Desvios: sem subagentes (pedido do orquestrador), então a verificação não é independente; validadores
  rodados no node de uma VM Linux (o node.exe recusa por falta de O_NOFOLLOW); testes locais sem sandbox de
  SO, só em loopback (ver `run-metadata.json`).
- Validação: `validate-findings.cjs` PASS (8 registros); `validate-coverage-ledger.cjs` PASS (14 unidades).
- Correções: ramo `fase/auditoria`, commit e1e1d0e (código + testes) e 9dd3dcf (registro em `docs/seguranca/auditoria-03-12-2026.md`).

## Achados confirmados

| ID | Severidade | Achado | Estado no ramo `fase/auditoria` |
|---|---|---|---|
| EMU-SA-01 | alta | Firmware emulado chega à API do próprio emulador pelo NAT (`10.0.N.2:<porta do app>`) e grava arquivos no PC; `127.x` vindo do dispositivo também passava pelo NAT | **corrigido** + testes |
| EMU-SA-02 | média | API local sem segredo: outro usuário do mesmo computador comanda o app e grava arquivos como o dono; MCP Remoto confia em quem ocupa a porta | **pendente** (precisa decisão do dono: segredo por sessão) |
| EMU-SA-03 | baixa | Porta UDP publicada guarda estado por remetente sem teto (modo Publicada) | **corrigido** + teste |

## Precisa de validação

| ID | Hipótese | Bloqueio |
|---|---|---|
| EMU-SA-04 | Sketch do editor gravado em `/tmp` comum a todos (Linux): link simbólico ou troca do `.ino` por outro usuário | não reproduzido em Linux multiusuário |

## Rejeitados (4)

CSRF/DNS rebinding pelo navegador (bloqueado por Host/Origin + JSON); zip slip/bomba no `.fzz` (leitor só
em memória com limites); `wpcap.dll` relativa (feature `ponte` não entra no app; endurecido mesmo assim);
download sem integridade (SHA-256 fixado e conferido antes de extrair).

## Cobertura

10 unidades revisadas (servidor/API, NAT, publicações, ponte, downloads, importadores, interface, MCP,
caminhos de arquivo, pasta temporária) e 3 adiadas pelo crítico final: bloqueio do modo Publicada em rede
pública prometido no docs/12 e não achado no código; limites de corpo/mensagem do axum; saída serial e
nomes importados chegando ao agente MCP (injeção de prompt indireta). Um perfil quick não cobre o resto do
código (núcleos de CPU, peças, solver elétrico, laboratório).
