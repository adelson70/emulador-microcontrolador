# Desempenho: como medir, onde ficam os números

Crate `desempenho/` (membro do workspace, sem dependência pesada). O harness é nosso: precisamos
de tempo emulado × tempo real, memória residente e comparação com a linha de base, o que o
criterion não dá de graça. Metas e leitura dos números: [13](../13-laboratorio-e-desempenho.md),
seção 5.

## Cenários (`desempenho listar`)

| Cenário | O que roda | Métrica-chave (comparada no CI) |
|---|---|---|
| `esp32_boot` | abrir o projeto e dar boot até o `Hello world!` | `ate_app_ms` (menor é melhor) |
| `esp32_ocioso` | hello do ESP-IDF esperando (FreeRTOS em `vTaskDelay`), 5 s emulados | `fator_tempo_real` (maior é melhor) |
| `esp32_iot` | hello em laço (boot, mensagens, contagem de 10 s, reinício), 25 s emulados | `fator_tempo_real` |
| `esp32_100pct` | bootloader sintético com laço sem espera, 2 s emulados | `fator_tempo_real` |
| `esp32_paralelo` | 4 chips em threads do mesmo processo (L24); informativo | `fator_total` (não comparado) |
| `esp32_memoria` | memória residente por chip, 9 chips no processo (L22/L24) | `mb_por_chip` (menor é melhor) |
| `lab_1000_comandos` | 1000 comandos do laboratório (mesmo caminho do usuário e do MCP) | `tempo_ms` (menor é melhor) |
| `lab_dhcp_100` | 100 ESP32 num roteador, todos com IP DHCP distinto | `tempo_ms` |

Os de ESP32 repetem 3 vezes e ficam com a melhor rodada (menos ruído de outros processos). Os do
laboratório levam milissegundos: 21 rodadas, fica a menor.

## Como rodar

Sempre em **release** (em debug os números não valem):

```text
cargo run --release -p desempenho -- medir                      # tabela no terminal
cargo run --release -p desempenho -- medir --saida r.json       # grava o JSON da rodada
cargo run --release -p desempenho -- medir --comparar docs/desempenho/linha-de-base.json
cargo run --release -p desempenho -- medir --so esp32_ocioso --rapido
cargo bench -p desempenho                                       # mesmos cenários, só a tabela
```

Precisa da ROM do ESP32 (`EMULADOR_ROM_DIR` ou a pasta de dados do app). Sem ROM, os cenários
de ESP32 aparecem como "pulados"; com `EMULADOR_EXIGIR_ROM=1` isso vira erro (é o que o CI usa).

Código de saída: 0 ok; 1 regressão (ou cenário pulado com `EMULADOR_EXIGIR_ROM=1`); 2 uso errado.

## Linha de base (`linha-de-base.json`)

Um **perfil** por máquina: `local-<so>-<arquitetura>` (PC do dono) e `ci-<so>-<arquitetura>`
(runners do GitHub). Cada perfil guarda, por cenário, a métrica-chave, o sentido (maior ou menor
é melhor), todas as métricas, a máquina, a data, o commit e a versão.

O CI compara cada cenário com o perfil dele e **falha se algum piorar mais de 10%**
(`--limite 10`). Perfil ausente = não falha, só publica o resultado (e avisa no resumo do job).

### Adotar a linha de base do CI

Os runners do GitHub têm outro hardware que o PC do dono; só dá para fixar o perfil `ci-*` depois
da primeira execução do workflow.

Situação em 03/12/2026: **ainda não há artefato**. Nos dois runs do CI da v0.2.0 (47158497725 e
47161383639) o clippy falhou e o job `desempenho` dependia do `teste`, então não chegou a medir.
Desde a fase `f1-ci-real` ele não depende mais do `teste`. Os perfis gerados terão os nomes
`ci-windows-x86_64`, `ci-linux-x86_64` e `ci-linux-aarch64` (o Rust chama o arm64 de `aarch64`).

1. Baixe os artefatos `desempenho-windows-x86_64`, `desempenho-linux-x86_64`,
   `desempenho-linux-arm64` (cada um tem `resultado-desempenho.json`), por exemplo
   `gh run download <id> -R adelson70/emulador-microcontrolador -p 'desempenho-*' -D artefatos`.
2. `desempenho adotar resultado-desempenho.json docs/desempenho/linha-de-base.json` para cada um
   (o perfil vem do próprio resultado).
3. Faça commit. A partir daí o CI passa a falhar com piora > 10%.

Repita o passo 1 e 2 em uma mudança de caminho quente que deixe o emulador mais rápido (para a
linha de base acompanhar) ou mude de hardware do runner. Piora de propósito precisa de
justificativa no PR.

### Atualizar o perfil local

```text
cargo run --release -p desempenho -- medir --atualizar-linha-de-base docs/desempenho/linha-de-base.json
```

Feche compilações e outros programas pesados antes: os cenários de milissegundos do laboratório
oscilam mais de 10% com a máquina ocupada (ver a nota em [medicoes](medicoes-2026-12-03.md)).

## Medições registradas

| Arquivo | Máquina | Data |
|---|---|---|
| [medicoes-2026-12-03.md](medicoes-2026-12-03.md) | Windows x86_64, Ryzen 5 4600G | 03/12/2026 |

Perfilamento (`perf`, ETW/WPA): ainda não documentado (pendente, docs/13 item 13).
