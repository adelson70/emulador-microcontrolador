# Progresso: f1-ci-desempenho (CI e benchmarks)

Ramo `fase/f1-ci-desempenho`, 03/12/2026.

## O que foi feito

- **`.github/workflows/ci.yml`** (novo; `release.yml` e `site.yml` intactos). Em todo PR e push
  na `main`:
  - job `teste` em `windows-latest`, `ubuntu-22.04` e `ubuntu-24.04-arm`: `cargo fmt --check`,
    `clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, tudo `--locked`;
  - ROMs da Espressif baixadas uma vez (URL, versão e SHA-256 iguais aos de
    `mcus/esp32/src/rom.rs`), conferidas pelo hash e guardadas no cache do Actions; com
    `EMULADOR_EXIGIR_ROM=1` os testes de ouro falham se a ROM faltar;
  - cache de `cargo` por `Swatinem/rust-cache`;
  - job `desempenho` (mesmos três runners, depois do `teste`): mede em release, publica
    `resultado-desempenho.json` como artefato (90 dias), escreve a comparação no resumo do job e
    falha se algum cenário piorar mais de 10% contra o perfil `ci-<so>-<arq>` da linha de base.
- **Crate `desempenho/`** (membro do workspace; só depende de `mcu-esp32`, `laboratorio` e
  `serde_json`): binário `desempenho medir|adotar|listar` e `cargo bench -p desempenho`
  (`harness = false`). Cenários: boot, ESP32 ocioso, IoT (hello em laço), 100% de CPU (bootloader
  sintético montado à mão), 4 chips em paralelo, memória por chip, 1000 comandos do laboratório e
  DHCP com 100 dispositivos. 14 testes unitários (comparação, JSON, cenários).
- **`docs/desempenho/`**: `README.md` (como medir, linha de base, como adotar o perfil do CI),
  `medicoes-2026-12-03.md` (máquina, data, versão, números e ressalvas), `linha-de-base.json`
  (perfil `local-windows-x86_64`).
- **docs/13**: seção "Metas × medido" (L2, L22, L24) e o item 12 de "Como" atualizado.
  **docs/11**: tabela e texto do CI.

## Números (Windows x86_64, release, Ryzen 5 4600G)

Ocioso 3,35% de um núcleo (meta < 1%: **não atingida**); IoT 22× com 4,5% de um núcleo (atingida);
100% de CPU 1,84× (meta 0,5×); 16,4 MB por ESP32 (meta 30 MB); boot 12 ms até o primeiro byte.
1000 comandos em 1,8 ms; DHCP com 100 dispositivos em 17 ms.

## Como testar

```text
cargo run --release -p desempenho -- medir
cargo run --release -p desempenho -- medir --comparar docs/desempenho/linha-de-base.json
cargo test -p desempenho
EMULADOR_EXIGIR_ROM=1 cargo test --workspace
```

## O que falta / não foi verificado

- **O workflow não rodou no GitHub.** Só foi conferido por `yaml.safe_load` (jobs `teste` e
  `desempenho`, gatilhos push/pull_request/workflow_dispatch). Passos específicos de runner
  (`sha256sum` e `tar` no bash do Windows, runner `ubuntu-24.04-arm`) são suposições.
- **Linux x86_64 e arm64 não foram medidos** (sem máquina). Só existe o perfil
  `local-windows-x86_64`.
- **A trava de 10% no CI ainda não vale:** os perfis `ci-*` estão vazios (não dá para medir o
  hardware dos runners daqui). Depois da primeira execução: baixar os três artefatos e rodar
  `desempenho adotar` em cada um (docs/desempenho/README.md). Até lá o job só publica.
- **Ruído:** com a máquina ocupada, os cenários do laboratório (milissegundos) variam mais de 10%
  (lab_dhcp_100: 17 a 25 ms em 5 execuções). Em runner compartilhado do GitHub isso pode dar
  falso positivo; se acontecer, aumentar as rodadas (`RODADAS_LAB`) ou tirar o laboratório da
  comparação (`informativo`).
- Cenários com 20 e 100 ESP32 IoT juntos, WiFiClient (L2) e interface a 60 fps não foram feitos
  (esp32sim sem Wi-Fi; interface fora do crate). Perfilamento (`perf`, ETW) não documentado.
- **Para o integrador:** `docs/06` não foi editado (fora da minha fronteira). Sugestão: L2 vira
  "medida em release no Windows x86_64: 1,84× no teto, 22× no hello; falta WiFiClient"; L22 e L24
  ganham os números de `docs/13` ("Metas × medido"). `docs/08` e `docs/09`: crate `desempenho/`
  novo e o CI da fase 1 prontos (mesmo commit).
