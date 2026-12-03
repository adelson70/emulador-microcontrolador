# 12 — Rede: do laboratório virtual à rede real

Pedido de 03/12/2026: *"usar a placa do computador para virtualizar a rede e até quem estiver na
rede poder acessar, ser bem laboratorial mas próximo da realidade total"* ([00](00-fonte-da-verdade.md), R15).

A ideia: o mesmo projeto pode rodar **isolado** (laboratório), **saindo pela internet do PC**
(padrão) ou **dentro da rede real**, com o ESP32 emulado pegando IP do roteador da casa/escola e
sendo acessado por qualquer celular ou computador da rede — como uma placa física. No Mapa (D14),
isso é um objeto que se arrasta e liga: a **nuvem "Rede do PC"**.

## Modos de rede

| Modo | O que acontece | Quem acessa o ESP32 | Precisa de admin? | Fase |
|---|---|---|---|---|
| **1. Isolada** | Só a rede virtual do projeto (dispositivos do Mapa, broker, PCs virtuais). Sem internet. | Só os dispositivos do projeto | Não | 3 |
| **2. NAT** (padrão) | Rede virtual 10.0.2.0/24 com saída para a internet pelos sockets do PC (D8). | Dispositivos do projeto + o próprio PC via redirecionamento de porta | Não | 1/3 |
| **3. Publicada** | NAT + portas publicadas em **todas as interfaces** do PC e anúncio mDNS (`meu-esp32.local`). | **Qualquer um na LAN** via `IP-do-PC:porta` ou nome `.local` | Não (o Windows mostra o alerta do firewall uma vez) | 3 |
| **4. Ponte (bridge)** | O ESP32 aparece na rede real com **MAC e IP próprios** (DHCP do roteador), igual a uma placa física. mDNS, SSDP, broadcast UDP, descoberta do Home Assistant e app do celular funcionam sem truque. | **Toda a LAN**, nos dois sentidos | Sim (ver tabela por SO) | 3–4 |
| **5. Hotspot real** (experimental) | A placa Wi-Fi do PC vira um **ponto de acesso real** que representa o SoftAP do ESP32 emulado: o celular conecta no Wi-Fi "ESP32-Config" e abre o portal de configuração (WiFiManager) de verdade. | Celulares/PCs que entrarem nesse Wi-Fi | Sim | 5+ |

Regra de ouro: **o padrão nunca expõe nada.** Os modos 3, 4 e 5 são ligados por dispositivo, com
aviso explícito, e o painel de rede mostra sempre o que está exposto (IP, portas, MAC).

## Como o esp32sim expõe a rede (pesquisa de 03/12/2026)

Lido no clone do esp32sim (commit fixado em `mcus/esp32/Cargo.toml`, `docs/networking-plan.md`):

| Pergunta | Resposta |
|---|---|
| Wi-Fi emulado? | **Sim**, no nível 802.11: o firmware ESP-IDF sem alteração escaneia, associa (aberto ou WPA2-PSK) a um AP virtual **dentro** da máquina e conversa em quadros Ethernet II (`esp-soc/src/wifi.rs`). |
| OpenETH (OpenCores)? | **Não.** Está listado como alternativa descartada: pediria mudar o `sdkconfig` e o binário deixaria de ser o da placa. |
| SLIRP? | **Não.** O NAT é próprio, em Rust (`esp-soc/src/nat.rs`), sem libslirp. |
| Rede interna | `esp-soc/src/net.rs`: sub-rede fixa 10.0.2.0/24 (gateway .2, DNS .3, estação .15) com ARP, DHCP, ICMP, DNS e SNTP. |
| NAT | `Nat` termina o TCP no emulador e refaz a conexão por sockets do PC (`NatTransport`); UDP por socket por fluxo; `--hostfwd` publica porta do PC para o chip. Sem multicast/mDNS e sem presença real na LAN. |
| Gancho para o hospedeiro | **Modo relé** (`Soc::set_ethernet_relay`, `take_ethernet_frames`, `receive_ethernet_frame`): o chip entrega e recebe quadros Ethernet crus (14 a 1518 bytes, fila de 64). É por aqui que o crate `rede` se liga. |
| ESP-NOW | Só marco no roteiro do esp32sim (#305/#306). **Não há emissão do quadro de ação no rádio emulado ainda.** |

Decisão: o esp32sim continua dono do 802.11 (associação, WPA2, beacons) e entrega Ethernet; a
rede do laboratório (switch, DHCP, NAT, MQTT, HTTP, ESP-NOW, eventos) é nossa, no crate `rede`,
para que vários dispositivos e serviços compartilhem uma rede só. O gancho no lado do ESP32 é
`mcus/esp32/src/rede.rs` (`Esp32::rede_ligar`, `rede_quadros_enviados`, `rede_receber_quadro`).

## Estado da implementação (crate `rede`, fase f3-rede, integrada em 03/12/2026 no merge `3a3a3f0`)

Código em [`rede/`](../rede). Tudo anda por um relógio de simulação em microssegundos
(`Rede::avancar`), sem threads de rede próprias (só threads curtas para `connect` e DNS do PC).

| Peça | Módulo | Estado |
|---|---|---|
| Switch/AP virtual: aprende MAC, unicast, broadcast, porta derrubável (falha de rede) | `switch.rs` | feito, testado |
| Falha por porta: perda (%), latência e variação (jitter) no que o dispositivo manda; sorteio determinístico (xorshift, a mesma sessão perde os mesmos pacotes); pacote perdido fica no registro como "(perdido)"; vem de `rede.falha` do dispositivo no laboratório (`rede_falha`, desfaz e salva) | `rede.rs` (`Falha`), `execucao/src/rede_lab.rs` | feito, testado (03/12/2026) |
| API de quadros Ethernet por MAC (`conectar`, `enviar`, `receber`) e 802.11 de dados (`enviar_80211`, `receber_80211`) | `rede.rs`, `wifi.rs` | feito, testado |
| DHCP de verdade (Discover/Offer/Request/Ack/Nak/Release), sub-rede `10.0.N`, roteador `.2`, clientes do `.15`; reserva de IP por MAC = IP do Mapa | `dhcp.rs` | feito, testado com cliente DHCP do smoltcp |
| DNS: nomes locais (dispositivos, serviços, nome do DHCP) + encaminhado ao resolvedor do PC | `dns.rs`, `gateway.rs` | feito (só A; AAAA volta vazio) |
| NAT TCP (SYN para qualquer IP/porta vira conexão do PC) e UDP, pilha smoltcp com "qualquer IP" | `gateway.rs`, `relay.rs` | feito, testado com servidor local e 2 x 150 KB de eco |
| Modo Isolada (sem NAT, sem DNS do PC, sem publicar) | `rede.rs` | feito, testado |
| Modo Publicada: porta do PC -> dispositivo (TCP e UDP), `127.0.0.1` ou `0.0.0.0` | `gateway.rs` | feito; TCP e UDP em loopback testados; **`0.0.0.0` só por teste manual** (`--ignored`, alerta do firewall) |
| ESP-NOW entre MACs do laboratório (peer, broadcast, canal, 250 bytes, caixa de entrada) + quadro de ação 802.11 | `espnow.rs` | feito, testado |
| Broker MQTT 3.1.1 virtual (`broker-mqtt`): `+`/`#`, retidas, vontade, QoS 0/1/2 de quem publica | `mqtt.rs` | feito, testado por TCP entre duas estações |
| Servidor HTTP virtual (`servidor-http`): rotas fixas ou tratador, POST com corpo | `http.rs` | feito, testado |
| PC virtual (`Estacao`): DHCP, UDP, TCP | `estacao.rs` | feito (sem navegador: isso é da interface) |
| Registro de eventos (protocolo, origem, destino, instante, resumo), em JSON | `eventos.rs` | feito, testado |
| Modo Ponte (placa real) | `ponte.rs`, feature `ponte` | **só compila** (Windows/Npcap e Linux/AF_PACKET); não foi executado |
| Gancho no ESP32 emulado | `mcus/esp32/src/rede.rs` | feito; teste só liga o relé (sem firmware associando) |

### Convenções que a implementação fixou

- **Roteador = PC.** Como no QEMU, `10.0.N.2` dentro do laboratório é o `127.0.0.1` do PC:
  o dispositivo que abre `10.0.2.2:8080` fala com o que escuta em `localhost:8080`. Dá para
  desligar (`ConfigRede::pc_acessivel`).
  Exceções (auditoria de 03/12/2026, EMU-SA-01): a porta da API do próprio app nunca é alcançada
  (`ConfigRede::portas_pc_bloqueadas`, preenchida por `App::novo`), e um destino `127.x` vindo do
  dispositivo é descartado (o loopback do PC só pelo IP do roteador).
- **Servidores de serviço** (HTTP, MQTT) têm MAC e IP fixos (o IP do Mapa) e nome no DNS.
- **Publicar exige modo.** Isolada: nada. NAT: só `127.0.0.1`. Publicada: também `0.0.0.0`
  (`Alcance::Lan`). Sair de Publicada fecha as portas da LAN; ir para Isolada fecha todas.
- **Porta UDP publicada** guarda no máximo 256 remetentes (`MAX_REMETENTES_UDP`); remetente novo além
  disso é ignorado (EMU-SA-03).
- **Eventos** são registrados na entrada do switch (um por quadro, não um por cópia do
  broadcast), com o texto do protocolo ("DHCP Offer", "GET /", "PUBLISH sala/temp").
- **ICMP** para fora: a pilha do roteador aceita "qualquer IP", então ele deve responder ao ping
  de qualquer destino (o eco não vai à internet). Não testado.
- **Conexão NAT aceita antes de conectar:** o roteador completa o handshake com o dispositivo e
  só então conecta ao destino; se o destino não responde, o dispositivo deve receber RST depois
  (e não um erro de conexão imediato). Pelo código; não testado.

### Rede ligada à execução e modo Simulação (fase f3-simulacao, 03/12/2026)

- **`execucao::RedeLaboratorio`** (`execucao/src/rede_lab.rs`): uma `Rede` por roteador Wi-Fi do
  Mapa. Membros = dispositivos com IP na sub-rede do roteador. A rede só é refeita quando a
  lista de membros muda.
- **ESP32 com firmware**: a sessão liga o AP virtual do chip à rede (modo relé do esp32sim) com o
  SSID e a senha do roteador (padrão `laboratorio`, aberta). O MAC do Mapa vai para o eFuse. Com
  rede, o passo da sessão cai para 1 ms emulado e os quadros são trocados depois de cada passo.
- **Testado com firmware real** (`classic-wifi_apsta.bin` do esp32sim, exemplo MIT que liga ESP-IDF/Mbed TLS Apache-2.0, em
  `execucao/testes/wifi-apsta-classico/`): o ESP32 associa, faz DHCP, recebe o IP do Mapa e
  pinga o roteador 5 vezes; o PC virtual abre TCP para o ESP32 e recebe RST (o firmware não tem
  servidor). Esse firmware não tem servidor web nem cliente MQTT.
- **Publicada**: `rede_publicar` abre uma porta no PC para um dispositivo. Testado com `curl`:
  servidor HTTP virtual devolve a página; porta do ESP32 chega ao lwIP do firmware (RST).
- **Simulação**: o switch retém o quadro que passa no filtro (`rede/src/simulacao.rs`); o passo
  entrega o mais antigo e anda a rede. A camada de cima pausa as sessões. Fila de 1000 quadros;
  passou disso, o mais antigo é solto sozinho (estado `solto`).
- **Correção no roteador**: ele respondia ARP pelo IP de vizinhos da própria sub-rede (proxy
  ARP), e o SYN do PC virtual para o ESP32 ia parar no roteador. Agora só responde pelo próprio
  IP e pelos de fora (teste `roteador_nao_responde_arp_pelo_ip_de_um_vizinho`).
- Ferramentas e mensagens: ver [docs/14](14-mcp-e-agente.md#rede-e-simulação-fase-3-f3-simulacao).
- Publicações valem só para o laboratório aberto: abrir ou criar outro descarta todas (EMU-SA-05).
  Tetos contra firmware ou LAN: servidor HTTP e broker guardam as 256 requisições/publicações mais
  recentes, 1024 tópicos retidos e 64 filtros por cliente; fila de atraso de 4096 quadros, atraso e
  variação até 10 s, inclusive vindos de arquivo (EMU-SA-09/10).
- Limites: uma rede por roteador (sem rota entre roteadores); `ponte` vira NAT; SSID, senha e
  publicações só na memória; o relógio da rede é o maior tempo emulado entre os membros.

### Pendências desta área

- Ponte executada de verdade (cabo primeiro), MAC-NAT para Wi-Fi do PC, detecção de rede
  pública/802.1X, binário auxiliar com `setcap` no Linux.
- Anúncio mDNS (`meu-esp32.local`) no modo Publicada; multicast em geral.
- Perda, latência e jitter por porta (hoje só liga/desliga a porta).
- ~~Captura pcap do tráfego~~ — feita em 03/12/2026 (`rede/src/pcap.rs`, `rede_captura`, botões no
  painel de eventos): quadros Ethernet de todas as redes do laboratório, juntos em ordem de tempo,
  link-type Ethernet, instante = relógio da rede emulada; desligada por padrão e limitada a 32 MiB.
  O que passa pela ponte real só entra do lado virtual (o quadro que o roteador vê).
- ESP-NOW com firmware real: depende do esp32sim emitir o quadro de ação (o laboratório já
  liga os ESP32 na mesma rede; falta o quadro sair do chip).
- Gravar SSID, senha e portas publicadas no arquivo do laboratório (variantes de `Comando`).
- Roteamento entre roteadores do mesmo laboratório.
- IPv6.

## Modo 4 — ponte com a placa de rede do PC

### Como funciona

O emulador já produz e consome quadros Ethernet/802.11 do ESP32 (o esp32sim converte o Wi-Fi da
estação em quadros Ethernet para o NAT). Na ponte, esses quadros, com o **MAC do ESP32 emulado**,
vão direto para a placa de rede física, e os quadros da LAN endereçados a esse MAC (ou broadcast)
voltam para o emulador.

```
 ESP32 emulado ──quadros──► [ponte do emulador] ──► placa de rede do PC ──► switch/roteador da LAN
   MAC 24:0a:c4:xx            filtro por MAC          (cabo ou Wi-Fi)        DHCP dá 192.168.0.57
```

### Por sistema operacional

| | Linux | Windows |
|---|---|---|
| **Acesso a quadros crus** | `AF_PACKET` (raw socket) ou interface **TAP** + bridge do kernel | **Npcap** (o mesmo do Wireshark) em modo de injeção |
| **Privilégio** | `CAP_NET_RAW`/`CAP_NET_ADMIN` num **binário auxiliar pequeno** (`emulador-mcu-rede`, com `setcap`), nunca o app inteiro como root | Npcap instalado pelo usuário (opção "permitir sem admin" na instalação dele) |
| **Licença** | libpcap/kernel: sem restrição | **Npcap gratuito não pode ser redistribuído** sem licença OEM → o app **não embute**; detecta e guia a instalação (como o Wireshark e o GNS3 fazem) |
| **Cabo (Ethernet)** | Ponte L2 perfeita: MAC próprio, DHCP próprio | Idem |
| **Wi-Fi do PC** | Placas Wi-Fi em modo cliente **não aceitam MACs alheios** (o AP descarta). Solução: **MAC-NAT** — a ponte troca o MAC do ESP32 pelo do PC na saída e desfaz na volta (ARP/DHCP reescritos), como o Hyper-V e o VirtualBox fazem em Wi-Fi. O ESP32 ganha IP próprio do roteador, mas o roteador vê o MAC do PC. | Idem (MAC-NAT na ponte) |

### Limites honestos

- Em rede Wi-Fi com **isolamento de clientes** (comum em redes de visitantes e de empresa), outros
  aparelhos não alcançam nem o PC — e portanto nem o ESP32. O painel avisa quando detecta isso.
- Redes corporativas com **802.1X** ou limite de MAC por porta podem bloquear o segundo IP no
  mesmo cabo. Usar o modo 3 (publicada) nesses casos.
- O ESP32 ganha o IP do roteador, mas o **rádio continua virtual**: alcance, RSSI e interferência
  não vêm do ar real (RSSI é configurável na rede virtual, D8/B4).

## Modo 5 — hotspot real (experimental)

| | Linux | Windows |
|---|---|---|
| Criar AP real | `hostapd` em placa com modo AP (nl80211), ou NetworkManager | API de **Hotspot Móvel** do Windows (WinRT `NetworkOperatorTetheringManager`) |
| SSID/senha | os do `WiFi.softAP(...)` do firmware | os do firmware (a API aceita SSID/senha customizados) |
| Tráfego | interface do AP em ponte com o SoftAP emulado | roteado do adaptador do hotspot para o emulador |
| Limite | nem toda placa suporta AP junto com conexão cliente | o hotspot do Windows exige uma conexão ativa para compartilhar; canal e segurança limitados |

## Realismo extra (o que aproxima da "realidade total")

| Recurso | Como | Fase |
|---|---|---|
| **Scan mostra as redes reais** | `WiFi.scanNetworks()` devolve as redes que o PC enxerga (WlanAPI no Windows, nl80211 no Linux), com RSSI real; conectar numa delas = modo ponte | 4 |
| **Bluetooth LE real** | ponte com o adaptador BLE do PC: o app **nRF Connect** do celular enxerga o ESP32 emulado como periférico (no esp32sim há o desenho #279 e o esp-emulator já faz com adaptadores Linux) | 4+ |
| **Falhas de rede** | derrubar Wi-Fi, perda, latência, jitter, RSSI caindo — por botão ou roteiro (O4) | 3 (perda, latência, jitter e ligação caída por dispositivo feitos em 03/12/2026: `rede_falha`, painel Propriedades; com a ligação caída o `WiFi.status()` do firmware não muda na hora, porque o AP do esp32sim não desautentica; faltam RSSI e roteiro) |
| **Captura** | pcap de tudo (virtual e ponte) para o Wireshark; no modo Simulação (D14), os pacotes aparecem animados no Mapa | 3 |
| **Dispositivos de laboratório** | roteador/AP virtual (DHCP, DNS, NAT configuráveis), switch, broker MQTT, servidor HTTP, PC virtual com navegador, "nuvem Internet" e "nuvem Rede do PC" — tudo arrastável no Mapa | 3 |

## Segurança

Expor um firmware em desenvolvimento na rede é expor código possivelmente vulnerável:

- Modos 3–5 **desligados por padrão**, ligados por dispositivo, com aviso.
- **Rede pública detectada** (perfil "Pública" do Windows, Wi-Fi aberto) → modos 3–5 bloqueados,
  com explicação.
- Painel de rede sempre mostra o que está exposto; fechar o projeto desfaz tudo (rotas, regras de
  firewall, hotspot, interfaces TAP).
- O binário auxiliar com privilégio faz **só** a troca de quadros, sem interpretar nada, com
  código mínimo e auditado (security-audit antes de cada release).
