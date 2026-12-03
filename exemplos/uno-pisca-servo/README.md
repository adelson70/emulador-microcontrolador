# Arduino Uno: pisca o LED e varre um servo

`uno-pisca-servo.ino` (nosso, MIT OR Apache-2.0) pisca o LED do D13 e move um servo no D9 com
pulso feito à mão (sem biblioteca). A serial mostra o ângulo a cada passo. No laboratório:
`arduino-1` com resistor de 220 Ω + LED verde no D13 e um servo SG90 no D9 (5V e GND2).

Pela interface:

1. `emulador-mcu abrir exemplos/uno-pisca-servo/laboratorio.json`
2. Na bancada do `uno` (id `arduino-1`), aba **Código**: cole o conteúdo de `uno-pisca-servo.ino`. (O botão
   **Importar** ainda recusa projetos de Uno; ver `docs/14`.)
3. **Compilar** (baixa o arduino-cli e o núcleo `arduino:avr` na primeira vez) e **Executar**.
   O LED do D13 pisca, o servo gira, a serial mostra `angulo:…` e a aba **Lógica** mostra D13 e D9.

Pelo MCP (agente):

1. `laboratorio_abrir` com `caminho: "exemplos/uno-pisca-servo/laboratorio.json"`.
2. `compilar` com `pasta: "exemplos/uno-pisca-servo"`, `fqbn: "arduino:avr:uno"`,
   `dispositivo: "arduino-1"`.
3. `executar`; `serial_esperar` com `texto: "angulo"`; `execucao_estado` mostra `led-1.aceso` e
   `servo-1.angulo`.

Sem tela: `emulador-mcu compilar exemplos/uno-pisca-servo --fqbn arduino:avr:uno` e depois
`emulador-mcu rodar <o .hex gerado> --chip atmega328p --segundos 2 --trace-gpio` (o trace usa a
numeração do Uno: GPIO13 = D13).

**Verificado em 03/12/2026** (Windows, Obscura): montado pelo MCP, compilado pelo `compilar` com
`codigo` (arduino-cli 1.6.0, `arduino:avr@1.8.8`, 3666 bytes de flash e 222 de RAM), LED do D13
aceso pelo pino, serial com `angulo:…`, aba Lógica com D13 e D9. É a tela principal do site
(`site/img/bancada-uno-*.webp`). Pela CLI: `compilar` deu o mesmo tamanho e `rodar --chip
atmega328p --trace-gpio` mostra `Ola do Uno!`, `angulo:…` e o GPIO13 (D13) alternando. A
ferramenta MCP `compilar` com `pasta` não foi rodada com este sketch (só com `codigo`).
