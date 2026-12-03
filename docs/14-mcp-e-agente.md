# 14 — MCP: o agente de IA montando o laboratório ao vivo

Pedido de 03/12/2026 ([00](00-fonte-da-verdade.md), R19): *"implemente para ter MCP para
integrações com as IAs, aí pode fazer tudo o MCP … criar, editar, colocar, seria o agente
automatizado ali mexendo e criando o laboratório, precisa ser em tempo real, aparece o mouse do
agente ali e ele vai criando as coisas"*.

**Estado: implementado** (laboratório, rede, peças, fios, avisos, salvar/abrir, desfazer, cursor ao
vivo, importar e exportar). O núcleo (`nucleo`) e o `emulador-mcu rodar` já executam firmware, mas a
**execução do firmware** só entra nas ferramentas quando o laboratório passar a rodar o chip.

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

## Ferramentas (24)

| Grupo | Ferramenta | O que faz |
|---|---|---|
| Ver | `laboratorio_estado` | tudo: dispositivos (IP, MAC, modo de rede), peças, fios, links, avisos |
| | `catalogo` | tipos de dispositivos e peças, pinos, furos, formato dos pontos, coordenadas, cores |
| | `circuito_verificar` | avisos elétricos de um dispositivo ou de todos |
| Laboratório | `laboratorio_novo`, `laboratorio_renomear`, `laboratorio_salvar`, `laboratorio_abrir`, `desfazer` | arquivo `.json`; depois de salvo, toda mudança é gravada sozinha |
| Importar | `laboratorio_importar` | projeto do Wokwi, Fritzing, SimulIDE, Arduino IDE ou PlatformIO vira um ESP32 **novo** (ver abaixo) |
| Exportar | `laboratorio_exportar` | a bancada de um ESP32 como `diagram.json` do Wokwi ou netlist `.net` do KiCad; não altera o laboratório |
| Mapa | `dispositivo_adicionar`, `dispositivo_editar`, `dispositivo_remover`, `dispositivo_clonar` | ESP32, roteador, switch, broker MQTT, servidor HTTP, PC, celular, nuvens; clonar N com MAC/IP próprios |
| Rede | `rede_conectar`, `rede_desconectar`, `rede_configurar` | Wi-Fi/cabo; DHCP por roteador (10.0.2.x, 10.0.3.x…); switch transparente; IP fixo; modo isolada/nat/publicada/ponte |
| Bancada | `peca_adicionar`, `peca_editar`, `peca_remover` | 12 peças; **encaixe** nos furos da protoboard (`{"A":"e12","K":"e13"}`) ou solta |
| | `fio_ligar`, `fio_remover` | `placa:<pino>` (aceita `D2`, `GPIO2`, `VP`, `TX0`…), `protoboard:<furo>` (`a12`, `t-5`, `b+30`), `<peça>:<pino>` |
| Tela | `vista_mostrar`, `dizer` | levar o usuário a uma vista; narrar |

Erros voltam com `isError: true` e uma mensagem que diz o que é válido (ex.: *"a placa não tem o
pino 'GPIO99' (veja catalogo → placa_esp32_devkit_v1)"*), para o agente se corrigir sozinho.

## Importar (`laboratorio_importar`, D19)

Argumentos: `formato` (`wokwi`, `fritzing`, `simulide`, `arduino`, `platformio` ou `auto`, padrão),
`caminho` (arquivo ou pasta) **ou** `conteudo` (texto do arquivo principal). Código em `importar/`.
Com `auto`: pasta com `diagram.json` = Wokwi, com `platformio.ini` = PlatformIO, com `.ino` =
Arduino; arquivo pela extensão (`.json`, `.fzz`/`.fz`, `.sim1`/`.simu`, `.ino`/`sketch.yaml`,
`platformio.ini`); `conteudo` pelo começo do texto (`{` Wokwi, `<` Fritzing ou SimulIDE, `[`
PlatformIO; sketch só com `formato: arduino`).

- **Adiciona, não substitui.** Cria um ESP32 novo (nome = pasta ou arquivo do projeto) com a
  bancada importada; o que já existe fica. Entra no desfazer como uma ação só. Se der erro no meio,
  o laboratório não muda.
- Tudo é criado por `peca_adicionar` e `fio_ligar` (`laboratorio::aplicar`): a validação é a mesma
  da interface e do agente.
- Resposta: `dados.pecas` (id de origem → ids criados), `fios`, `encaixes`, `nao_importadas`
  (peças sem equivalente), `avisos` (ligações ignoradas e diferenças), `codigo` e `bibliotecas`;
  `placa` e `framework` quando o projeto citar.
- Arquivo de até 10 MB. `.fzz` é lido com um descompressor deflate próprio (limites de tamanho e de
  quantidade de entradas).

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

**Fritzing** (`.fzz` = zip com o `.fz` e os `.fzp`; ou `.fz` solto): converte a **vista protoboard**.

- `moduleIdRef` → catálogo: LED, resistor (`resistance`), botão, potenciômetro, LDR, buzzer pelos
  ids de conector do núcleo; LED RGB, DHT22, HC-SR04, SSD1306, servo e relé (peças de terceiros)
  pelo **nome do pino** no `.fzp` de dentro do `.fzz`.
- ESP32 = peça cujo módulo ou título cita "esp32"; o nome do pino (`IO2`, `GND`…) vem do `.fzp`.
  Sem o `.fzp`, o pino sem nome vira aviso.
- Protoboard do Fritzing (`pin12E`) → furo (`e12`); perna ligada direto a furo vira **encaixe**.
  Trilhas `W`/`X` (topo) e `Y`/`Z` (base): a polaridade vem de onde a trilha é ligada (GND → `-`,
  3V3/VIN → `+`); sem pista, é assumida e avisada.
- Fios (`WireModuleID`) ligados entre si (pontos de dobra) formam uma rede só e viram fios entre
  os pontos reais; a cor vem de `wireExtras`. Fio só da vista esquemática ou de placa de circuito
  não conta. Peça sem equivalente vai para `nao_importadas`.
- **Não verificado com `.fzz` real do Fritzing** (sem arquivo com licença livre à mão): os ids de
  conector do núcleo (LED: `connector0` = cátodo, `connector1` = ânodo) e a polaridade das trilhas
  são suposições, marcadas nos avisos. Os testes usam arquivos escritos pelo projeto.

**SimulIDE** (`.sim1`/`.simu`, XML; só o formato, nenhum código do SimulIDE): componentes `Resistor`
(`Resistance` + `Unit`), `Led` (`Color`), `Ground`, `Node`, fontes de tensão e `Connector`
(`startpinid`/`endpinid`). Terra e nós viram as redes; cada rede vira fios entre os pontos reais
(`placa:GND`, `placa:3V3`, pinos de peça). O SimulIDE não tem ESP32: o circuito entra num ESP32
vazio; ligações a Arduino/AVR/PIC e instrumentos (osciloscópio) vão para `nao_importadas` e
`avisos`, e o firmware (`Program`) é só citado. Pino não reconhecido recebe o próximo pino livre da
peça, com aviso. Também sem arquivo real à mão: os nomes de atributo e de pino são o que se sabe
do formato.

**Arduino IDE** (pasta do sketch, ou o `.ino` / `sketch.yaml` dela): lê o `.ino` e as abas (`.ino`,
`.cpp`, `.h`) e o `sketch.yaml` do Arduino CLI (`default_fqbn`, `profiles` com `fqbn` e
`libraries`; o perfil escolhido é o `default_profile`). Bibliotecas = as do `sketch.yaml` + os
`#include <...>` que não são do núcleo do ESP32. Não descreve circuito: cria um ESP32 vazio e informa
a placa em `dados.placa`. Placa de outra família (AVR, RP2040, ESP8266) é **recusada** com erro
claro até as fases 6 a 8, sem mudar o laboratório.

**PlatformIO** (pasta ou `platformio.ini`): ambiente escolhido por `[platformio] default_envs` (ou
o primeiro `[env:...]`, com aviso se houver vários), com `[env]` comum, `extends`, linhas de
continuação e `${secao.chave}`. Lê `platform`, `board`, `framework` e `lib_deps`; o código vem de
`src/` e `include/` (até 3 níveis). Mesma regra de placa e de ESP32 vazio do Arduino.

**Código:** o firmware é lido e resumido em `dados.codigo` (arquivo, linhas, bytes), mas **não é
guardado**: o modelo ainda não tem lugar para ele (fase 1).

**Velxio: pendente.** Não achei documentação pública do formato de projeto (a pasta `docs/` do
repositório deles não descreve o JSON de projeto) e o código tem licença AGPL/comercial, que não
podemos copiar nem usar como referência. Pedir `formato: velxio` devolve esse motivo. Quando
houver formato documentado, entra com arquivos de teste próprios.

**Pendentes:** ESP-IDF, KiCad (importar), EasyEDA; peça genérica para o que não tem equivalente;
código guardado no projeto (fase 1); botão Importar/Exportar na interface.

## Exportar (`laboratorio_exportar`, D19)

Argumentos: `formato` (`wokwi` ou `kicad`), `dispositivo` (id do ESP32; opcional se houver só um) e
`caminho` (opcional: arquivo ou pasta; grava `<dispositivo>.json` ou `<dispositivo>.net`). O texto
sempre volta em `dados.conteudo`. **Não altera o laboratório**, não entra no desfazer e não gera
evento na interface. Código em `importar/src/exportar.rs`.

- **`wokwi`** (`diagram.json`): placa `wokwi-esp32-devkit-v1`, peças com os atributos de volta
  (cor, ohms, posição…), protoboard `wokwi-breadboard` (encaixe → `$bb`), fios com cor. **Ida e
  volta:** o que sai daqui entra de novo em `laboratorio_importar` com as mesmas peças, encaixes e
  fios (teste `ida_e_volta_do_wokwi`). Peça sem equivalente no Wokwi (LDR sozinho) vai para
  `dados.avisos`.
- **`kicad`** (netlist `.net`, S-expression do KiCad 6+): componentes (`comp`) e redes (`net`)
  calculadas pela **ligação elétrica real** (fios, furos e trilhas da protoboard, pernas
  encaixadas); a rede leva o nome do pino da placa (`GND`, `GPIO2`) ou `Net-(D1-K)`. Abre no
  Pcbnew para desenhar a placa. Os componentes saem sem símbolo da biblioteca do KiCad e só LED,
  resistor e botão têm footprint: o resto o usuário associa lá.
- Ainda não existe: `projeto.json` por esta ferramenta (use `laboratorio_salvar`), PNG/SVG e lista de
  materiais (O7).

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
`tela_capturar` (imagem do display). Depois: o botão Importar/Exportar na interface.
