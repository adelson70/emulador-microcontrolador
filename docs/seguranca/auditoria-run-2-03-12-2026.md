# Auditoria de segurança (run-2) — 03/12/2026

| Campo | Valor |
|---|---|
| Skill | `security-audit` da Cloudflare (commit c1c8a8c), auditoria completa, perfil **quick** |
| Alvo | `main` daa9dfe, cópia por `git archive` (somente leitura) |
| Rodada | `~/security-audit-skill/emulador-microcontrolador/run-2` (soma a run-1) |
| Agentes | reconhecimento pelo pai, 3 caçadores, 1 crítico final, 3 verificadores independentes (Sonnet) |
| Validadores | `validate-findings.cjs` PASS (8 registros) · `validate-coverage-ledger.cjs` PASS (18 unidades) |
| Correções | este commit (código + testes de regressão) |

## Como foi feito

- Foco no que mudou desde a run-1 (`6b037e3..daa9dfe`): rede do laboratório (publicação, falhas,
  servidores virtuais), projeto `.zip`, aula/gravação, importadores, desktop, interface e CI. EMU-SA-01
  a 04 revalidados: seguem corrigidos.
- Sem sandbox de SO no WSL. Cada achado ganhou um teste de regressão, rodado com `cargo test` no
  código antigo (falhou) e no corrigido (passou). Só loopback; nada externo tocado. As saídas ficam em
  `run-2/agents/pai/artifacts/`.
- Desta vez a verificação **foi independente**: cada candidato passou por um verificador novo que só
  recebeu a alegação, a fonte e a saída dos testes.

## Achados

| ID | Severidade | O quê | Situação |
|---|---|---|---|
| EMU-SA-05 | baixa | Porta publicada (inclusive para a LAN) sobrevivia à troca de laboratório e reabria no dispositivo de mesmo id (`servidor-1`) do arquivo novo, sem novo consentimento. | **Corrigido** |
| EMU-SA-06 | baixa | Leitor de zip: entrada guardada ignorava o limite e várias entradas podiam apontar ao mesmo conteúdo; um `.zip` de 64 MiB podia reter ~16 GiB. | **Corrigido** |
| EMU-SA-07 | baixa | Gravação de ensaio ou roteiro com tempo emulado sem teto (`fim_ns` 4e18, `duracao_s` 1e12) prendia uma thread em laço. | **Corrigido** |
| EMU-SA-08 | baixa | Checagem `ligacao` do roteiro fazia busca exponencial: 133,9 s com 22 estágios de resistores em paralelo. | **Corrigido** |
| EMU-SA-09 | baixa | Fila de quadros atrasados sem teto; `latencia_ms`/`variacao_ms` do arquivo entravam sem validar (overflow em debug, retenção em release). | **Corrigido** |
| EMU-SA-10 | baixa | Servidor HTTP e broker MQTT virtuais guardavam requisições, publicações, retidas e filtros sem teto (firmware ou LAN na porta publicada). | **Corrigido** |
| EMU-SA-11 | — | Compilação no `/tmp` comum (cópia do sketch e build do arduino-cli). Precisa de duas contas no mesmo Linux para confirmar. | **Precisa validar** — correção aplicada |
| EMU-SA-12 | — | MCP Remoto manda a chave e os comandos a quem ocupar a porta depois de um fim anormal do app. A mecânica foi reproduzida com um ouvinte falso (a chave vazou); o bind por outra conta não foi testado. | **Precisa validar** — corrigido |

## O que foi corrigido

- **EMU-SA-05:** `RedeLaboratorio::esquecer_publicacoes` ao `laboratorio_abrir`/`laboratorio_novo`;
  publicação casa pelo MAC além do id; sair do modo Publicada retira as publicações da LAN daquela rede.
  Teste `servidor/testes/seguranca_rede.rs::trocar_de_laboratorio_nao_reabre_publicacao`.
- **EMU-SA-06:** `importar/src/zip.rs`: entrada guardada exige tamanho real = declarado; dois registros no
  mesmo cabeçalho local são recusados; teto total de 64 MiB por extração (`TOTAL_MAXIMO`). Teste
  `zip_de_terceiros_respeita_os_limites`.
- **EMU-SA-07:** `Gravacao::de_json` limita passo (10 µs a 1 s), tempo (1 h) e passos (10 milhões);
  `Roteiro::de_json` aceita `duracao_s` finito de 0 a 600 s.
- **EMU-SA-08:** `buscar` com orçamento de 100 000 passos; ao estourar, a checagem falha.
- **EMU-SA-09:** `Laboratorio::validar_arquivo` (rede `falha` e `wifi` de cada dispositivo) ao abrir `.json`
  (agora com teto de 16 MiB) e `.zip`; na camada de rede, atraso e variação até 10 s e fila de no máximo
  4096 quadros (`ATRASADOS_MAX`; o excedente vira "(perdido, fila de atraso cheia)").
- **EMU-SA-10:** `REGISTRO_MAX` = 256 requisições/publicações guardadas (as mais recentes),
  `RETIDAS_MAX` = 1024 tópicos retidos, `FILTROS_MAX` = 64 filtros por cliente.
- **EMU-SA-11:** cópia do sketch e `TMPDIR`/`TMP`/`TEMP` do arduino-cli na pasta de dados do usuário.
- **EMU-SA-12** (commit seguinte): `GET /api/prova` devolve HMAC-SHA256 da chave sobre um desafio
  aleatório; o MCP Remoto e o `abrir` com porta ocupada só mandam a chave se a prova bater. Teste
  `mcp/testes/remoto.rs::remoto_nao_manda_a_chave_a_quem_ocupou_a_porta` (falhou sem a conferência:
  a chave chegou ao ouvinte falso).

**Endurecimento (não é achado):** pino terminado em caractere multibyte não derruba mais os importadores
Wokwi/Fritzing; id do dispositivo escapado na página do servidor HTTP virtual; CSV da lista de materiais
neutraliza células que começam com `= + - @`.

## O que ficou pendente ou aceito

- **EMU-SA-11:** passar a pasta de dados por `garantir_pasta_privada` (0700, dono) e reproduzir com dois
  usuários.
- **Adiados pelo crítico final:** texto do firmware/arquivo que chega ao agente MCP (injeção de prompt
  indireta); exportações KiCad/Wokwi/SVG; pastas de projeto de terceiros (links simbólicos, soma sem teto);
  FQBN/`sketch.yaml` de terceiros na compilação. `rede.wifi` do arquivo e o CSV já receberam correção.
- **Endurecimento sugerido:** permissões e pin das Actions no `release.yml`; CSP/`nosniff` nas respostas
  do servidor; ACL explícita da pasta privada no Windows; demais notas em `run-2/coverage-ledger.json`.
- Perfil quick = cobertura parcial; núcleos de CPU, peças e solver elétrico seguem fora.
