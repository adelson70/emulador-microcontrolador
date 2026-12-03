Primeira versão estável do emulador-microcontrolador. Detalhes e o que ainda falta: README e
docs/08-roteiro.md.

**O que tem:**
- **Laboratório estilo Packet Tracer:** Mapa com ESP32 (DevKit V1, S3, C3, C6), Arduino Uno e Mega,
  Raspberry Pi Pico, roteador, switch, broker MQTT, servidor HTTP, PC, celular e Internet; rede
  virtual com DHCP, NAT, porta Publicada, perda/latência/jitter por dispositivo e captura `.pcap`;
  modo Simulação passo a passo.
- **Firmware na bancada:** o mesmo `.bin`/`.hex`/`.uf2` da placa; UART0–3, LED RGB das DevKits,
  servo, botão, potenciômetro e mais; avisos elétricos antes de queimar.
- **Interface:** Serial, Plotter, Lógica, editor com Compilar (arduino-cli baixado sob demanda), tema
  escuro, exportar SVG/PNG e lista de materiais; modo aula com correção automática; gravar e
  reproduzir sessão.
- **Importar e exportar:** Wokwi, Fritzing, SimulIDE, Arduino IDE, PlatformIO e projeto `.zip`;
  exporta `diagram.json` do Wokwi e netlist KiCad.
- **Agente de IA (MCP):** monta, compila, executa e lê a serial ao vivo, com o cursor dele na tela.
- **App desktop:** Windows `.msi` e `-setup.exe`; Linux AppImage, `.deb` e `.rpm`.
- **Segurança:** chave por sessão na API local; duas auditorias (docs/seguranca) com os achados
  corrigidos.

**Aviso:** os instaladores **não têm assinatura digital** (ainda sem certificado). No Windows, o
SmartScreen pede "Mais informações → Executar assim mesmo".

**Ainda não:** ponte com a placa de rede real verificada em hardware; exemplos de servidor web e
MQTT com firmware real; I2C/SPI de hardware nos pinos; ESP-NOW/BLE com firmware real; ESP8266
completo; Pico W; JIT.

Como usar: descompacte e rode `emulador-mcu abrir`, ou instale o app desktop. Com IA:
`claude mcp add emulador -- /caminho/emulador-mcu mcp`. Detalhes em docs/14.
