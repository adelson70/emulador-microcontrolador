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
| **Falhas de rede** | derrubar Wi-Fi, perda, latência, jitter, RSSI caindo — por botão ou roteiro (O4) | 3 |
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
