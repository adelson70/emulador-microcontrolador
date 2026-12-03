Prévia do emulador-microcontrolador.

**O que funciona:** laboratório com Mapa (ESP32, roteador, switch, broker MQTT, servidor HTTP, PC,
celular, Internet), rede com DHCP e IP por dispositivo, bancada com protoboard e 12 peças, avisos
elétricos, salvar/abrir, desfazer, o **servidor MCP** com o agente de IA montando tudo ao vivo,
importação do Wokwi (`diagram.json`) e **firmware do ESP32 rodando** com a serial no terminal
(`emulador-mcu rodar`; as ROMs da Espressif são baixadas na primeira vez e conferidas por SHA-256).

**Ainda não:** o firmware ligado às peças e à tela do laboratório.

Como usar: descompacte e rode `emulador-mcu abrir exemplos/laboratorio-iot.json`.
Com IA: `claude mcp add emulador -- /caminho/emulador-mcu mcp`. Detalhes em docs/14.
