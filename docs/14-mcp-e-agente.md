# 14 — MCP: o agente de IA montando o laboratório ao vivo

Pedido de 03/12/2026 ([00](00-fonte-da-verdade.md), R19): *"implemente para ter MCP para
integrações com as IAs, aí pode fazer tudo o MCP … criar, editar, colocar, seria o agente
automatizado ali mexendo e criando o laboratório, precisa ser em tempo real, aparece o mouse do
agente ali e ele vai criando as coisas"*.

**Estado: implementado** (laboratório, rede, peças, fios, avisos, salvar/abrir, desfazer, cursor ao
vivo). A **execução do firmware** entra nas ferramentas quando a fase 1 (núcleo ESP32) existir.

## Como funciona

```
 IA (Claude Code, Codex, Cursor…) ──stdio/JSON-RPC──► emulador-mcu mcp
                                                          │ comando (mesmo formato da interface)
                                                          ▼
                       app (servidor local 127.0.0.1:4810) ── estado + histórico + arquivo
                                                          │ evento ao vivo (WebSocket)
                                                          ▼
                       interface: leva o cursor "Agente" até o alvo, clica, a peça aparece /
                       o fio é desenhado seguindo o cursor ──► ack ──► a ferramenta responde
```

- **Um só caminho de comandos.** O que o usuário faz com o mouse e o que o agente faz pelo MCP são
  os mesmos comandos (`laboratorio/src/comandos.rs`). Não existe recurso "só da IA" nem "só da tela".
- **Tempo real de verdade.** Quando o agente age e há uma tela aberta, o servidor **espera a
  animação terminar** (ack da interface, no máximo 20 s) antes de responder à ferramenta. O agente
  anda no ritmo que o usuário consegue acompanhar. Sem tela aberta, não espera.
- **Velocidade do agente** na barra: lento, normal, rápido ou instantâneo.
- **Seguir o agente** (ligado por padrão): a tela muda sozinha para o Mapa ou para a bancada onde o
  agente está trabalhando.
- **Narração:** a ferramenta `dizer` mostra um balão junto ao cursor.
- **Atividade:** painel com o que cada um fez (selo **IA** ou **Você**). Tudo pode ser desfeito
  (Ctrl+Z ou ferramenta `desfazer`), inclusive o que o agente fez.

## Ligar na sua IA

O executável é o mesmo do app. O modo `mcp` usa o app que já estiver aberto (`emulador-mcu
abrir`). Se nenhum estiver aberto, ele abre um e mostra a interface no navegador local.

**Claude Code** (Windows, no PowerShell):

```powershell
claude mcp add emulador -- C:\caminho\emulador-mcu.exe mcp
```

**Claude Code no WSL** usando o executável do Windows:

```bash
claude mcp add emulador -- /mnt/c/caminho/emulador-mcu.exe mcp
```

**Linux:** `claude mcp add emulador -- ~/.local/bin/emulador-mcu mcp`

**Codex** (`~/.codex/config.toml`):

```toml
[mcp_servers.emulador]
command = "C:\\caminho\\emulador-mcu.exe"
args = ["mcp"]
```

**Outros clientes** (Cursor, Claude Desktop, VS Code): servidor stdio com comando
`emulador-mcu` e argumento `mcp`.

Opções: `--porta 4810` (porta do app), `--sem-navegador`, `--arquivo lab.json`.

## Ferramentas (23)

| Grupo | Ferramenta | O que faz |
|---|---|---|
| Ver | `laboratorio_estado` | tudo: dispositivos (IP, MAC, modo de rede), peças, fios, links, avisos |
| | `catalogo` | tipos de dispositivos e peças, pinos, furos, formato dos pontos, coordenadas, cores |
| | `circuito_verificar` | avisos elétricos de um dispositivo ou de todos |
| Laboratório | `laboratorio_novo`, `laboratorio_renomear`, `laboratorio_salvar`, `laboratorio_abrir`, `desfazer` | arquivo `.json`; depois de salvo, toda mudança é gravada sozinha |
| Importar | `laboratorio_importar` | projeto do Wokwi (`diagram.json` ou pasta) vira um ESP32 **novo** com a bancada; Fritzing só lista as peças (ver abaixo) |
| Mapa | `dispositivo_adicionar`, `dispositivo_editar`, `dispositivo_remover`, `dispositivo_clonar` | ESP32, roteador, switch, broker MQTT, servidor HTTP, PC, celular, nuvens; clonar N com MAC/IP próprios |
| Rede | `rede_conectar`, `rede_desconectar`, `rede_configurar` | Wi-Fi/cabo; DHCP por roteador (10.0.2.x, 10.0.3.x…); switch transparente; IP fixo; modo isolada/nat/publicada/ponte |
| Bancada | `peca_adicionar`, `peca_editar`, `peca_remover` | 12 peças; **encaixe** nos furos da protoboard (`{"A":"e12","K":"e13"}`) ou solta |
| | `fio_ligar`, `fio_remover` | `placa:<pino>` (aceita `D2`, `GPIO2`, `VP`, `TX0`…), `protoboard:<furo>` (`a12`, `t-5`, `b+30`), `<peça>:<pino>` |
| Tela | `vista_mostrar`, `dizer` | levar o usuário a uma vista; narrar |

Erros voltam com `isError: true` e uma mensagem que diz o que é válido (ex.: *"a placa não tem o
pino 'GPIO99' (veja catalogo → placa_esp32_devkit_v1)"*), para o agente se corrigir sozinho.

## Importar (`laboratorio_importar`, D19)

Argumentos: `formato` (`wokwi`, `fritzing` ou `auto`, padrão), `caminho` (arquivo ou pasta) **ou**
`conteudo` (texto do `diagram.json`). Código em `importar/`.

- **Adiciona, não substitui.** Cria um ESP32 novo (nome = pasta do projeto) com a bancada
  importada; o que já existe fica. Entra no desfazer como uma ação só. Se der erro no meio, o
  laboratório não muda.
- Tudo é criado por `peca_adicionar` e `fio_ligar` (`laboratorio::aplicar`): a validação é a mesma
  da interface e do agente.
- Resposta: `dados.pecas` (id de origem → ids criados), `fios`, `encaixes`, `nao_importadas`
  (peças sem equivalente), `avisos` (ligações ignoradas e diferenças), `codigo` e `bibliotecas`.

**Wokwi** (`diagram.json`; na pasta também `sketch.ino`/`.cpp`/`.h` e `libraries.txt`):

| Wokwi | Vira |
|---|---|
| `wokwi-esp32-devkit-v1`, `board-esp32-devkit-v1`, `board-esp32-devkit-c-v4` | o ESP32 DevKit V1 importado (só a primeira placa; DevKitC com aviso) |
| `wokwi-breadboard`, `-half`, `-mini` | a protoboard; `10t.a` → `a10`, `3b.j` → `j3`, `tp/tn/bp/bn.N` → `t+`, `t-`, `b+`, `b-`. Faixa de até 30 colunas é deslocada para caber; fora disso, aviso |
| `wokwi-led` (`color`), `wokwi-resistor` (`value`: `220`, `4.7k`, `1M`) | `led` (A, C→K, cor), `resistor` (ohms) |
| `wokwi-pushbutton`, `-6mm` | `botao` (1.l/1.r → 1, 2.l/2.r → 2; a segunda perna encaixada vira fio) |
| `wokwi-potentiometer`, `wokwi-slide-potentiometer` | `potenciometro` (`value` 0–1023 → posicao) |
| `wokwi-buzzer` | `buzzer` (1 → -, 2 → +) |
| `wokwi-rgb-led` | `led-rgb` (`common` → comum; padrão do Wokwi é ânodo) |
| `wokwi-dht22`, `board-ssd1306`, `wokwi-hc-sr04`, `wokwi-servo` | `dht22`, `ssd1306` (`i2cAddress`), `hc-sr04` (`distance`), `servo` |
| `wokwi-relay-module` | `rele` (NC/COM/NO sem equivalente: aviso) |
| `wokwi-photoresistor-sensor` | `ldr` + `resistor` 10 kΩ ligados (AO no meio, como o módulo); DO: aviso |

- Pinos da placa: `D2`, `2`, `TX0`/`TX`, `RX0`, `VP`, `VN`, `3V3`, `VIN`/`5V`; `GND.1`, `GND.3`… →
  `GND`, `GND.2` → `GND2`. Pino que o DevKit V1 não tem (ex.: `CLK`) → aviso.
- Ligação com rota `["$bb"]` (peça espetada) vira **encaixe**; as outras viram fios. Cor CSS ou
  `#rrggbb` → cor mais próxima da paleta; vazia ou marrom → cor automática.
- `$serialMonitor` e peças sem equivalente: ligações ignoradas e listadas.
- O código (`sketch.ino`) é lido e informado, mas **não é guardado**: o modelo ainda não tem lugar
  para firmware (fase 1).

**Fritzing** (`.fzz` ou `.fz`): o zip e o XML são lidos e a resposta é um **erro claro** com o
inventário (peças e quantidade de fios). Falta: mapear `moduleIdRef` do núcleo para o catálogo,
reconhecer o ESP32 (peça de terceiros dentro do `.fzz`), traduzir os conectores da protoboard do
Fritzing para furos e seguir os fios. Precisa de `.fzz` reais com licença livre para os testes.

**Pendentes:** Velxio, SimulIDE, Arduino IDE (pasta do sketch), PlatformIO, ESP-IDF, KiCad,
EasyEDA; peça genérica para o que não tem equivalente; exportar `diagram.json`.

## Avisos elétricos que o agente (e o usuário) recebem

Curto 3V3/VIN–GND · 3V3 e VIN no mesmo nó · GPIO12 em alto (strapping, não dá boot) · LED sem
resistor · LED invertido · pinos da mesma peça em curto (mesma coluna) · saída em GPIO34–39 (só
entrada) · ADC2 com Wi-Fi · SSD1306 fora de SDA 21/SCL 22 · ECHO do HC-SR04 (5 V) direto no GPIO
· pino solto · pino que só chega a uma trilha sem alimentação · microcontrolador sem rede.

## Segurança

- O app escuta só em `127.0.0.1`.
- Toda requisição HTTP/WebSocket precisa de `Host` local e, se houver, `Origin` local. Um site
  aberto no navegador não consegue comandar o laboratório (nem por DNS rebinding). Testado:
  WebSocket com `Origin` de outro site → **403**; `Host` estranho → **403**.
- `laboratorio_salvar`/`abrir` só trabalham com arquivos `.json` (a extensão é forçada).

## Exemplo

`exemplos/laboratorio-iot.json`: roteador + Internet + broker MQTT + 4 ESP32 (clonados, IPs
10.0.2.16–19), cada um com LED verde + resistor 220 Ω no GPIO2 e DHT22 no GPIO4, sem avisos.
Gerado inteiro pelo MCP (roteiro de teste com 24 chamadas).

## Próximo no MCP

Quando o núcleo ESP32 existir (fase 1): `firmware_carregar`, `compilar`, `executar`/`pausar`/
`reiniciar`, `serial_ler`/`serial_escrever`/`serial_esperar`, `pino_ler`/`pino_definir`,
`peca_ajustar` em execução (temperatura do DHT, botão apertado), `eventos` do modo Simulação e
`tela_capturar` (imagem do display). Depois: os outros importadores (D19) dentro de
`laboratorio_importar` e o botão Importar na interface.
