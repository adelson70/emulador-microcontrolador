# Progresso: f2-ui-execucao (interface de execução)

Ramo `fase/f2-ui-execucao`, 03/12/2026.

## O que foi feito

- **Barra de execução** (só na Bancada): `Firmware…` (arquivo em base64 ou caminho no disco,
  arquivo ou pasta do build), `Compilar` (código do editor), `Executar`, `Pausar`, `Reiniciar`,
  velocidade (1×, 0,5×, 0,1×, máxima), selo com estado e tempo emulado, nome do firmware e chip.
- **Painéis de baixo**: Serial (saída da UART0, envio com LF/CR+LF/nada, rolar, limpar), Plotter
  (formato do Arduino IDE, com rótulos), Lógica (traço dos pinos com eixo de tempo, janela 2–30 s,
  exporta VCD) e Compilação (saída do arduino-cli, flash/RAM, dicas).
- **Peças vivas** pelo estado real da execução: LED com brilho, LED RGB, botão (segurar aperta),
  SSD1306 com o framebuffer, LCD 16x2/20x4 com o texto, servo no ângulo, buzzer com a frequência,
  relé, NeoPixel com as cores, valor do DHT22 e do HC-SR04; LED da própria placa (GPIO2, D13,
  GP25); pino em nível alto fica verde e o título mostra nível, tensão e modo.
- **Placas com bancada própria**: Arduino Uno e Raspberry Pi Pico desenhados (pinos vindos do
  catálogo `placas`); fios da placa usam o pino da placa certa.
- **Peças novas desenhadas**: NTC, LCD 16x2 e 20x4, NeoPixel (1 a 16 pixels), MPU6050, microSD,
  relé com 6 pinos.
- **Editor de código próprio** (`app/ui/editor.js`, sem biblioteca de fora, sem CDN): realce de
  C/C++/Arduino, números de linha, recuo automático, Tab/Shift+Tab, Ctrl+Enter compila, Ctrl+S
  guarda no `localStorage` por dispositivo; exemplo por placa.
- **Aba Peça**: propriedades com controle deslizante e estado ao vivo; vira `peca_ajustar` com
  firmware rodando, edição da peça sem firmware.
- **Importar/Exportar** na barra de cima (Wokwi, Fritzing, SimulIDE, Arduino, PlatformIO por
  arquivo de texto ou caminho; exporta Wokwi e KiCad). O código importado vai para o editor.
- **Cursor do agente nas ações de execução**: um cursor HTML (mesmo desenho) sai de onde o cursor
  do desenho está, vai até o botão (ou o campo da serial), clica com a onda e contorna o botão.
- Comandos do usuário agora vão por HTTP (`/api/comando`): o erro volta na resposta e, sem
  WebSocket, o estado é buscado logo depois. Conversão tela↔desenho sem `getScreenCTM`.
- Docs: `docs/05` (tela em execução e protocolo), `docs/04` (cores das placas e estados).

## Mudanças pequenas no servidor/protocolo (para o integrador)

| Onde | Mudança |
|---|---|
| `laboratorio/src/comandos.rs` | `SerialLer.desde: Option<u64>`; `Compilar.codigo: Option<String>` e `pasta` com `#[serde(default)]` |
| `servidor/src/exec.rs` | `serial_ler` com `desde` lê de `serial_desde` (não move o cursor do MCP) e devolve `fim`; `compilar` com `codigo` grava em `<temp>/emulador-mcu/esbocos/esboco_<disp>/esboco_<disp>.ino` (máx. 1 MB) e compila de lá; sem `pasta` nem `codigo` dá erro; `alvo_execucao` diz o que animar |
| `servidor/src/lib.rs` | ações de execução que mudam algo (`firmware_carregar`, `compilar`, `executar`, `pausar`, `reiniciar`, `serial_escrever`, `pino_definir`, `peca_ajustar`) geram `evento` com `foco.alvo` = `controle`/`peca`/`pino` (o agente espera o `ack`, como nas outras ações); emissão fatorada em `transmitir`; rotas `/editor.js` e `/execucao.js` |

O `docs/14` (tabela do MCP e mensagem `evento`) ainda **não** cita `desde`, `fim`, `codigo` nem os
eventos de execução: fica para o integrador (fora da fronteira desta fase). As ferramentas MCP
não mudaram de esquema.

## Como testar

```text
cargo test -p servidor     # 2 testes novos: evento de execução + serial desde; esboço do editor
cargo build --release -p emulador-mcu
app/ui/testes/rodar-obscura.sh target/release/emulador-mcu.exe <pasta de saída>
```

`rodar-obscura.sh` copia o executável para o Temp, sobe o app (porta 4921) e o Obscura
(`serve -p 5921 --allow-private-network`), roda `app/ui/testes/obscura-execucao.mjs` com o
`playwright-core` por CDP e encerra só os dois PIDs que iniciou.

## Verificado (Obscura 0.2.7, Windows, 03/12/2026) — 23/23

Telas em `docs/progresso/f2-ui-execucao/*.webp` (1200 px). Resultado em
`docs/progresso/f2-ui-execucao/resultado.json`.

1. Usuário monta pela interface ESP32 + resistor + LED no GPIO2 (paleta + clique pino→pino).
2. `Firmware…` com a pasta `mcus/esp32/testes/hello-classico` → pausado; `Executar` → a serial
   mostra `Hello world!` (boot da ROM incluso). O LED fica apagado (o hello não mexe no GPIO2).
3. Agente (`/api/comando` com `ator: agente`) pausa: o cursor vai até `Pausar` e clica (tela 03);
   a Atividade registra.
4. Arduino Uno montado pelo agente (LED no D13, servo no D9). Código digitado no editor,
   `Compilar` → arduino-cli real (`arduino:avr@1.8.8`, 4402 bytes de flash), carregado; `Executar`
   → LED do D13 acende pelo pino, servo com ângulo vindo do firmware (pulso por software),
   plotter com as séries `onda` e `angulo`, aba Lógica com D13 e D9, VCD exportado, envio pela
   serial aceito, velocidade 0,1× aplicada, pausa pela barra.
5. Pico: bancada própria com 38 pinos. Exportar Wokwi e Importar de volta (pelo caminho) cria
   `esp32-2`.
6. Console sem erros; nenhum recurso fora de `127.0.0.1`.

## O que não foi verificado / limites

- **SSD1306, LCD e NeoPixel com firmware real não foram testados**: o AVR emulado não tem TWI e o
  I2C do ESP32 não sai nos pinos (ver `docs/14`, limites). O desenho foi conferido **injetando** um
  estado de execução (framebuffer de teste, texto do LCD, cores) na página (tela 09).
- **WebSocket no Obscura**: ele não entrega mensagens recebidas à página (issue #1038 do Obscura).
  O roteiro abre o próprio WebSocket com o app e repassa as mensagens à página
  (`window.receberMensagem`), mandando o `ack` quando a animação acaba. O caminho WebSocket direto
  do navegador não foi visto num navegador real nesta fase.
- **Download** (`<a download>` com blob): o Obscura não baixa; o roteiro desliga o clique e confere
  o conteúdo em `window.__ultimoDownload`. Não vi o arquivo salvo num navegador real.
- **Escolher arquivo** (`<input type=file>`) não foi exercitado no Obscura; firmware e importação
  foram testados pelo caminho no disco. O caminho base64 do firmware é o mesmo do teste
  `acao_de_execucao_vira_evento…` do servidor.
- Rolagem automática da serial e arrastar com o mouse não foram conferidos (o Obscura não faz
  layout de rolagem; o clique em pino foi disparado direto no elemento).
- Compilar para ESP32 e Pico pelo editor não foi testado (núcleos não baixados; ESP32 > 300 MB).
- A aba Lógica amostra o estado publicado (até 10 por segundo): pulsos mais curtos (o do servo)
  aparecem só quando caem numa amostra. Um analisador de verdade precisaria de bordas com tempo
  vindas da sessão (`execucao`), fora do escopo.
- Tema escuro da interface ainda não existe (só o editor e a serial são escuros).
- Auditoria `security-audit` não rodada (não é entrega final). O código do editor é gravado só na
  pasta temporária, com nome saneado e limite de 1 MB.
