# Progresso: f1-ci-real (CI de verdade no GitHub)

Ramo `fase/f1-ci-real`, 03/12/2026. Base: `origin/main` em b2dbdf7.

## O que o CI mostrou

Lidos com `gh run list`/`gh run view --log-failed` (só leitura; nada disparado nem cancelado).

| Run | Onde | Falha | Causa |
|---|---|---|---|
| 47158497725 (`ci`, push da v0.2.0) | os três runners, passo `clippy` | `chunks_exact_to_as_chunks` em `pecas/src/neopixel.rs:67` | `dtolnay/rust-toolchain@stable` trouxe o Rust 1.100; o código só tinha passado no clippy 1.96 dos PCs. Não é bug do código |
| 47158498938 (`release`, tag v0.2.0) | Linux x86_64, `cargo test` | `udp_publicado_limita_remetentes_distintos`: 257 em vez de 256 | Linux reaproveita na hora a porta efêmera de um socket UDP fechado; o teste fechava cada remetente e o 257º saiu de uma porta já conhecida. A lógica do teto estava certa. Reproduzido no Linux do WSL (257) |
| 47161383639 (`ci`, b2dbdf7) | os três runners, `clippy` | `needless_range_loop` em `mcus/rp2040/src/nvic.rs:444` e `chunks_exact_to_as_chunks` em `mcus/rp2040/src/uf2.rs:71` | mesma causa do primeiro: lints novos da 1.100 |

Windows: os passos de ROM (`curl`, `sha256sum`, `tar` no bash do runner) funcionaram nos três
runners; o `release.yml` no Windows passou nos testes. O arm64 só chegou ao clippy (mesma falha).
Nenhum teste rodou no CI (o clippy vem antes); o job `desempenho` não rodou (dependia do `teste`).

## O que foi feito

- **Toolchain fixo no CI** (`.github/workflows/ci.yml`): `RUST_VERSAO: "1.96.0"`, a mesma dos PCs,
  em `dtolnay/rust-toolchain@master` nos dois jobs. Correr atrás dos lints de cada versão nova
  quebra o CI sem mudança de código (já foram dois runs) e diverge do que os agentes verificam
  localmente. Como subir a versão: docs/11, "CI".
- **`desempenho` sem `needs: teste`**: lint quebrado não impede mais a medição nem a adoção dos
  perfis `ci-*`.
- **`cargo test --no-fail-fast`** no CI: uma falha não esconde as dos binários seguintes (no
  `release.yml` o Linux parou no `rede` e `pecas`, `servidor` etc. não rodaram).
- **Teste do `rede`**: a mesma correção que fiz (manter os sockets abertos) entrou na `main` em
  b2dbdf7 enquanto eu trabalhava; descartei a minha e fiquei com a dela. Conferido no Linux do
  WSL (Rust 1.96.0 Linux): antes 257 ≠ 256, depois `cargo test -p rede` 28 + 24 + 1 ok. No
  Windows: `cargo clippy -p rede --all-targets -D warnings` e `cargo test -p rede` ok.
- Lints da 1.100 levantados localmente (instalei a 1.100 no Windows, rodei `clippy --keep-going`
  e desinstalei): lista em docs/11, "Subir a versão do Rust". Não corrigi: com o pin não
  quebram o CI, e mexer em `rede`/`rp2040`/`compilar` agora conflitaria com outras fases.
- docs/11 (seção CI) e docs/desempenho/README.md (situação da adoção, nome `ci-linux-aarch64`).

## O que falta / não foi verificado

- **Linha de base `ci-*` não adotada:** não existe artefato `desempenho-*` (o job nunca rodou).
  No próximo run do `ci` com este ramo: `gh run download <id> -p 'desempenho-*'` e
  `desempenho adotar` em cada um (docs/desempenho/README.md).
- **Disco cheio:** durante a fase o C: caiu de 9,5 GB para 0,6 GB livres (builds de outras
  fases). Pela regra (< 6 GB), parei builds: **não rodei** `clippy --workspace`, `cargo test
  --workspace` nem a medição em release no Windows. Só `cargo fmt --check` (ok) e o `rede`.
  A afirmação "a `main` passa no clippy 1.96" vem da verificação das fases anteriores, não de
  uma rodada minha em b2dbdf7.
- **Suíte completa no Linux não verificada:** só o `rede` rodou no WSL. `pecas`, `servidor`,
  `emulador-mcu` e os testes de ouro do ESP32 com ROM nunca rodaram no Linux; o próximo run do
  CI mostra tudo de uma vez (`--no-fail-fast`). arm64: nada verificado além do clippy.
- **O ci.yml novo não rodou no GitHub** (sem push, por regra). Validado por `yaml.safe_load`.
  `dtolnay/rust-toolchain@master` com `toolchain:` é o uso documentado da action; os ramos
  `1.96.0`/`1.100.0` existem nela.
- **Teste de ouro WiFiClient e medição de WiFiClient (L2):** não feitos. Precisaria de um
  firmware compilado com licença livre e o esp32sim com Wi-Fi; não procurei/compilei (disco).
- Avisos não fatais do CI, sem correção: actions em Node 20 (`checkout@v4`, `cache@v4`; há v7/v6),
  `repository` não usado em `[workspace.package]` (aviso do cargo 1.100), exemplos `desempenho`
  com o mesmo nome em `mcu-avr` e `eletrica` (colisão de saída, "pode virar erro no futuro").
- O `release.yml` segue em `stable` (fora da minha fronteira); hoje só testa e compila.
