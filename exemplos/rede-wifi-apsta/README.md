# Rede: ESP32 com firmware real + PC virtual + servidor HTTP

Mostra a rede do laboratório ligada à execução, sem compilar nada. O firmware é o `wifi-apsta`
do esp32sim (MIT, já no repositório em `execucao/testes/wifi-apsta-classico/`, avisos em
`NOTICE.txt`): a estação dele entra na rede `esp32sim` / `esp32sim-pass`, pega IP pelo DHCP do
roteador do Mapa e pinga o gateway 5 vezes.

Dispositivos: `roteador-1`, `esp32-1` (10.0.2.15), `pc-1` (PC virtual, 10.0.2.16),
`servidor-1` (servidor HTTP virtual, 10.0.2.17) e a nuvem Internet.

## Passo a passo (agente pelo MCP, ou `POST /api/comando`)

1. `emulador-mcu abrir exemplos/rede-wifi-apsta/laboratorio.json`
2. `rede_wifi` com `ssid: "esp32sim"`, `senha: "esp32sim-pass"` (o SSID do firmware).
3. `firmware_carregar` com `dispositivo: "esp32-1"`,
   `caminho: "execucao/testes/wifi-apsta-classico"`.
4. Modo Simulação: `simulacao` com `ligar: true`, `protocolos: ["dhcp"]`. Depois
   `simulacao` com `passos: 1` várias vezes: aparecem `DHCP Discover` (esp32-1 → todos),
   `DHCP Offer` (roteador-1), `DHCP Request`, `DHCP Ack`. O PC virtual também pede IP e a
   conversa dele aparece junto. Na interface: botão **⧗ Simulação**, **⏭ passo**.
5. `simulacao` com `ligar: false` volta ao Tempo real; `executar`; `serial_esperar` com
   `texto: "PING done"`. `eventos` com `protocolos: ["icmp"]` mostra os pings.
6. `rede_publicar` com `dispositivo: "servidor-1"`: a resposta traz a URL
   (`http://127.0.0.1:<porta>/`). `curl` nela devolve a página do servidor virtual.

O teste automático equivalente é
`execucao/testes/rede_execucao.rs::esp32_com_firmware_real_e_pc_virtual_trocam_pacotes_e_a_simulacao_mostra`
(precisa da ROM do ESP32; sem ela, avisa e pula).
