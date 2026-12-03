Prévia do emulador-microcontrolador. Detalhes e o que ainda falta: README e docs/08-roteiro.md.

**O que funciona:**
- **Laboratório:** Mapa com ESP32, Arduino Uno, Raspberry Pi Pico, roteador, switch, broker MQTT,
  servidor HTTP, PC, celular e Internet; rede virtual com DHCP, NAT e porta Publicada.
- **Firmware na bancada:** ESP32 (DevKit V1 e S3), Arduino Uno (AVR) e Pico (RP2040) rodam o mesmo
  `.bin`/`.hex`/`.uf2` da placa. Os LEDs acendem pelo pino, o servo gira, o botão é lido pelo
  firmware e o solver elétrico avisa antes de queimar.
- **Interface:** Serial, Plotter e aba Lógica; editor de código e botão Compilar (arduino-cli
  baixado sob demanda); modo Simulação estilo Packet Tracer.
- **Importar e exportar:** importa Wokwi, Fritzing, SimulIDE, Arduino IDE e PlatformIO; exporta
  `diagram.json` do Wokwi e netlist KiCad.
- **Agente de IA (MCP, 42 ferramentas):** monta, compila, executa e lê a serial ao vivo, com o
  cursor dele na tela.
- **Segurança:** a API local exige uma chave por sessão (o CLI abre o navegador com ela). O
  firmware emulado não alcança o próprio app pela rede.

**Ainda não:** instaladores (.msi/AppImage), ponte com a placa de rede real, ESP32-C3/C6 na bancada
(rodam pela linha de comando), I2C/SPI de hardware nos pinos, ESP8266.

Como usar: descompacte e rode `emulador-mcu abrir`. Com IA:
`claude mcp add emulador -- /caminho/emulador-mcu mcp`. Detalhes em docs/14.
