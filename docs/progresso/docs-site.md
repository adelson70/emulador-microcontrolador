# Progresso: docs-site (docs, exemplos e site)

Ramo `fase/docs-site`, 03/12/2026. Micro fase de entrega: deixar README, docs e site iguais ao
que o código da `main` (`6b037e3`) faz de verdade.

## O que foi feito

- **docs/00**: pedido de 03/12/2026 com citação — *"preciso que faça tudo! um agente orquestrador
  e um agente para cada fase e micro fase!"* — como **R22**, e a orientação *"leitura de codigo da
  pra usar graphify"*.
- **README**: estado real (prévia), aviso de que o download ainda é a `v0.1.0` (anterior à
  execução na bancada), como compilar do código, os quatro comandos (`abrir`, `rodar`, `compilar`,
  `mcp`) com exemplos, lista dos exemplos, "O que já funciona" e "O que ainda não funciona". Saiu
  o "O que vai fazer", que prometia instaladores, ponte e Velxio como se existissem. O CI aparece
  como escrito e ainda não rodado no GitHub (`gh run list` só mostra o release e o site da v0.1.0).
- **docs/05**: marca o que está implementado; tela inicial como planejada (o app abre no Mapa);
  Simulação como ela é (botão na barra, painel no topo da lateral); tabela dos painéis de baixo com
  estado (Compilação entrou; Rede e Avisos não existem embaixo); linha de comando corrigida para os
  comandos reais (`run --mcu`, `listar-mcus`, `--esperar` não existem); tabela "Estado das telas"
  apontando as imagens novas.
- **docs/14**: o importador recusa Uno, Pico e S3 (e não só "outras famílias até as fases 6–8"),
  com o caminho alternativo; o código importado vai para o editor e para o `localStorage`, não
  para o arquivo; tabela dos exemplos com o que foi verificado. Conferido: 42 ferramentas em
  `mcp/src/ferramentas.rs`, iguais às da tabela; 18 peças no catálogo.
- **Exemplo novo** `exemplos/uno-pisca-servo/` (faltava exemplo de Uno): `laboratorio.json`
  (salvo pelo próprio app via MCP), `uno-pisca-servo.ino` e `README.md`.
- **Site** (`site/index.html`, `site/estilo.css`): hero com o Uno rodando e o cursor do agente;
  "O que já funciona" (firmware na bancada, Serial/Plotter/Lógica, compilar, rede com firmware
  real, Simulação, avisos, importar/exportar, tudo local); seção IA; "Como usar" com o aviso da
  v0.1.0, compilar do código e os quatro comandos; "O que ainda não funciona". Cabeçalho quebra em
  duas linhas abaixo de 600 px; título menor para "microcontroladores" não invadir a imagem.
- **Telas novas** em `site/img/` (WebP 800 e 1600, `srcset`; `loading="lazy"` em todas menos a
  primeira, que fica `fetchpriority="high"` por estar acima da dobra): `bancada-uno`,
  `simulacao-dhcp`, `logica-uno`, `esp32-serial`. As antigas (`bancada-agente`, `mapa`,
  `agente-fala`) saíram.

## Como as telas foram tiradas (Obscura, nunca Chrome headless)

`docs/progresso/docs-site/telas-site.mjs`, com o app real (`cargo build --release -p
emulador-mcu`, cópia em `%TEMP%`, `abrir --porta 4932 --sem-navegador`) e o Obscura
(`serve -p 5932 --allow-private-network`), por CDP com o `playwright-core`:

```
node telas-site.mjs <playwright-core> 4932 5932 <saída> <raiz do repo> <pasta temporária>
```

Tudo pelo `/api/comando` com `ator: agente` (o cursor anima):

1. ESP32 DevKit V1 + LED/resistor no GPIO2, firmware `mcus/esp32/testes/hello-classico`,
   `serial_esperar("Hello world!")` → `esp32-serial`.
2. Laboratório de `exemplos/rede-wifi-apsta` montado pelo agente (abrir o arquivo mostraria o
   caminho do disco na Atividade), `rede_wifi`, firmware `wifi-apsta`, Simulação com filtro DHCP:
   4 passos = Discover, Offer, Request, Ack → `simulacao-dhcp`. Depois `executar`:
   `PING done` na serial e 30 eventos ICMP.
3. Uno + LED no D13 + servo no D9; `compilar` com `codigo` (arduino-cli real, `arduino:avr@1.8.8`,
   3666 bytes de flash); `executar`; LED aceso conferido no estado; o agente clica em Executar →
   `bancada-uno`. Aba Lógica com D13 e D9 → `logica-uno`. `laboratorio_salvar` → o
   `laboratorio.json` do exemplo.

Console sem erros e nenhum recurso fora de `127.0.0.1` nas três cenas. As PNG foram convertidas
para WebP (800 e 1600) com Pillow (`uv run --with pillow`).

## Como testar o site

`docs/progresso/docs-site/conferir-site.mjs` serve `site/` com o node e abre no Obscura:

```
obscura serve -p 5932 --allow-private-network
node conferir-site.mjs <playwright-core> 4932 5932 <pasta site> <saída>
```

Resultado em 03/12/2026: **desktop 1366 px e celular 390 px**, 5 imagens cada, **0 quebradas**
(cada `currentSrc` com HTTP 200 e bytes > 0, depois de rolar até ela), `scrollWidth` igual à
largura (sem rolagem lateral), 0 recursos externos, 0 erros no console. No celular o navegador
pegou as versões de 800 px; no desktop, as de 1600 px nas duas imagens grandes e as de 800 px nas de meia largura.

## Verificado

- `emulador-mcu compilar exemplos/uno-pisca-servo --fqbn arduino:avr:uno --saida <temp> --sem-baixar`
  → 3666/32256 bytes de flash; `rodar <hex> --chip atmega328p --segundos 1 --trace-gpio` →
  `Ola do Uno!`, `angulo:…` e GPIO13 alternando.
- Comandos e opções do README e do docs/05 conferidos em `app/cli/src/main.rs` e
  `app/cli/src/cmd_compilar.rs`.
- `cargo fmt --all -- --check` ok; `cargo clippy --workspace --all-targets -- -D warnings` sem
  aviso; `cargo test --workspace` com todos os resultados `ok`, nenhum `FAILED` (nenhum código Rust
  mudou nesta fase).

## O que não foi verificado / o que falta

- Os links de download apontam para a `v0.1.0`; a próxima versão depende de tag (fora desta fase).
- O site não foi visto num navegador real nem publicado (o `site.yml` publica ao entrar na `main`).
- Tema escuro do site (`prefers-color-scheme`) não foi conferido no Obscura.
- No Obscura o cabeçalho fixo deixa texto aparecer por cima ao rolar nas telas de conferência;
  parece coisa do Obscura (o cabeçalho tem fundo sólido), não conferido num navegador real.
- A descrição da ferramenta `laboratorio_importar` em `mcp/src/ferramentas.rs` ainda diz que o
  código "entra na fase 1" e o importador recusa Uno/Pico/S3 (`importar/src/placas.rs`): código
  fora da fronteira desta fase; anotado no docs/14.
- `docs/08` e `docs/09` não foram tocados (integrador): falta citar `exemplos/uno-pisca-servo` e
  marcar esta entrega.
- Auditoria `security-audit` não rodada (não é a entrega final ao cliente).
