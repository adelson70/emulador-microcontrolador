# 03 — Decisões técnicas

Cada decisão tem data, o porquê e o que a faria mudar. Decisão nova ou revista entra aqui com
data; a antiga fica riscada, não apagada.

---

## D1 — Um executável, com um crate por microcontrolador

*03/12/2026*

**Decisão.** O repositório é um *workspace* Cargo. Cada família de microcontrolador é um crate
na sua pasta (`mcus/esp32`, `mcus/avr`, `mcus/rp2040`…) e implementa o trait `Microcontrolador`
do crate `nucleo`. O executável `emulador-mcu` liga todos e escolhe em tempo de execução (tela
inicial ou `--mcu esp32`).

**Por quê.** Atende os dois pedidos ([00](00-fonte-da-verdade.md), R3 e R4): o usuário baixa um
programa só, e quem contribui trabalha numa pasta isolada. Protoboard, componentes, rede, editor e
monitor serial são escritos uma vez e servem a todos os chips — com executáveis separados isso
seria duplicado ou viraria uma biblioteca compartilhada de qualquer jeito.

**Custo aceito.** O executável fica maior (estimativa: 20–40 MB). Cada família vira uma *feature*
do Cargo, então dá para compilar uma versão só com ESP32 quando o tamanho importar.

**Mudaria se** alguma família exigir dependência nativa pesada ou de licença incompatível — aí
ela vira um executável auxiliar chamado pelo principal.

---

## D2 — O ESP32 parte do esp32sim, não do zero

*03/12/2026*

**Decisão.** A emulação dos chips ESP32 usa os crates do
[esp32sim](https://github.com/mikroverk/esp32sim) (Rust, MIT) como dependência Git fixada num
commit (`emu-core`, `esp-soc`, `esp-periph`, `xtensa-lx7`, `riscv-rv32`, `esp32`, `esp32s3`,
`esp32c3`, `esp32c6`…). O crate `mcus/esp32` é um **adaptador**: traduz o `Machine<S: Soc>` e o
`BoardModel` dele para o trait `Microcontrolador` e para a netlist da protoboard.

**Por quê.**

- Já roda ROM + bootloader + app sem patch, com Wi-Fi (AP virtual, WPA2, DHCP, DNS, NTP, NAT),
  em cinco chips, com testes comparando com placas reais. Escrever isso do zero são anos.
- MIT é compatível com a nossa licença (MIT OR Apache-2.0).
- Já está organizado em crates por chip — o mesmo desenho que queremos.

**Regras.**

- Correções no núcleo do chip vão **primeiro como PR para o esp32sim** (upstream); só fazemos
  *fork* se um PR necessário ficar parado. Isso evita carregar um fork divergente.
- O commit fixado é atualizado de propósito, com os testes de ouro rodando.
- O aviso de copyright do esp32sim acompanha o executável (`THIRD_PARTY_LICENSES`).

**Atenção.** O ESP32 clássico está marcado como *early* no esp32sim (o S3 é o mais maduro). Ver
[06](06-lacunas-e-pendencias.md) — medir o que falta para o DevKit V1 é a primeira tarefa.

**Mudaria se** o esp32sim for abandonado ou mudar para licença incompatível: aí fazemos fork do
último commit MIT.

---

## D3 — Interface: Tauri 2 + web (componentes `wokwi-elements`)

*03/12/2026*

**Decisão.** A janela do app é **Tauri 2** (Rust no processo principal, interface em
HTML/TypeScript na WebView do sistema). A protoboard e os componentes usam os web components do
[`@wokwi/elements`](https://github.com/wokwi/wokwi-elements) (MIT) mais os nossos, desenhados no
mesmo estilo SVG. Editor de código: Monaco.

**Por quê.**

- Desenhar placa, protoboard e 30+ componentes em SVG é muito mais rápido na web do que em egui
  ou outra GUI nativa; `wokwi-elements` já entrega dezenas deles prontos e com licença livre.
- ~~A mesma interface servirá à versão no navegador (o núcleo compila para WebAssembly).~~
  Revisto em 03/12/2026 (D18): sem WebAssembly, tudo local.
- Tauri gera um executável único e pequeno; no Windows usa a WebView2 que já vem no sistema.

**Alternativa descartada.** egui (usado no mic-limpo): ótimo para painéis, ruim para desenho
vetorial com arrastar fios e dezenas de componentes ilustrados.

**Como ficou (03/12/2026, micro fase f2-desktop).**

- O app com janela é o crate `app/desktop` (executável `emulador-mcu-desktop`). Ele sobe o mesmo
  servidor da CLI (crate `servidor`) em `127.0.0.1` e a janela abre a URL com a chave da sessão
  (EMU-SA-02). A interface é a mesma de `app/ui`, servida pelo executável; o Tauri não serve
  arquivos dela nem expõe IPC a ela (sem capabilities).
- Por quê: uma interface só para CLI, navegador e janela; o MCP Remoto (`emulador-mcu mcp`) acha o
  app com janela pelo mesmo arquivo da chave e o agente aparece ao vivo nela.
- A janela só navega dentro do servidor local (`on_navigation`). O menu Arquivo (novo, abrir,
  salvar, salvar como, sair) usa diálogos nativos do lado Rust (`tauri-plugin-dialog`) e manda os
  comandos `laboratorio_*` de sempre.
- CLI e app com janela são dois executáveis por enquanto: a CLI continua sem WebView (roda em
  servidor e em distro velha). Juntar os dois num só (subcomandos no app com janela) fica para
  depois.
- Instaladores pelo bundler do Tauri no `release.yml` (detalhes em [11](11-plataformas-windows-linux.md)).

---

## D4 — Linguagem do repositório e da interface

*03/12/2026*

Documentação em **português do Brasil** (o README tem um resumo em inglês para alcance). Código,
nomes de crates e identificadores: **português onde é nosso domínio** (`Microcontrolador`,
`Peca`, `Circuito`, `Rede`) e o termo técnico em inglês quando é padrão (`Bus`, `Soc`, `netlist`,
`pcap`). Interface com i18n desde o início: pt-BR primeiro, en depois.

---

## D5 — Licença: MIT OR Apache-2.0

*03/12/2026*

Padrão do ecossistema Rust, compatível com esp32sim (MIT), avr8js/rp2040js/wokwi-elements (MIT)
e com as ROMs da Espressif (Apache-2.0). **Impede** copiar código GPL/AGPL (QEMU, Velxio) —
desses só se estudam ideias e comportamento.

---

## D6 — Circuito: netlist digital + solver resistivo simples

*03/12/2026*

**Decisão.** A protoboard vira uma **netlist** (conjunto de nós elétricos). Cada nó resolve:

1. **Digital** (sempre): quem está dirigindo o nó (pino em saída, componente), pull-up/pull-down,
   alta impedância. Conflito de saídas (curto) vira aviso e não "queima".
2. **Resistivo** (quando há resistor/potenciômetro/LDR/NTC no nó): análise nodal simples (MNA
   só com resistores e fontes) para dar a tensão no pino de ADC e a corrente no LED (brilho).

Avisos didáticos: LED sem resistor, pino de 3,3 V ligado em 5 V, saída em curto com GND,
pino só de entrada (GPIO34–39) usado como saída, pinos de *strapping* (GPIO0, 2, 12, 15) puxados
de um jeito que impede o boot.

**Por quê.** Cobre 95% do que se monta com microcontrolador sem o custo de um SPICE.

**Estado (fase 2, crate `eletrica`, 03/12/2026).** Implementado e testado; ainda não ligado ao
`laboratorio` (a integração é do passo seguinte). O que há:

- **Análise nodal** com eliminação de Gauss (pivô parcial), sem dependências. Fios unem nós
  (union-find); fontes fixam a tensão do nó; cada nó ganha uma condutância mínima de 1 pS ao
  terra para não ficar singular.
- **Peças não lineares por iteração de estados** (LED, NPN, MOSFET-N): resolve, confere o
  estado de cada peça, refaz até estabilizar (máx. 60 passadas; senão aviso `NaoConvergiu`).
- **Modelos:** pino de saída 25 Ω (push-pull e dreno aberto), pull-up/down 45 kΩ, limiares de
  entrada 25%/75% de Vdd; LED por cor (Vf 2,0 a 3,0 V + 5 Ω); botão 0,1 Ω com rebote
  configurável e determinístico; potenciômetro em dois resistores; LDR (GL5528) e NTC 10k (β 3950)
  como resistor variável; NPN β 100, Vbe 0,7 V, Vce(sat) 0,2 V (corte, ativo, saturado); MOSFET-N
  com Vth e Rds(on) (sem diodo do corpo).
- **Avisos:** curto entre fontes de tensões diferentes, pino > 40 mA, LED > 30 mA, fonte > 1 A,
  entrada fora de 0..Vdd, entrada flutuante, não convergiu. Os limites são configuráveis.
- **Rápido:** `resolver()` só recalcula se algo mudou; setters só sujam se o valor mudou;
  `resolver_com` avisa os pinos cujo nível lido mudou, sem alocar. Medido: ~5 µs por recálculo
  real num circuito de ~30 nós (ver `docs/progresso/f2-eletrica.md`).
- **Limites conhecidos:** matriz densa (O(n³); serve para bancadas de dezenas de nós, não para
  centenas); sem PNP/MOSFET-P, capacitor, indutor ou transitório; ADC ideal (sem a
  não linearidade do ESP32); regime estático (o tempo só entra no rebote do botão).

---

## D7 — Componentes ("peças") são plugins

*03/12/2026*

**Decisão.** Cada peça implementa o trait `Peca` (pinos, reação a eventos de pino, barramentos
I2C/SPI/UART/1-Wire, desenho). As peças nativas são código Rust do próprio emulador.
~~Peças externas como WebAssembly (`wasmtime`).~~ Revisto em 03/12/2026 (D18): peças de terceiros
vêm como **peça declarativa** (JSON + SVG: pinos, desenho e comportamentos simples — LED, display
de 7 segmentos, teclado, chave) ou como contribuição em Rust no repositório.

---

## D8 — Rede: modo usuário por padrão

*03/12/2026*

- **Padrão:** a rede do esp32sim — AP virtual, sub-rede 10.0.2.0/24, NAT em modo usuário pelos
  sockets do PC. Não exige administrador nem driver.
- **Redirecionamento de porta:** `localhost:PORTA_PC → ESP32:PORTA` (servidor web, WebSocket,
  OTA). Configurável no painel de rede.
- **Vários dispositivos no mesmo projeto** (ex.: dois ESP32 conversando por ESP-NOW ou MQTT) ficam
  no mesmo ar virtual.
- **Ponte para a rede real, portas publicadas na LAN e hotspot real:** ampliado em D15 e
  [12](12-rede.md).
- **Captura:** todo quadro 802.11/Ethernet pode ir para `.pcap` (abre no Wireshark).

---

## D9 — Compilar o código do usuário

*03/12/2026*

O emulador roda binário; o código vira binário por ferramentas oficiais, **baixadas sob demanda**
para a pasta de dados do app (nada embutido no executável):

| Tipo de projeto | Ferramenta |
|---|---|
| Arduino (`.ino`) | `arduino-cli` + núcleo `esp32:esp32` (Espressif) |
| ESP-IDF | `idf.py` instalado pelo usuário (o app só chama) |
| PlatformIO | `pio run` instalado pelo usuário |
| Rust (`esp-hal`) | `cargo` + `espflash save-image` do usuário |
| MicroPython | imagem oficial baixada + sistema de arquivos montado pelo app |
| Pronto | `.bin` mesclado, trio bootloader/partições/app, ou `.elf` |

A primeira compilação Arduino baixa ~500 MB de toolchain — a tela avisa antes.

---

## D10 — ROMs de máscara baixadas, não embutidas

*03/12/2026*

As ROMs vêm do pacote oficial [`esp-rom-elfs`](https://github.com/espressif/esp-rom-elfs)
(Apache-2.0) e são baixadas no primeiro uso, com verificação de SHA-256, como o esp32sim faz. Se
o ESP-IDF estiver instalado, usa a cópia dele.

---

## D12 — Windows e Linux de primeira classe

*03/12/2026*

**Decisão.** Windows x86_64 e Linux x86_64 têm o mesmo nível: CI com testes de ouro nos dois,
pacotes nos dois (Windows: `.exe` NSIS, `.msi`, `.zip` portátil; Linux: AppImage, `.deb`,
`.rpm`), release no mesmo dia. arm64 em segundo nível; macOS sem garantia. Detalhes em
[11](11-plataformas-windows-linux.md).

**Por quê.** Pedido explícito (R12) e a dor A4 de [10](10-dores-e-oportunidades.md): nenhum
emulador ESP32 aberto publica binário para Windows, que é o sistema da maioria dos alunos e
laboratórios.

**Consequências.** Serial externa por pty no Linux e TCP/RFC2217 no Windows (COM virtual só
depois, por exigir driver); pasta de dados por plataforma e modo portátil; JIT x86_64 vira
prioridade (O1).

---

## D13 — Tempo emulado único e determinismo

*03/12/2026*

**Decisão.** Um só relógio emulado governa CPU, periféricos, RTC, peças, rede virtual e NTP
virtual. Com as mesmas entradas, a execução é idêntica (base para testes de ouro, gravação e
reprodução — O5 de [10](10-dores-e-oportunidades.md)). Quando o emulador anda mais devagar que o
real, a barra mostra o fator ("0,6× tempo real"); a rede real (NAT) é o único ponto não
determinístico e pode ser gravada para reprodução.

**Por quê.** Dor C6 (RTC no tempo do PC e simulação em outro ritmo) e confiança nos testes.

**Estado (03/12/2026, fase 1).** O crate `nucleo` tem o relógio: `Instante` (nanossegundos inteiros
desde o boot) e `Relogio` (ciclos ⇄ instante, conta inteira, sem `f64`). O trait `Microcontrolador`
só anda por `executar_ate(Instante)` e todo evento sai datado nele (`EventoPino`). O ESP32
converte com 240 MHz de referência (`CICLOS_POR_SEGUNDO`) e é determinístico: mesma entrada, mesmos
eventos (teste `mesma_entrada_mesmos_eventos` e o ouro `blink_gpio_eventos_datados`). O ritmo
(tempo real ou o mais rápido possível) fica com quem chama; o `rodar` anda o mais rápido que dá.
Falta: relógio compartilhado entre vários dispositivos e peças (fase 2/3).

---

## D14 — Interface com os conceitos do Packet Tracer

*03/12/2026* — pedido R14.

**Decisão.** A interface adota a organização do Cisco Packet Tracer, com visual próprio (nada de
ícones, arte ou layout copiados):

| Packet Tracer | Aqui |
|---|---|
| Vista Lógica / Física | **Mapa** (dispositivos e rede) / **Bancada** (protoboard de um dispositivo) |
| Modo Tempo real / Simulação | **Tempo real** / **Simulação**: relógio pausado, lista de eventos (pacote Wi-Fi, MQTT, HTTP, transação I2C/SPI, borda de GPIO), passo a passo, animação do pacote no Mapa, filtro por protocolo |
| Janela do dispositivo (Physical, Config, CLI, Desktop) | Abas **Placa**, **Configuração**, **Código**, **Serial**, **Arquivos** |
| Paleta de dispositivos por categoria | Paleta de peças e dispositivos, com busca |
| PCs virtuais com navegador | **Dispositivos de apoio**: PC virtual com navegador, broker MQTT, servidor HTTP, roteador/AP, switch, celular, nuvens "Internet" e "Rede do PC" |
| Activity Wizard | **Modo aula** com correção automática (O8) |

**Complexidade progressiva.** Projeto com uma placa abre direto na Bancada; o Mapa aparece ao
adicionar o segundo dispositivo ou uma nuvem de rede; Simulação é um botão.

**Por quê.** O modelo é conhecido de quem estuda redes, encaixa com vários dispositivos (B1) e o
modo Simulação é possível porque a emulação é determinística (D13) — nenhum emulador de
microcontrolador mostra o pacote MQTT ou a transação I2C passo a passo.

---

## D15 — Rede em cinco modos, até a placa de rede do PC

*03/12/2026* — pedido R15. Detalhes em [12](12-rede.md).

**Decisão.** Modos por dispositivo: **Isolada**, **NAT** (padrão), **Publicada** (portas em todas
as interfaces + mDNS), **Ponte** (MAC e IP próprios na LAN real, pela placa de rede do PC — Npcap
no Windows, raw socket/TAP no Linux, MAC-NAT quando a placa é Wi-Fi) e **Hotspot real**
(experimental: a placa Wi-Fi do PC vira o SoftAP do ESP32). O que exige privilégio fica num
binário auxiliar mínimo. Expor na rede é sempre opt-in, bloqueado em rede pública.

**Por quê.** Atende "quem estiver na rede poder acessar" sem quebrar o padrão seguro e sem admin.
O Npcap não é redistribuível sem licença OEM: o app detecta e orienta a instalação, não embute.

---

## D16 — Laboratório escalável e desempenho como requisito

*03/12/2026* — pedidos R16–R18. Detalhes em [13](13-laboratorio-e-desempenho.md).

**Decisão.**

- O projeto é um **laboratório** de N dispositivos; cada um é uma tarefa num **pool de threads**
  do tamanho dos núcleos do PC; dispositivo ocioso não ocupa thread (*idle skipping*).
- **Dois regimes de tempo:** sincronizado por janelas (determinístico, laboratório fechado,
  Simulação) e tempo real (sempre que há ligação com o mundo real). Troca automática.
- **Cada dispositivo tem IP próprio**: DHCP do roteador virtual; na ponte, MAC e IP reais por
  dispositivo; no modo Publicada, porta e nome mDNS por dispositivo.
- **Desempenho tem metas numéricas** (20 ESP32 IoT em tempo real num PC de 4 núcleos; ≤ 30 MB por
  ESP32; boot < 1 s) e **testes de desempenho no CI** em Windows e Linux: regressão > 10% quebra o
  build.
- **JIT x86_64** deixa de ser "se precisar" e passa a ser item do roteiro (fase 5), porque é o que
  separa "funciona" de "rápido" nos PCs Intel/AMD.

**Por quê.** Sem metas e sem medição contínua, "ultra otimizado" vira promessa. Os números são
iniciais e serão recalibrados com a medição da fase 1 (L2, L22).

---

## D17 — MCP comanda o app aberto; o agente aparece ao vivo

*03/12/2026* — pedido R19. Detalhes em [14](14-mcp-e-agente.md).

**Decisão.**

- O app (`emulador-mcu abrir`) é a fonte única do estado: servidor local em `127.0.0.1:4810` com a
  interface, o histórico de desfazer e o salvamento.
- `emulador-mcu mcp` é um servidor MCP por stdio (JSON-RPC escrito à mão, sem SDK, para não depender
  de macro que muda a cada versão). Se o app está aberto, manda os comandos para ele; senão, abre
  um no mesmo processo e mostra a interface.
- **Ferramenta = comando.** O nome da ferramenta é a `acao` do comando; usuário e agente usam o
  mesmo caminho.
- Ações do agente viram eventos animados (cursor, clique, fio desenhado seguindo o cursor, balão).
  O servidor espera o *ack* da animação antes de responder, então o agente anda no ritmo da tela.
- Segurança: só `127.0.0.1`, `Host`/`Origin` locais obrigatórios, arquivos só `.json`.
- Segurança, complemento de 03/12/2026 (auditoria, EMU-SA-02): `/api/*` e `/ws` também exigem o
  segredo aleatório da sessão (cookie `HttpOnly; SameSite=Strict` trocado em `/?chave=`, ou
  `Authorization: Bearer`). O MCP Remoto lê o segredo de um arquivo só do usuário. Detalhes em
  [14](14-mcp-e-agente.md#segurança).

**Interface, por enquanto, no navegador local.** A janela própria (Tauri, D3) vem depois e usa a
mesma interface. Nos dois casos é página local servida pelo próprio executável, sem internet.

---

## D18 — Sem WebAssembly; tudo local

*03/12/2026* — pedido R20.

**Decisão.** Nada de WebAssembly no projeto: nem núcleo no navegador (a antiga fase 9 "Navegador"
sai do roteiro), nem peças `.wasm` (D7 revisto), nem o build wasm do esp32sim. Tudo roda no
executável local (Windows/Linux). A interface é HTML/JS servida pelo próprio executável em
`127.0.0.1`, sem CDN e sem recurso externo; a compilação de firmware usa toolchains baixadas para
a pasta de dados (D9). A única rede externa é a que o firmware emulado usar (D15).

**Consequências.** Laboratório em celular/tablet (antiga G4) fica fora; o "laboratório no
servidor" (O18) continua possível como executável local numa máquina da rede.

---

## D19 — Importar de vários serviços

*03/12/2026* — pedido R21.

**Decisão.** Importadores convertem projetos de outros simuladores e ferramentas para o
`projeto.json`. Peça desconhecida vira "peça genérica" com os pinos do original e um aviso; nada é
descartado em silêncio. Cada importador tem testes com arquivos reais (com licença que permita
guardá-los em `testes/importar/`).

| Origem | Formato | O que dá para trazer | Fase |
|---|---|---|---|
| **Wokwi** | `diagram.json` + `sketch.ino` + `libraries.txt` (+ `wokwi.toml`) | placas, peças, fios, atributos, código e bibliotecas | 4 |
| **Velxio** | JSON de projeto exportado | placas, peças, fios, código | 4 |
| **Fritzing** | `.fzz` (zip com `.fz` XML) | vista protoboard: peças, furos e fios | 4 |
| **SimulIDE** | `.sim1` / `.simu` (XML) | componentes e ligações (circuito) + firmware | 4 |
| **Arduino IDE** | pasta do sketch (`.ino` + abas) | código e bibliotecas usadas | 2 |
| **PlatformIO** | `platformio.ini` + `src/` | placa, framework, bibliotecas, código | 2 |
| **ESP-IDF / Rust (esp-hal)** | pasta do projeto | código e alvo | 2 |
| **KiCad** | `.kicad_sch` / netlist | componentes e ligações (vira bancada com fios) | 5+ |
| **EasyEDA** | JSON de esquemático | componentes e ligações | 5+ |
| **Tinkercad Circuits** | não exporta o circuito em formato aberto; dá para trazer o código | código (`.ino`); circuito a verificar | 5+ |
| **Proteus** | binário proprietário | — (fora; só código) | — |

Exportar: `projeto.json`, `diagram.json` (Wokwi), netlist KiCad (O12), PNG/SVG e lista de
materiais.

**Estado em 03/12/2026** (crate `importar`; ferramentas `laboratorio_importar` e
`laboratorio_exportar` — ver [14](14-mcp-e-agente.md#importar-laboratorio_importar-d19)):

- ✅ **Wokwi**: placa ESP32, 13 tipos de peça, protoboard (encaixes `$bb`), fios com cor, atributos.
  A importação **adiciona** um ESP32 novo (não substitui o laboratório).
- ✅ **Fritzing** (`.fzz`/`.fz`): `moduleIdRef` → catálogo, protoboard do Fritzing → furos, fios
  (com pontos de dobra), ESP32 pelos nomes de pino do `.fzp`. Ids de conector do núcleo e
  polaridade das trilhas são suposições (sem `.fzz` real à mão).
- ✅ **SimulIDE** (`.sim1`/`.simu`): só o formato; circuito vai para um ESP32 vazio (o SimulIDE não
  tem ESP32); microcontroladores do SimulIDE ficam em `nao_importadas`.
- ✅ **Arduino IDE** (pasta do sketch + `sketch.yaml`) e **PlatformIO** (`platformio.ini` + `src/`):
  placa, framework, bibliotecas e código; criam um ESP32 vazio. Placa de outra família é recusada
  até as fases 6 a 8.
- ✅ **Exportar**: `diagram.json` do Wokwi (ida e volta com o importador) e netlist KiCad (.net).
- 🟡 **Velxio**: pendente. Sem formato de projeto documentado publicamente; o código deles é
  AGPL/comercial e não é usado como referência.
- O código dos sketches é lido e informado, mas ainda **não é guardado** (o modelo não tem lugar
  para firmware até a fase 1).
- Diferença desta decisão: ainda **não há "peça genérica"**. Peça sem equivalente fica de fora,
  listada em `nao_importadas`, e as ligações dela vão para `avisos` (nada some em silêncio).
- Os testes usam arquivos escritos pelo projeto (`importar/testes/`), não projetos de terceiros.
  Arquivos reais com licença livre ainda faltam, principalmente do Fritzing e do SimulIDE.
- ESP-IDF, KiCad (importar), EasyEDA: não começados.

---

## D11 — Ferramentas de trabalho

*03/12/2026*

- **graphify:** antes de mexer no esp32sim ou num crate grande, gerar/consultar o grafo
  (`graphify-out/`) em vez de varrer arquivos. Atualizar depois de mudanças grandes.
- **Auditoria de segurança** (skill `security-audit`, perfil `quick`) antes de cada release
  pública; resultado registrado em `docs/seguranca/`.
- **Navegador automatizado** (testes da interface): Obscura via CDP, nunca Chrome headless.
- **CI:** GitHub Actions com build e testes de ouro em Windows, Linux e macOS.
