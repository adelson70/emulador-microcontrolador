# WebServer no ESP32 (abre no navegador do PC)

`webserver.ino` (nosso, MIT OR Apache-2.0) serve uma página na porta 80. No laboratório:
`roteador-1`, `esp32-1` (10.0.2.15) e a nuvem Internet.

1. `emulador-mcu abrir exemplos/webserver/laboratorio.json`
2. `compilar` com `pasta: "exemplos/webserver"`, `dispositivo: "esp32-1"` (baixa o arduino-cli e o
   núcleo esp32 na primeira vez). O sketch usa o SSID padrão do roteador, `laboratorio`, aberto;
   se mudar no sketch, ajuste com `rede_wifi`.
3. `executar`; `serial_esperar` com `texto: "servidor web pronto"`.
4. `rede_publicar` com `dispositivo: "esp32-1"` (porta 80). Abra a URL da resposta
   (`http://127.0.0.1:<porta>/`) no navegador, ou `curl` nela. Para outros aparelhos da rede do
   PC: `rede_configurar` com `modo: "publicada"` e `rede_publicar` com `alcance: "lan"` (o
   Windows mostra o alerta do firewall).

**Não verificado nesta fase:** o `compilar` nunca rodou de verdade neste PC (exige baixar o
arduino-cli e o núcleo, ver `docs/progresso/f2-compilar.md`), então este sketch não foi executado
no emulador. O caminho de rede (DHCP, publicação, curl) foi testado com o firmware `wifi-apsta`
e com o servidor HTTP virtual (`servidor/src/lib.rs`,
`rede_publica_servidor_do_mapa_no_pc_e_a_simulacao_segura_o_http`).
