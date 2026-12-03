# emulador-microcontrolador

Emulador de microcontroladores **open source**, escrito em **Rust**, num **único executável**:
abra o programa, escolha o microcontrolador (começando pelo **ESP32**), monte o circuito numa
**protoboard virtual**, coloque o seu código e rode — com **rede de verdade** (Wi-Fi virtual com
saída para a internet), monitor serial e componentes (LED, botão, sensores, displays…).

> **Estado (03/12/2026):** laboratório ao vivo + **MCP para agentes de IA** (42 ferramentas)
> funcionando; **firmware rodando no laboratório** (ESP32, ESP32-S3, Arduino Uno e Raspberry Pi
> Pico) com o circuito resolvido pelo solver elétrico e as peças (LED, botão, DHT22, SSD1306,
> LCD…) reagindo aos pinos; **interface de execução** na Bancada (Firmware…, Compilar, Executar,
> Pausar, velocidade; Serial, Plotter, Lógica e Compilação; peças vivas; editor de código
> próprio; Importar/Exportar), com o cursor do agente clicando nos mesmos botões; **rede virtual
> ligada à execução** (um ESP32 com firmware real pega IP por DHCP e pinga o roteador) e **modo
> Simulação** passo a passo no estilo Packet Tracer; ESP32-C3 e C6 na CLI e no Mapa (ainda sem
> rodar no laboratório); importação de Wokwi, Fritzing, SimulIDE, Arduino IDE e PlatformIO e
> exportação para Wokwi e KiCad; `emulador-mcu rodar` (família ESP32, ATmega328P, RP2040) e
> `emulador-mcu compilar`; CI em Windows, Linux x86_64 e arm64. Veja o
> [roteiro](docs/08-roteiro.md).

## Baixar

Site: **https://adelson70.github.io/emulador-microcontrolador/** ·
[Windows (.zip)](https://github.com/adelson70/emulador-microcontrolador/releases/latest/download/emulador-mcu-windows-x86_64.zip) ·
[Linux (.tar.gz)](https://github.com/adelson70/emulador-microcontrolador/releases/latest/download/emulador-mcu-linux-x86_64.tar.gz) ·
[todas as versões](https://github.com/adelson70/emulador-microcontrolador/releases)

Os executáveis são gerados pelo GitHub Actions (`.github/workflows/release.yml`) ao enviar uma tag
`v*`. O site fica em `site/` e é publicado pelo `.github/workflows/site.yml`.

## Usar agora

```bash
cargo build --release
./target/release/emulador-mcu abrir exemplos/laboratorio-iot.json   # abre a interface
claude mcp add emulador -- /caminho/emulador-mcu mcp                # liga na sua IA
```

Depois peça à IA, por exemplo: *"monte um laboratório com 3 ESP32 num roteador com broker MQTT,
cada um com um LED e resistor no GPIO2 e um DHT22 no GPIO4"* — e acompanhe o cursor dela
montando. Detalhes em [docs/14](docs/14-mcp-e-agente.md).

*Open-source microcontroller emulator in Rust: one executable, pick the MCU (ESP32 first),
wire parts on a virtual breadboard, run your firmware with real networking. Docs are in
Brazilian Portuguese for now.*

## O que vai fazer

- **Um executável, vários microcontroladores.** Cada família fica na sua pasta (`mcus/esp32`,
  `mcus/avr`, `mcus/rp2040`…), mas tudo é compilado num programa só; o MCU é escolhido na tela
  inicial ou com `--mcu`.
- **Firmware de verdade.** O ESP32 roda a ROM, o bootloader e o seu app sem alteração (o mesmo
  `.bin` que iria para a placa). Arduino, ESP-IDF, MicroPython e Rust (`esp-hal`) funcionam
  igual.
- **Protoboard virtual.** Arraste a placa e os componentes, ligue os fios; o circuito vira uma
  netlist que conversa com os pinos emulados.
- **Rede de laboratório e rede real.** Do Wi-Fi virtual isolado até a **ponte com a placa de
  rede do PC**: o ESP32 emulado pega IP do seu roteador e qualquer um na rede acessa, como uma
  placa física ([docs/12](docs/12-rede.md)).
- **Laboratório com dezenas de microcontroladores**, cada um com seu IP, conversando entre si, com
  placas físicas da sua rede e com a internet — rápido o bastante para rodar em tempo real
  ([docs/13](docs/13-laboratorio-e-desempenho.md)).
- **Mapa e modo Simulação** inspirados no Packet Tracer: vários dispositivos, pacotes MQTT/HTTP e
  transações I2C animados passo a passo.
- **Código dentro do app.** Editor, botão *Compilar e rodar* (Arduino via `arduino-cli`) ou
  carregue um `.bin`/`.elf` pronto.
- **Sem nuvem, sem assinatura, sem WebAssembly.** Tudo roda no executável local, inclusive a
  compilação.
- **Agente de IA ao vivo (MCP).** Claude, Codex e outros montam o laboratório e você vê o cursor
  deles trabalhando.
- **Importa de outros serviços:** Wokwi, Velxio, Fritzing, SimulIDE, Arduino IDE, PlatformIO…
- **Windows e Linux de primeira classe.** Instalador `.exe`/`.msi`/portátil no Windows;
  AppImage/`.deb`/`.rpm` no Linux. Sem Docker, sem Python, sem MSYS2.

## Por que mais um emulador?

Porque as dores de quem usa os atuais continuam sem resposta: offline só no plano pago, um
microcontrolador por vez, nenhum emulador ESP32 aberto com binário para Windows, analógico fraco,
flash que some ao reiniciar. O levantamento completo, com links para as issues mais votadas, está
em [docs/10](docs/10-dores-e-oportunidades.md).

## Documentação

| Doc | Assunto |
|---|---|
| [00 — Fonte da verdade](docs/00-fonte-da-verdade.md) | o que foi pedido, com data; manda sobre as demais |
| [01 — Visão e objetivos](docs/01-visao-e-objetivos.md) | para quem é, o que resolve, o que não é |
| [02 — Escopo](docs/02-escopo.md) | o que entra em cada versão e o que fica de fora |
| [03 — Decisões técnicas](docs/03-decisoes-tecnicas.md) | Rust, Tauri, base esp32sim, licença, rede, compilação |
| [04 — Identidade visual](docs/04-identidade-visual.md) | aparência da protoboard, cores, componentes |
| [05 — Telas e fluxo](docs/05-telas-e-fluxo.md) | telas do app e o caminho do usuário |
| [06 — Lacunas e pendências](docs/06-lacunas-e-pendencias.md) | o que ainda não sabemos e precisa ser medido/decidido |
| [07 — Referências e licenças](docs/07-referencias-e-licencas.md) | projetos estudados, o que dá para reaproveitar e o que não |
| [08 — Roteiro](docs/08-roteiro.md) | fases, entregas e critérios de pronto |
| [09 — Arquitetura](docs/09-arquitetura.md) | pastas, crates, traits e o caminho de um sinal do código ao LED |
| [10 — Dores e oportunidades](docs/10-dores-e-oportunidades.md) | o que incomoda quem usa Wokwi/Velxio/SimulIDE/etc. e as melhorias que ninguém faz |
| [11 — Windows e Linux](docs/11-plataformas-windows-linux.md) | plataformas suportadas, pacotes, diferenças entre os sistemas e CI |
| [12 — Rede](docs/12-rede.md) | modos de rede, da rede isolada à ponte com a placa de rede do PC e hotspot real |
| [13 — Laboratório e desempenho](docs/13-laboratorio-e-desempenho.md) | vários dispositivos com IP próprio, mundo real, regimes de tempo, metas e técnicas de desempenho |
| [14 — MCP e agente ao vivo](docs/14-mcp-e-agente.md) | como ligar na IA, as 42 ferramentas, cursor do agente, execução do firmware, rede e Simulação, segurança |

Para contribuir, leia [CONTRIBUTING.md](CONTRIBUTING.md). Agentes de IA (Codex, Claude Code)
seguem o [AGENTS.md](AGENTS.md).

## Licença

Dupla, à escolha de quem usa: [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE) — o padrão do
ecossistema Rust. Código de terceiros mantém a licença original (ver
[docs/07](docs/07-referencias-e-licencas.md)).

Projeto não oficial, sem vínculo com a Espressif, Arduino, Raspberry Pi ou Wokwi.
