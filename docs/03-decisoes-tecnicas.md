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
- A mesma interface servirá à versão no navegador (o núcleo compila para WebAssembly — o esp32sim
  já tem build wasm).
- Tauri gera um executável único e pequeno; no Windows usa a WebView2 que já vem no sistema.

**Alternativa descartada.** egui (usado no mic-limpo): ótimo para painéis, ruim para desenho
vetorial com arrastar fios e dezenas de componentes ilustrados.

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

---

## D7 — Componentes ("peças") são plugins

*03/12/2026*

**Decisão.** Cada peça implementa o trait `Peca` (pinos, reação a eventos de pino, barramentos
I2C/SPI/UART/1-Wire, desenho). As peças nativas são crates Rust em `pecas/`. Peças externas
podem vir como **WebAssembly** (rodadas com `wasmtime`), para que qualquer pessoa crie uma peça
sem recompilar o emulador.

**A verificar** ([06](06-lacunas-e-pendencias.md)): se o formato de peça `.wasm` do esp-emulator
da Espressif for documentado e de licença aberta, adotá-lo em vez de inventar outro — assim peças
de um funcionam no outro.

---

## D8 — Rede: modo usuário por padrão

*03/12/2026*

- **Padrão:** a rede do esp32sim — AP virtual, sub-rede 10.0.2.0/24, NAT em modo usuário pelos
  sockets do PC. Não exige administrador nem driver.
- **Redirecionamento de porta:** `localhost:PORTA_PC → ESP32:PORTA` (servidor web, WebSocket,
  OTA). Configurável no painel de rede.
- **Vários dispositivos no mesmo projeto** (ex.: dois ESP32 conversando por ESP-NOW ou MQTT) ficam
  no mesmo ar virtual.
- **Depois:** ponte para a rede local real (TAP no Linux, adaptador virtual no Windows) para o
  ESP32 aparecer na LAN com IP próprio. Exige privilégio — opcional.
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

---

## D11 — Ferramentas de trabalho

*03/12/2026*

- **graphify:** antes de mexer no esp32sim ou num crate grande, gerar/consultar o grafo
  (`graphify-out/`) em vez de varrer arquivos. Atualizar depois de mudanças grandes.
- **Auditoria de segurança** (skill `security-audit`, perfil `quick`) antes de cada release
  pública; resultado registrado em `docs/seguranca/`.
- **Navegador automatizado** (testes da interface): Obscura via CDP, nunca Chrome headless.
- **CI:** GitHub Actions com build e testes de ouro em Windows, Linux e macOS.
