# 11 — Versões para Windows e Linux

Pedido de 03/12/2026: versões para **Windows e Linux** ([00](00-fonte-da-verdade.md), R12). As duas
são de primeira classe: mesma funcionalidade, mesmo CI, release no mesmo dia. macOS fica como
"funciona porque Tauri e Rust suportam", sem garantia até ter quem teste.

## Matriz de suporte

| Plataforma | Arquitetura | Nível | Mínimo |
|---|---|---|---|
| Windows 10 (22H2) e 11 | x86_64 | **1ª classe** | WebView2 (já vem no 11; o instalador baixa no 10) |
| Windows 11 | ARM64 | 2ª (compila no CI, sem teste manual) | idem |
| Linux (Ubuntu 22.04+, Debian 12+, Fedora 39+, Mint 21+) | x86_64 | **1ª classe** | glibc 2.35, WebKitGTK 4.1 |
| Linux | arm64 (Raspberry Pi 5, servidores ARM) | 2ª | idem |
| WSL2 (Windows 11 com WSLg) | x86_64 | funciona como Linux | — |
| macOS 13+ | arm64 / x86_64 | 3ª (sem garantia) | — |
| CLI sem tela (`emulador-mcu`) | todas acima | 1ª classe em Windows/Linux x86_64 | Linux: binário estático (musl), roda em qualquer distro |

> Distros mais antigas que Ubuntu 22.04 (ex.: 20.04) não rodam a versão com tela (WebKitGTK
> 4.1). A **CLI estática** roda nelas.

## Pacotes por plataforma

| Plataforma | Formatos | Observações |
|---|---|---|
| Windows | **instalador `.exe` (NSIS)**, `.msi` (para TI/GPO), **`.zip` portátil** | Portátil = um `.exe` + pasta de dados ao lado (bom para laboratório de escola e pen drive). Distribuir também por `winget` e `scoop`. |
| Linux | **AppImage** (roda em qualquer distro suportada), **`.deb`**, **`.rpm`** | Flatpak (Flathub) depois da v1.0. AUR mantido pela comunidade. |
| Todas | `tar.gz`/`zip` da CLI | Para CI, servidor e Docker. |

Todos os arquivos com `SHA256SUMS` e assinatura (ver L9 em [06](06-lacunas-e-pendencias.md)).

## Diferenças que o código precisa tratar

| Assunto | Windows | Linux |
|---|---|---|
| **Janela/WebView** | WebView2 (Chromium) | WebKitGTK — testar SVG e desempenho da protoboard nas duas, porque os motores são diferentes |
| **Pasta de dados** (toolchains, ROMs, cache) | `%LOCALAPPDATA%\emulador-mcu\` | `~/.local/share/emulador-mcu/` (XDG) |
| **Download das ROMs** (fase 1, `mcus/esp32/src/rom.rs`) | `curl.exe` e `tar.exe` do `System32` (o `tar` do Git confunde `C:` com host remoto); SHA-256 conferido | `curl` e `tar` do sistema; SHA-256 conferido |
| **Configurações** | `%APPDATA%\emulador-mcu\` | `~/.config/emulador-mcu/` |
| **Pasta privada do usuário** (segredo da sessão `sessao-<porta>.chave` e esboços do editor `esbocos/`; `servidor/src/sessao.rs`, EMU-SA-02/04) | `%LOCALAPPDATA%\emulador-mcu\` (o perfil já é só do usuário) | `$XDG_RUNTIME_DIR/emulador-mcu/`, senão `$XDG_DATA_HOME/emulador-mcu/` ou `~/.local/share/emulador-mcu/`; pasta criada 0700, recusada se for link simbólico ou de outro dono; chave em arquivo 0600. Nunca `/tmp`. `EMULADOR_SESSAO_DIR` troca a pasta (testes). O modo portátil não vale aqui: a pasta `dados/` ao lado do exe pode ser de todos |
| **Abrir o navegador com a chave** | `cmd /C start "" <url com chave>` (a linha de comando de processos de outro usuário não é legível sem admin) | `xdg-open`/`open` de uma página local `abrir-<porta>.html` (0600) que redireciona: a linha de comando aparece no `ps` de todos |
| **Modo portátil** | pasta `dados/` ao lado do `.exe` tem prioridade | idem ao lado do AppImage |
| **Serial do MCU para ferramentas externas** | TCP e RFC2217 (`rfc2217://localhost:4000`, aceito pelo esptool e PlatformIO). COM virtual exige driver assinado → opcional, depois | **pty** (`/dev/pts/N` + link `~/.local/share/emulador-mcu/ttyESP0`): Arduino IDE, `screen`, `minicom`, `esptool` abrem direto |
| **Rede padrão (NAT modo usuário)** | sockets do sistema, sem admin | idem |
| **Redirecionamento de porta** | escutar só em `127.0.0.1` evita o alerta do Firewall do Windows; expor na LAN pede confirmação e dispara o alerta | sem alerta |
| **Ponte para a LAN** (D15, [12](12-rede.md)) | **Npcap** instalado pelo usuário (não redistribuível); MAC-NAT em Wi-Fi | raw socket/TAP no binário auxiliar com `setcap`; MAC-NAT em Wi-Fi |
| **Portas publicadas na LAN** | alerta do firewall na primeira vez; bloqueado se a rede for "Pública" | sem alerta; respeita firewalld/ufw se ativos |
| **Hotspot real** (experimental) | API de Hotspot Móvel (WinRT) | `hostapd`/NetworkManager em placa com modo AP |
| **Toolchain Arduino** | `arduino-cli` Windows; **lentidão por antivírus**: oferecer adicionar a pasta da toolchain às exclusões do Defender (com explicação, nunca automático); caminhos longos: manter pasta de dados curta | `arduino-cli` Linux; nada especial |
| **Maiúsculas em `#include`** | sistema de arquivos não diferencia (`<arduino.h>` funciona) | diferencia (falha) → dica automática (E2 de [10](10-dores-e-oportunidades.md)) — e avisar no Windows também, para o projeto ser portátil |
| **Fim de linha / caminhos no `projeto.json`** | salvar sempre com `/` e LF | idem |
| **Desempenho** | x86_64 interpretado até existir JIT x86_64 (O1 de [10](10-dores-e-oportunidades.md)) | idem em x86_64; arm64 já tem JIT do esp32sim |
| **Atualização automática** | updater do Tauri (assinado) ou winget | AppImage: updater do Tauri; `.deb`/`.rpm`: repositório apt/dnf depois |

## Downloads sob demanda do compilador (fase 2, crate `compilar`)

Nada disto vai dentro do executável. Tudo cai na pasta de dados, na primeira vez que o usuário
compila (`emulador-mcu compilar <pasta>`). Download com `curl` e extração com `tar` do sistema
(no Windows, os de `System32`); SHA-256 conferido antes de gravar; arquivo errado é apagado.

| Item | Versão | Tamanho | Onde fica |
|---|---|---|---|
| `arduino-cli` | 1.6.0 (hashes do `1.6.0-checksums.txt` da release) | ≈ 15 MB | `ferramentas/arduino-cli-1.6.0/` |
| `mklittlefs` (LittleFS a partir de `data/`) | 4.1.0 (hashes calculados por nós; a release não publica) | ≈ 1 MB | `ferramentas/mklittlefs-4.1.0/` |
| núcleo `arduino:avr` | 1.8.8 | ≈ 60 MB | `arduino/arduino-avr-1.8.8/` |
| núcleo `esp32:esp32` | 3.3.13 (2.0.17 por projeto, `--nucleo-versao`) | **> 300 MB** | `arduino/esp32-esp32-3.3.13/` |
| núcleo `rp2040:rp2040` | 6.4.0 | grande | `arduino/rp2040-rp2040-6.4.0/` |

- Cada núcleo + versão tem pasta isolada (dados, downloads, bibliotecas, cache): o ESP32 2.x e o
  3.x convivem e não tocam no Arduino IDE do usuário.
- Pasta de dados: `$EMULADOR_DADOS_DIR`, senão `dados/` ao lado do executável (portátil), senão
  `%LOCALAPPDATA%\emulador-mcu` (Windows) ou `$XDG_DATA_HOME`/`~/.local/share/emulador-mcu` (Linux).
- `EMULADOR_ARDUINO_CLI=<caminho>` usa um `arduino-cli` já instalado e dispensa o download.
- `--sem-baixar` recusa qualquer download (ambientes offline).
- Antivírus: o Defender deixa a compilação lenta; o app só **sugere** a exclusão da pasta de dados,
  nunca a cria.
- Testes que baixam de verdade ficam desligados: `EMULADOR_TESTE_COMPILAR=1` (arduino-cli + AVR) e
  `EMULADOR_TESTE_ESP32=1` (núcleo ESP32, > 300 MB, nunca rodado na fase 2).

## CI (GitHub Actions)

Workflow `.github/workflows/ci.yml` (em todo pull request e em todo push na `main`; o
`release.yml` e o `site.yml` ficam à parte):

| Job | Runner | O que faz |
|---|---|---|
| `teste (windows-x86_64)` | `windows-latest` (x86_64) | `fmt`, `clippy -D warnings`, `cargo test --workspace` com `EMULADOR_EXIGIR_ROM=1` |
| `teste (linux-x86_64)` | `ubuntu-22.04` (x86_64) | idem (baseline glibc 2.35) |
| `teste (linux-arm64)` | `ubuntu-24.04-arm` | idem; valida o JIT AArch64 do esp32sim |

Os jobs `teste` no Linux instalam antes o WebKitGTK 4.1 e o que o Tauri pede
(`libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`): o
workspace inclui o `app/desktop`, e `clippy`/`test --workspace` compilam ele. O job `desempenho`
só compila `-p desempenho` e não precisa disso.

| `desempenho (...)` | os mesmos três | `desempenho medir` em release; publica `resultado-desempenho.json` como artefato e falha se algum cenário piorar mais de 10% contra o perfil `ci-<so>-<arquitetura>` de [`desempenho/linha-de-base.json`](desempenho/linha-de-base.json) ([13](13-laboratorio-e-desempenho.md), seção 6) |
| `release` | os três acima + `windows-11-arm` | pacotes da tabela acima, `SHA256SUMS`, rascunho de release (`release.yml`) |
| `interface` | `ubuntu-22.04` | teste da interface pelo **Obscura** via CDP (nunca Chrome headless); a fazer |

**ROMs da Espressif nos testes de ouro.** A ROM não vai no repositório (D10). O CI baixa o pacote
`esp-rom-elfs` (versão, endereço e SHA-256 iguais aos de `mcus/esp32/src/rom.rs`), confere o
hash, extrai só as ROMs dos chips testados (`esp32_rev300_rom.elf`, `esp32s3_rev0_rom.elf`,
`esp32c3_rev3_rom.elf` e `esp32c6_rev0_rom.elf`) em `.cache-roms` e guarda essa pasta no cache do
Actions (chave: versão + hash + `-4chips`; chip novo = mudar o sufixo, senão o cache antigo, sem a
ROM nova, é reaproveitado). Em 03/12/2026 o CI falhou nos `hello_world_c3`/`c6` por isso. `EMULADOR_ROM_DIR` aponta para ela e
`EMULADOR_EXIGIR_ROM=1` faz o teste **falhar** se a ROM faltar, em vez de passar sem rodar.
Cache de `cargo`: `Swatinem/rust-cache`, uma chave por runner. O perfil `ci-*` da linha de base
nasce da primeira execução do job `desempenho` (ver [desempenho/README.md](desempenho/README.md)).
O job `desempenho` não espera o `teste`: lint quebrado não impede a medição. `cargo test` roda
com `--no-fail-fast` (uma falha não esconde as dos binários seguintes).

**Versão do Rust fixa no CI** (`RUST_VERSAO` em `ci.yml`, hoje 1.96.0, a mesma dos PCs de
desenvolvimento). Com `stable`, cada versão nova traz lints novos do clippy e o CI quebra sem
mudança no código: no push da v0.2.0 (03/12/2026, run 47158497725) a 1.100 acusou
`chunks_exact_to_as_chunks` em `pecas` nos três runners; corrigido esse (b2dbdf7), o run
seguinte (47161383639) parou em `mcu-rp2040`. O `release.yml` segue em `stable` (só testa e
compila; lint novo não o derruba).

**Subir a versão do Rust:** instalar a nova (`rustup toolchain install 1.N.0 --profile minimal
-c clippy -c rustfmt`), rodar `cargo +1.N.0 clippy --workspace --all-targets --keep-going --
-D warnings`, corrigir os lints num commit, trocar `RUST_VERSAO` no mesmo commit e atualizar o
toolchain local. Lints da 1.100 ainda abertos (03/12): `chunks_exact_to_as_chunks` em
`mcus/rp2040/src/uf2.rs:71`, `rede/src/quadro.rs:163` e `:223`;
`needless_range_loop` em `mcus/rp2040/src/nvic.rs:444`; `question_mark` em
`compilar/src/dicas.rs:403`. A lista não está completa: os crates que dependem destes não
chegaram a ser analisados.

**Diferenças achadas pelo CI.** Linux reaproveita na hora a porta efêmera de um socket UDP
fechado (Windows não): teste que cria "remetentes distintos" em sequência precisa manter os
sockets abertos (`rede/testes/rede.rs`, `udp_publicado_limita_remetentes_distintos`; falhou no
`release.yml` da v0.2.0 com 257 em vez de 256; corrigido em b2dbdf7 e conferido no Linux do WSL).

## App com janela (`app/desktop`, Tauri 2)

Executável `emulador-mcu-desktop [arquivo.json] [--porta N]`. Sobe o servidor do laboratório em
`127.0.0.1` (porta 4810; se estiver ocupada e `--porta` não foi dado, qualquer porta livre) e abre
a janela já com a chave da sessão. Nada passa por navegador externo nem pela linha de comando.

| Assunto | Windows | Linux |
|---|---|---|
| WebView | WebView2. O instalador baixa o bootstrapper se faltar (Windows 10) | WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`) |
| Console | sem janela de console em release (`windows_subsystem`); em debug, aparece | — |
| Pacotes (`release.yml`, job `desktop`) | `.msi` (WiX) e `-setup.exe` (NSIS, por usuário, sem admin; pt-BR e inglês) | AppImage, `.deb`, `.rpm` |
| Build no CI | `cargo tauri build --bundles msi,nsis` | `apt-get install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf file` e `cargo tauri build --bundles appimage,deb,rpm` |
| Dados da WebView (cookies, armazenamento local) | `%LOCALAPPDATA%\io.github.adelson70.emulador-mcu\` | `~/.local/share/io.github.adelson70.emulador-mcu/` |
| Arquivo da chave (MCP Remoto) | o mesmo da CLI (`sessao-<porta>.chave`); apagado ao fechar a janela | idem |

- O workspace inclui `app/desktop`: no Linux, `cargo build/test --workspace` precisa dos pacotes
  `-dev` acima. Sem eles, use `--exclude emulador-mcu-desktop`.
- Ícones: `app/desktop/icons/` sai de `assets/logo.svg` com
  `cargo run --manifest-path app/desktop/ferramentas/icones/Cargo.toml` (resvg; nada desenhado à
  mão). Mudou o logo, rode de novo.
- Assinatura de código (Authenticode no Windows, GPG no Linux) ainda não: precisa de certificado
  (L9 de [06](06-lacunas-e-pendencias.md)). Sem ela, o SmartScreen avisa na primeira execução.
  Decisão do dono em 03/12/2026: publicar sem assinatura até ter certificado.
- Os pacotes só saem no CI do GitHub (repo público: runners padrão sem custo de minutos), nunca na
  máquina de quem desenvolve. Para conferir o build sem publicar: `gh workflow run release.yml -f
  tag=vX.Y.Z -f publicar=false` — os pacotes ficam como artefato do CI por 7 dias, sem release nem tag.

## Como desenvolvemos no dia a dia

- Windows: `cargo.exe` do Windows (o WSL desta máquina é Ubuntu 20.04, velho demais para
  WebKitGTK 4.1). App com janela em debug: `cargo build -p emulador-mcu-desktop`. Instaladores:
  `cargo install tauri-cli --version "^2"` e, em `app/desktop`, `cargo tauri build`.
- Linux: qualquer distro da matriz; para a CLI basta `cargo build`.
- Builds release com LTO são pesados (minutos de CPU cheia): rodar com ok de quem usa a máquina,
  ou deixar para o CI.
