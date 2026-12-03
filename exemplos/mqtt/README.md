# MQTT: ESP32 publica no broker virtual

`mqtt.ino` (nosso, MIT OR Apache-2.0) usa a biblioteca PubSubClient (MIT). No laboratório:
`roteador-1`, `esp32-1` (10.0.2.15), `broker-1` (broker MQTT virtual, 10.0.2.16, porta 1883) e
`pc-1` (PC virtual).

1. `emulador-mcu abrir exemplos/mqtt/laboratorio.json`
2. `compilar` com `pasta: "exemplos/mqtt"`, `dispositivo: "esp32-1"`,
   `bibliotecas: ["PubSubClient"]`.
3. `executar`; `serial_esperar` com `texto: "MQTT conectado"`.
4. `eventos` com `protocolos: ["mqtt"]`: `CONNECT`, `SUBSCRIBE`, `PUBLISH laboratorio/sensor/contador`.
5. Passo a passo: `simulacao` com `ligar: true`, `protocolos: ["mqtt"]`, e `passos: 1`; cada
   `PUBLISH` para no switch até o passo, e o ◆ anda do esp32-1 ao broker-1 no Mapa.

**Não verificado nesta fase:** o sketch não foi compilado nem executado (o `compilar` não rodou de
verdade neste PC). O broker virtual e o MQTT entre dois clientes estão testados no crate `rede`
(`mqtt_virtual_leva_publicacao_de_um_dispositivo_a_outro`); a parte do ESP32 real na rede, com
DHCP e ICMP, está testada com o firmware `wifi-apsta`.
