# Progresso — f3-simulacao (rede ligada à execução + modo Simulação)

Ramo `fase/f3-simulacao`, 03/12/2026. Fase 3 ([docs/12](../12-rede.md), [docs/14](../14-mcp-e-agente.md)).

## O que foi feito

- **Rede ligada à execução** (`execucao/src/rede_lab.rs`): uma `rede::Rede` por roteador Wi-Fi
  do Mapa. ESP32, broker MQTT, servidor HTTP, PC virtual e celular com IP na sub-rede entram nela.
- **ESP32 na rede**: `McuLigado` ganhou `tem_wifi`, `rede_ligar`, `rede_quadros_enviados` e
  `rede_receber_quadro` (padrão: sem Wi-Fi). O ESP32 usa o modo relé do esp32sim. O MAC do Mapa
  vai para o eFuse (`criar_mcu_com_mac`). A sessão (`Sessao::criar_com_rede`) troca quadros a cada
  1 ms emulado e religa o rádio depois de `reiniciar` e de mudança no laboratório.
- **Modo Simulação** (`rede/src/simulacao.rs`): o switch retém os quadros do filtro; o passo
  entrega o mais antigo. O servidor pausa as sessões ao ligar e volta a rodar ao desligar.
- **Publicada**: `rede_publicar` abre uma porta do PC para um dispositivo do laboratório.
- **Correção no roteador** (`rede/src/gateway.rs`): parou de responder ARP pelos vizinhos.
- **Servidor** (`servidor/src/rede_lab.rs`): ações `rede_estado`, `rede_wifi`, `rede_publicar`,
  `eventos` e `simulacao`; tarefa que anda a rede pelo relógio do PC quando nenhuma sessão troca
  quadros; mensagem `rede` no WebSocket a cada 100 ms; chave `rede` no estado.
- **MCP**: as 5 ferramentas acima (42 no total).
- **Interface**: `app/ui/simulacao.js` (botão Simulação, painel de eventos, passo, filtro,
  detalhe, portas publicadas, pacote animado no Mapa). Ganchos de uma linha em `app.js` e
  `index.html`.
- **Exemplos**: `exemplos/rede-wifi-apsta/` (firmware de teste do esp32sim), `exemplos/webserver/`
  e `exemplos/mqtt/` (sketches Arduino).
- **Firmware de teste**: `execucao/testes/wifi-apsta-classico/` (exemplo MIT do esp32sim; o binário
  liga ESP-IDF/Mbed TLS Apache-2.0; avisos em `NOTICE.txt`).

## Como testar

```
cargo test -p rede                                   # simulação + ARP do roteador
cargo test -p execucao --test rede_execucao          # 3 testes; o do ESP32 precisa da ROM
cargo test -p servidor rede_publica                  # Publicada com GET real + Simulação do HTTP
cargo test -p mcp ferramentas_de_rede_e_simulacao
```

Teste de pronto da fase: `esp32_com_firmware_real_e_pc_virtual_trocam_pacotes_e_a_simulacao_mostra`
(ESP32 com firmware real e PC virtual trocam ICMP/TCP; DHCP passo a passo na Simulação) e
`pc_virtual_e_servidor_http_do_mapa_trocam_pacotes_e_a_simulacao_segura` (GET e resposta
retidos e entregues por passo).

Manual (feito em 03/12/2026, exe em `%TEMP%`, porta 4922, laboratório `exemplos/rede-wifi-apsta`):

- `rede_publicar servidor-1` + `curl` na URL: página do servidor virtual (200, várias vezes).
- `rede_wifi esp32sim/esp32sim-pass`, `firmware_carregar` do apsta, `simulacao` com filtro DHCP:
  4 passos = Discover, Offer, Request, Ack. Depois `executar`: `PING done` na serial.
- `rede_publicar esp32-1` + `curl`: conexão chega ao firmware e volta RST (sem servidor web).
- Interface no Obscura (CDP, `connectOverCDP`): botão e painel aparecem, liga/desliga, filtro
  HTTP, `fetch` à porta publicada fica retido, **Passo** entrega GET e resposta, pacote animado
  no Mapa, sem erro no console.

## O que não foi verificado

- Os sketches `exemplos/webserver/webserver.ino` e `exemplos/mqtt/mqtt.ino` **não foram
  compilados** nem rodados. Não há firmware de teste do esp32sim com servidor web ou MQTT; o
  MQTT e o HTTP foram testados só com estações e serviços virtuais.
- ESP-NOW entre ESP32 com firmware real: não funciona ainda (o esp32sim não emite o quadro de
  ação). ESP-NOW só entre estações virtuais (testes do crate `rede`).
- NAT para a internet a partir do ESP32 com firmware real: não testado (o firmware só pinga o
  roteador).
- Alcance `lan` (`0.0.0.0`) pela interface: não testado (alerta do firewall).
- Não confirmei que o teste do ARP falha sem a correção.
- Linux nativo: só testado no Windows (exe via WSL).

## Notas para quem integra

- `laboratorio/` está fora da fronteira desta fase: as 5 ações são tratadas no servidor antes
  do `Comando`. Falta criar as variantes em `laboratorio/src/comandos.rs` (AGENTS.md), gravar
  SSID/senha e publicações no arquivo e ligar ao `desfazer`.
- `docs/07` e `THIRD_PARTY_LICENSES`: falta a linha do firmware
  `execucao/testes/wifi-apsta-classico/` (exemplo MIT do esp32sim, binário com ESP-IDF/Mbed TLS Apache-2.0; textos em `NOTICE.txt`). *Feito na integração 3.*
- `docs/09`: novos módulos `execucao/src/rede_lab.rs`, `rede/src/simulacao.rs`,
  `servidor/src/rede_lab.rs`, `app/ui/simulacao.js` e a pasta `exemplos/` com subpastas.
- `docs/08`: marcar a parte de Simulação/eventos da Fase 3.
- O alvo `target` compartilhado entre worktrees às vezes reaproveita artefato de outro ramo
  (mesmo caminho relativo do crate): se o build reclamar de método que existe, `touch` nos `.rs`.
