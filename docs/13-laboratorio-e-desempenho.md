# 13 — Laboratório com vários dispositivos e desempenho

Pedido de 03/12/2026 ([00](00-fonte-da-verdade.md), R16–R18): *"poder ter vários controladores ali,
laboratório mesmo! tipo Packet Tracer … cada um com IP diferente e estando na rede também local e
até podendo se comunicar com microcontroladores públicos e até fazer reqs públicas, ser o mais
próximo do real, ultra otimizado, rápido"*.

Este doc define **quantos** dispositivos, **como** eles se endereçam e falam com o mundo real, e
**como** isso fica rápido. A rede em si (modos, ponte, segurança) está em [12](12-rede.md); a
interface (Mapa, Simulação) em D14 e [05](05-telas-e-fluxo.md).

---

## 1. O laboratório

Um projeto é um **laboratório**: N microcontroladores (de famílias diferentes, quando houver),
dispositivos de rede virtuais e dispositivos de apoio, ligados no Mapa.

| Elemento | Exemplos |
|---|---|
| Microcontroladores | ESP32, ESP32-S3/C3/C6, depois ESP8266, Uno, Pico — cada um com sua bancada e seu firmware |
| Rede virtual | roteador (DHCP, DNS, NAT, regras de firewall), switch, ponto de acesso (SSID, senha, canal, RSSI por dispositivo), sub-redes |
| Apoio | broker MQTT, servidor HTTP/WebSocket, servidor NTP, PC virtual com navegador e terminal, celular virtual |
| Nuvens | **Internet** (saída real pelo PC) e **Rede do PC** (ponte com a LAN real) |
| Fios entre placas | UART, I2C, SPI e GPIO de uma placa para outra (ex.: ESP32 mestre + Uno escravo) |

### Ferramentas de laboratório

- **Clonar N vezes**: duplica um dispositivo com nome, MAC e IP numerados (`sensor-01…sensor-20`).
- **Gravar em lote**: o mesmo firmware (ou versões diferentes) em um grupo de dispositivos.
- **Roteiros de cenário**: arquivo de passos ("aos 10 s derruba o Wi-Fi do sensor-03; aos 20 s
  sobe a temperatura do DHT do sensor-07 para 40 °C") para repetir o experimento igual.
- **Monitor de recursos**: CPU do PC, memória e fator de tempo real **por dispositivo**.
- **Laboratório no servidor** (depois): o laboratório roda numa máquina forte (sem tela, CLI) e a
  interface conecta por rede — para aula, vários alunos no mesmo laboratório ou laboratórios
  grandes. O formato de projeto é o mesmo.

---

## 2. Cada dispositivo com seu IP

| Situação | Endereço | Quem enxerga |
|---|---|---|
| Rede virtual (padrão) | DHCP do roteador virtual: `10.0.2.x` (configurável; várias sub-redes com roteadores entre elas). IP fixo ou reserva por MAC também. | todos os dispositivos do laboratório |
| Publicada | IP do PC + **porta por dispositivo** (`192.168.0.10:8081` → sensor-01:80, `:8082` → sensor-02:80…) e nome mDNS por dispositivo (`sensor-01.local`) | a LAN inteira |
| Ponte (cabo) | **IP do roteador real para cada dispositivo**, com MAC próprio (`24:0a:c4:…` sequenciais) | a LAN inteira, nos dois sentidos |
| Ponte (Wi-Fi do PC) | MAC-NAT: um IP real por dispositivo quando o roteador aceita DHCP por *client-id* (L18); senão, o app cai para o modo Publicada e avisa | idem |

Cada cartão no Mapa mostra o IP virtual e, se houver, o IP real e as portas publicadas.

---

## 3. Falar com o mundo real

| O que | Como | Fase |
|---|---|---|
| **Requisições públicas** (APIs, HTTPS, MQTT em broker público, NTP, DNS) | modo NAT (padrão): os sockets do PC fazem a conexão real; TLS de ponta a ponta é do firmware | 1/3 |
| **ESP32 / Arduino / Raspberry Pi físicos na mesma rede** | modo Ponte: o dispositivo real vê o emulado como mais um IP; MQTT, HTTP, UDP, mDNS, broadcast funcionam nos dois sentidos | 3–4 |
| **Dispositivos na internet** (outros laboratórios, servidores, placas remotas) | NAT para saída; para entrada, publicar porta no PC/roteador ou usar o broker como ponto de encontro | 3 |
| **ESP-NOW com placas físicas** | exige injetar quadros 802.11 crus: placa Wi-Fi com **modo monitor + injeção** (Linux, adaptadores USB compatíveis). Experimental. | depois (L23) |
| **BLE com celular e placas reais** | ponte com o adaptador Bluetooth do PC ([12](12-rede.md), L20) | 4+ |
| **Fio com placa física** | UART do dispositivo emulado ligada a um adaptador USB-serial real (e, depois, I2C/SPI por adaptador USB) — hardware-in-the-loop (O10) | depois |

---

## 4. Tempo: laboratório × mundo real

Vários dispositivos precisam concordar sobre o tempo, e o mundo real não espera. Dois regimes:

| Regime | Quando | Como funciona |
|---|---|---|
| **Sincronizado** (determinístico, D13) | laboratório fechado (Isolada), testes, modo Simulação, gravação/reprodução | Relógio virtual único. Cada dispositivo roda numa thread até o fim de uma **janela** (ex.: 100 µs de tempo emulado) e espera os outros; mensagens entre dispositivos são entregues na fronteira da janela, com o carimbo de tempo certo. Se um dispositivo atrasa, todos esperam — o resultado é sempre o mesmo. Pode rodar **mais rápido que o real** quando há folga. |
| **Tempo real** | qualquer ligação com o mundo real (NAT, Publicada, Ponte, Hotspot) | O relógio virtual é preso ao relógio do PC. Cada dispositivo tenta acompanhar; quem não acompanha aparece em amarelo/vermelho no monitor com o fator ("0,7×"). A rede real nunca espera. |

O regime é escolhido automaticamente (ligou nuvem → tempo real) e pode ser forçado.

---

## 5. Desempenho: metas

Metas iniciais, a confirmar com medição na fase 1 (L2, L22). Viram **testes de desempenho no CI**
— regressão acima de 10% quebra o build.

| Medida | Meta | Observação |
|---|---|---|
| ESP32 ocioso (FreeRTOS em idle, esperando evento) | < 1% de um núcleo do PC | o esp32sim já pula o tempo ocioso (*idle skipping*) |
| ESP32 típico de IoT (sensor + Wi-Fi + MQTT a cada 1 s) | ≥ 1,0× tempo real usando < 10% de um núcleo | é o caso que dita quantos cabem |
| Laboratório de **20 ESP32 IoT** | tempo real num PC de 4 núcleos | caso "turma de aula" |
| Laboratório de **100 ESP32 IoT** | tempo real num PC de 8 núcleos ou no laboratório no servidor | caso "estresse de broker/rede" |
| ESP32 a 100% de CPU (laço sem espera) | ≥ 0,5× com interpretador; ≥ 1,0× com JIT | x86_64 depende do JIT x86_64 (O1) |
| Memória por ESP32 (sem PSRAM) | ≤ 30 MB | SRAM 520 KB + flash 4 MB (mapeada do arquivo) + cache de blocos/JIT |
| Abrir projeto e dar boot | < 1 s até o primeiro byte na serial | ROM e flash mapeadas, sem cópia |
| Interface | 60 fps com 100 dispositivos no Mapa e 200 peças na bancada | estado enviado em lote por quadro, só o que mudou |

## 6. Desempenho: como

**Emulação**

1. **Pular o ocioso.** `WAITI`/`WFI` e esperas de FreeRTOS avançam o relógio direto até o próximo
   evento (timer, interrupção, pacote) — dispositivos dormindo custam quase zero.
2. **Cache de blocos + JIT.** Interpretador de blocos sempre; JIT AArch64 (já existe no esp32sim)
   e **JIT x86_64** (a fazer, O1) para os blocos quentes.
3. **Um dispositivo por tarefa, pool de threads do tamanho dos núcleos.** Dispositivo ocioso não
   ocupa thread; o agendador distribui por carga.
4. **Janelas adaptativas** no regime sincronizado: janela longa quando ninguém conversa, curta
   quando há tráfego entre dispositivos.
5. **Periféricos por evento, não por tick.** Timers e UART calculam o próximo vencimento em vez de
   contar ciclo a ciclo (o esp32sim já segue esse modelo em boa parte).
6. **Memória compartilhada só de leitura:** ROM e código do mesmo firmware mapeados uma vez para
   todos os clones (copy-on-write).

**Rede**

7. **Caminho curto entre dispositivos virtuais:** quadros entre dispositivos do laboratório não
   passam pelo sistema operacional — fila em memória, sem cópia.
8. **NAT com E/S assíncrona** (uma thread de rede para todos), não uma thread por conexão.
9. **pcap e Simulação sob demanda:** captura e registro de eventos só quando ligados.

**Interface**

10. **Estado por diferença:** a cada quadro (~16 ms), só o que mudou (LED, pino, pacote) vai para a
    interface; dispositivos fora da tela não geram atualização visual.
11. **Mapa e bancada em canvas/WebGL** se o SVG não aguentar a meta (L12).

**Medir sempre**

12. `cargo bench` com cenários fixos (1 ocioso, 1 IoT, 1 a 100%, 20 IoT, 100 IoT) em Windows e
    Linux no CI; resultado publicado a cada release em `docs/desempenho/`.
13. Perfilamento (`perf` no Linux, ETW/WPA no Windows) documentado em `docs/desempenho/como-medir.md`.
