# Depois da v1.0.0: o que falta e como retomar

Escrito em 03/12/2026, ao publicar a `v1.0.0` (commit `3368f14`, tag `v1.0.0`). Serve para
começar outra sessão (Claude Code ou outra pessoa) sem reler o histórico.

## Para colar no começo da próxima sessão

> Projeto emulador-microcontrolador (github.com/adelson70/emulador-microcontrolador). Leia
> `AGENTS.md`, `docs/00`, `docs/08` e `docs/progresso/pos-v1.md`. A v1.0.0 está publicada. Quero
> continuar pelo item N da lista "O que falta" desse arquivo.

## Estado em 03/12/2026

- `main` = `3368f14`, versão do workspace `1.0.0`. CI verde em Windows, Linux x86_64 e Linux arm64;
  739 testes; testes de interface no Obscura 41/41 (`app/ui/testes/rodar-obscura.sh`).
- Release `v1.0.0`: `.zip` (Windows) e `.tar.gz` (Linux) da CLI; app desktop `.msi`, `-setup.exe`,
  AppImage, `.deb`, `.rpm`. **Sem assinatura digital** (decisão do dono, R23 no `docs/00`).
- Segurança: auditorias run-1 e run-2 (`docs/seguranca/`), todos os achados confirmados corrigidos.
  Relatórios, registros (`findings.json`, `coverage-ledger.json`) e evidências das rodadas em
  `docs/seguranca/rodadas/run-{1,2}` — a próxima auditoria lê e soma essas rodadas.

## O que falta (em ordem de valor)

1. **Rede com firmware real (o dono faz em outro ambiente).** Baixar o núcleo ESP32 do arduino-cli
   (> 1 GB, na primeira compilação) e rodar de verdade os exemplos `exemplos/webserver` e
   `exemplos/mqtt` (passo a passo no README de cada um). Depois: teste de ouro WiFiClient (HTTP 200)
   e benchmarks de 20 e 100 ESP32 com Wi-Fi (`docs/08`, fase 1; `docs/13`). O caminho de rede já
   está testado com o firmware `wifi-apsta` e com os serviços virtuais.
2. **Ponte com a placa de rede real** (modo Ponte, `rede/src/ponte.rs`, feature `ponte`): escrita,
   nunca verificada em hardware. Windows precisa de Npcap; Linux, raw socket (root ou
   `CAP_NET_RAW`). Testar com uma placa física na mesma LAN (`docs/12`).
3. **Linha de base de desempenho do CI.** `docs/desempenho/linha-de-base.json` só tem o perfil
   `local-windows-x86_64`. Baixar os artefatos do job `desempenho` de um run verde do `ci.yml` e
   rodar `desempenho adotar` para criar os perfis `ci-*` (até lá a trava de 10 % só publica).
4. **Segurança pendente:**
   - EMU-SA-11 e EMU-SA-12 corrigidos, mas sem teste com **duas contas** no mesmo PC (plano em
     `docs/seguranca/auditoria-run-2-03-12-2026.md`). Para o SA-11, passar a pasta de dados da
     compilação por `servidor::sessao::garantir_pasta_privada` (0700, dono) — o crate `compilar`
     hoje não depende do `servidor`.
   - Unidades adiadas pelo crítico da run-2: texto do firmware/arquivo chegando ao agente MCP
     (injeção de prompt indireta); exportações KiCad/Wokwi/SVG; pastas de projeto de terceiros
     (links simbólicos, soma sem teto em `importar/src/lib.rs`); FQBN e `sketch.yaml` de terceiros.
   - Endurecimento sugerido: `release.yml` com `contents: write` só no job de upload e Actions
     fixadas por SHA; CSP e `nosniff` nas respostas do axum; ACL explícita da pasta privada no
     Windows. Lista completa em `docs/seguranca/rodadas/run-2/coverage-ledger.json` (unidade de CI, `hardening_notas`).
   - Próxima release pública: nova `security-audit` quick (regra do `AGENTS.md`).
5. **Assinatura dos instaladores (L9):** precisa de certificado (Authenticode no Windows, GPG no
   Linux). Ver `docs/11` e `docs/06`.
6. **Periféricos e peças:** I2C/SPI de hardware do ESP32 e TWI/SPI do AVR não saem nos pinos
   (SSD1306/LCD só por software); DHT22 com firmware real no ESP32; ESP-NOW e BLE com firmware real;
   RSSI variável; mDNS; IPv6.
7. **Mais chips:** ESP8266 com SDK real e Wi-Fi (`mcus/esp8266`, só CLI hoje; fase 6); Pico W.
8. **Importadores:** Velxio (sem formato público), ESP-IDF, KiCad e EasyEDA como origem.
9. **JIT x86_64:** só o plano (`docs/desempenho/jit-x86_64.md`). O interpretador já cumpre a meta de
   ocioso < 1 % de um núcleo.

## Como trabalhar (PC original: WSL + cargo do Windows)

Em 03/12/2026 as cópias locais do PC original (repo, worktrees, `target/`, dados em
`%LOCALAPPDATA%\emulador-mcu`) foram apagadas: tudo vive no GitHub. Num PC novo: `git clone`, Rust
estável e `cargo build -p emulador-mcu`; a pasta de dados (ROMs, arduino-cli) se recria na primeira
execução.


- Compilar com o `cargo.exe` do Windows, `-j 2` e `CARGO_INCREMENTAL=0` (pouca RAM; o `target/`
  passa de 20 GB sem isso). Builds pesados (release com LTO, Tauri) **só no CI** ou com ok de quem
  está usando a máquina.
- Antes de cada commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`; se mexeu na interface, `cargo build -p emulador-mcu` e
  `bash app/ui/testes/rodar-obscura.sh target/debug/emulador-mcu.exe <pasta temporária>`.
- Navegador automatizado: **só Obscura** (nunca Chrome/Chromium headless).
- Docs no mesmo commit (tabela do `AGENTS.md`). Commits em português, no imperativo.
- Push no GitHub com a conta `adelson70` (`gh auth switch --user adelson70` + helper do `gh`) e
  voltar para a conta de trabalho depois.
- Testar o `release.yml` sem publicar: `gh workflow run release.yml -f tag=vX.Y.Z -f publicar=false`
  (gera os instaladores como artefatos do run, 7 dias).
- Publicar uma versão: subir `version` no `Cargo.toml` do workspace, atualizar README, `site/` e
  `.github/notas-release.md`, commit, depois `git tag vX.Y.Z && git push origin vX.Y.Z`. Tag é ação
  pública: só com ok do dono.
