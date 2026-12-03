# Auditoria de segurança — emulador-microcontrolador — run-2 (03/12/2026)

- Alvo: `main` daa9dfe (cópia `git archive`, somente leitura). Perfil **quick**: cobertura parcial,
  focada no que mudou desde a run-1 (6b037e3..daa9dfe) e na revalidação de EMU-SA-01 a 04.
- Rodada anterior lida e somada: run-1 (EMU-SA-01..04 seguem corrigidos; NAT revalidado).
- Agentes (orçamento 9, pedido de poucos agentes): reconhecimento pelo pai, 3 caçadores, 1 crítico final,
  3 verificadores independentes (Sonnet), sem acesso às conclusões do pai além das alegações.
- Desvios: sem sandbox de SO no WSL. Evidência local = testes de regressão com `cargo test` no worktree do
  projeto, em loopback, rodados no código antigo (falham) e no corrigido (passam); saídas em
  `agents/pai/artifacts/`. Validadores rodados no node de uma VM Linux.
- Validação: `validate-findings.cjs` PASS (8 registros); `validate-coverage-ledger.cjs` PASS (18 unidades).

## Achados confirmados (todos baixa; corrigidos no worktree com teste de regressão)

| ID | Achado | Teste |
|---|---|---|
| EMU-SA-05 | Publicação de porta (inclusive LAN) sobrevive à troca de laboratório e reabre no dispositivo de mesmo id do arquivo novo | `trocar_de_laboratorio_nao_reabre_publicacao` |
| EMU-SA-06 | Leitor de zip sem orçamento total: entrada guardada ignora o limite e entradas sobrepostas multiplicam a memória (~16 GiB num projeto .zip de 64 MiB) | `zip_de_terceiros_respeita_os_limites` |
| EMU-SA-07 | Gravação/roteiro de terceiros com tempo emulado sem teto prende uma thread em laço | `gravacao_com_tempo_fora_do_teto_e_recusada`, `roteiro_com_duracao_fora_do_teto_e_recusado` |
| EMU-SA-08 | Checagem de ligação do roteiro faz busca exponencial (133,9 s com 22 estágios) | `busca_de_ligacao_tem_teto` |
| EMU-SA-09 | Fila de quadros atrasados sem teto; latência/variação do arquivo sem validar (overflow em debug) | `fila_de_atrasados_tem_teto`, `laboratorio_de_arquivo_com_rede_invalida_e_recusado` |
| EMU-SA-10 | Servidor HTTP e broker MQTT virtuais guardam requisições, publicações, retidas e filtros sem teto | `registro_de_requisicoes_tem_teto`, `broker_tem_teto_de_memoria` |

## Precisa de validação (2)

| ID | Hipótese | Bloqueio |
|---|---|---|
| EMU-SA-11 | Compilação usa o `/tmp` comum (cópia do sketch e build do arduino-cli) | duas contas no mesmo Linux; correção aplicada mesmo assim |
| EMU-SA-12 | MCP Remoto manda a chave e os comandos a quem ocupar a porta após fim anormal do app | duas contas para o bind; mecânica reproduzida com ouvinte falso (sa12-antes.txt); corrigido com desafio HMAC em d6e1e05 |

## Cobertura

13 unidades revisadas pelos caçadores (9 com candidatos, 4 cobertas sem achado: NAT, desktop, interface,
CI) e 5 adiadas pelo crítico final (saída do MCP ao agente, exportações, rede.wifi do arquivo, pastas de
projeto de terceiros, núcleo/FQBN da compilação). Duas delas receberam correção barata do pai sem nova
caça (validação de `rede.wifi`/`falha` ao abrir; CSV sem fórmula). Núcleos de CPU, peças, solver elétrico
ficam fora, como na run-1. Um perfil quick não esgota o alvo.
