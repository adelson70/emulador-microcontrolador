# Progresso — f2-desktop (app com janela, Tauri 2, e instaladores)

Ramo `fase/f2-desktop`. Crate novo `app/desktop` (pacote e executável `emulador-mcu-desktop`),
membro do workspace. Só mexe em `app/desktop/`, `Cargo.toml` (membro), `Cargo.lock`,
`.github/workflows/release.yml`, `docs/03` (D3), `docs/11` e este arquivo.

## O que foi feito

- **Janela própria** (`app/desktop/src/main.rs`): sobe o servidor do laboratório (crate
  `servidor`, com o segredo da sessão de EMU-SA-02) em `127.0.0.1` e abre uma janela Tauri 2 na
  URL com a chave. A interface é a mesma `app/ui` (servida pelo executável). Sem navegador
  externo; a chave não aparece em linha de comando.
  - Uso: `emulador-mcu-desktop [arquivo.json] [--porta N]`. Porta padrão 4810, a mesma da CLI;
    ocupada e sem `--porta`, pega uma livre. Arquivo que não existe vira laboratório novo, como na
    CLI.
  - Grava o arquivo da chave (`sessao-<porta>.chave`) para o `emulador-mcu mcp` comandar a janela
    (MCP Remoto) e apaga no `RunEvent::Exit`.
  - A janela só navega para `http://127.0.0.1:<porta>`. Sem capabilities: a página não tem IPC do
    Tauri.
  - Erro ao subir (porta, arquivo inválido) vira diálogo de erro e o app sai.
  - Título da janela mostra o arquivo aberto/salvo.
- **Menu Arquivo** (`app/desktop/src/menu.rs`): Novo…, Abrir…, Salvar, Salvar como…, Sair.
  Diálogos nativos do `tauri-plugin-dialog`, chamados só do Rust. Cada item manda o comando de
  sempre (`laboratorio_abrir`, `laboratorio_salvar`, `laboratorio_novo`) com ator "usuário": a
  interface atualiza ao vivo e registra na Atividade.
  - Salvar sem arquivo vira Salvar como.
  - Novo… pede onde guardar o novo laboratório: salva o atual lá e troca por um vazio. Assim o
    salvamento automático do servidor não grava o laboratório vazio por cima do arquivo aberto
    (é o que `laboratorio_novo` faria direto).
  - Atalhos: Ctrl+N e Ctrl+O. Salvar fica sem atalho: Ctrl+S já é "guardar o código" no editor.
- **Ícones** (`app/desktop/icons/`): gerados de `assets/logo.svg` com resvg pela ferramenta
  `app/desktop/ferramentas/icones` (crate fora do workspace): PNG 32/64/128/256/512 e `icon.ico`
  com 16, 24, 32, 48, 64 e 256.
- **`tauri.conf.json`**: identificador `io.github.adelson70.emulador-mcu`, produto "Emulador de
  microcontroladores", alvos `all`; NSIS por usuário (sem admin) em pt-BR e inglês; WebView2 por
  bootstrapper. `pagina/index.html` é só o `frontendDist` exigido (a janela não usa).
- **`release.yml`**: job novo `desktop` (Windows: `.msi` e `-setup.exe`; Linux: AppImage, `.deb`,
  `.rpm`) com `cargo tauri build`, nomes `emulador-mcu-desktop-<versão>-<so>-x86_64.*`. O job
  `build` (CLI `.zip`/`.tar.gz`) continua igual, só ganhou a instalação do WebKitGTK no Linux
  porque `cargo test --workspace` agora compila o `app/desktop`.
- Docs: D3 em `docs/03` ("Como ficou"), seção "App com janela" em `docs/11`.

## Como testar

```
cargo check -p emulador-mcu-desktop
cargo clippy -p emulador-mcu-desktop --all-targets -- -D warnings
cargo build -p emulador-mcu-desktop
target/debug/emulador-mcu-desktop exemplos/laboratorio-iot.json --porta 5002
```

Para os instaladores: `cargo install tauri-cli --version "^2"` e, em `app/desktop`,
`cargo tauri build` (Windows: `--bundles msi,nsis`; Linux: `--bundles appimage,deb,rpm`).

## Verificado (03/12/2026, Windows 11, cargo.exe 1.96)

- `cargo check` e `cargo clippy -p emulador-mcu-desktop --all-targets -- -D warnings`: limpos.
  `cargo fmt --all` aplicado.
- `Cargo.lock`: só entraram pacotes (347); nenhuma versão já travada mudou.
- Build debug rodado (cópia em `%TEMP%`) com uma cópia de `exemplos/laboratorio-iot.json` (`teste-iot.json`) e `--porta 5002`: a
  janela abriu com o título "teste-iot.json — Emulador de microcontroladores", menu Arquivo, ícone
  do logo, o laboratório carregado e o WebSocket ligado (ponto verde). Captura:
  [f2-desktop-janela.png](f2-desktop-janela.png). O arquivo da chave `sessao-5002.chave` foi
  criado.
- `release.yml` carregado com PyYAML: jobs `build` e `desktop`, passos em ordem.

## Não verificado

- **Menu Arquivo na prática.** O teste de Abrir pelo menu ficou no meio: o disco C: zerou (outros
  agentes compilando ao mesmo tempo) e o teste parou. Abrir, Salvar, Salvar como e Novo compilam e
  usam os comandos já testados do servidor, mas não foram clicados.
- **Atalho Ctrl+O com o foco no editor de código**: no teste, o Ctrl+O foi para a WebView (o texto
  digitado depois caiu no editor) e o diálogo não abriu. Falta ver se o atalho funciona com o foco
  fora do editor; se não, tirar os atalhos ou tratá-los na interface.
- **Apagar a chave ao fechar**: o app foi encerrado à força pelo PID (sem `RunEvent::Exit`), então
  o arquivo da chave ficou e foi apagado à mão. Fechar pela janela não foi testado.
- `cargo clippy --workspace` e `cargo test --workspace` inteiros: não rodados (disco abaixo de
  6 GB; ver abaixo). Nenhum outro crate mudou.
- `cargo tauri build` (instaladores) não rodou localmente nem no CI: o `release.yml` só foi
  validado como YAML. Pontos de risco no primeiro uso: AppImage no `ubuntu-22.04`, idiomas do NSIS,
  `-- --locked` repassado ao cargo.
- Linux (WebKitGTK) não testado: o WSL desta máquina é Ubuntu 20.04.

## O que falta

- **`ci.yml`** (fora da minha fronteira): os jobs Linux (`ubuntu-22.04` e `ubuntu-24.04-arm`)
  rodam `clippy`/`test --workspace` e agora precisam de
  `sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`
  antes do cargo — ou `--exclude emulador-mcu-desktop`. Sem isso o CI Linux quebra.
- **Assinatura de código** (L9): precisa de certificado. Instaladores saem sem assinatura.
- `SHA256SUMS` dos instaladores (o `release.yml` atual também não gera para a CLI).
- Juntar CLI e janela num executável só (D3, "Como ficou").
- Windows ARM64 e Linux arm64 no job `desktop`.
- Atualização automática (updater do Tauri, precisa de chave de assinatura).

## Achado fora da fronteira (para o integrador)

- **Salvamento automático zera o arquivo com o disco cheio.** No teste, com o C: em 0 bytes
  livres, `salvar_auto` (`servidor/src/lib.rs`) falhou com "os error 112" e o `.json` do
  laboratório ficou com **0 bytes**: `tokio::fs::write` trunca antes de gravar. Vale gravar num
  arquivo temporário ao lado e renomear (escrita atômica), também no `laboratorio_salvar`.
- Disco: o `target` compartilhado deixou o C: entre 0 e 3,5 GB livres durante esta fase. Apaguei
  os artefatos debug deste crate (`incremental`, `.pdb`) e a cópia do executável em `%TEMP%`.
