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

Metas iniciais, a confirmar com medição na fase 1 (L2, L22, L24). Viram **testes de desempenho no CI**
— regressão acima de 10% quebra o build (job `desempenho` do `ci.yml`, linha de base em
[desempenho/linha-de-base.json](desempenho/linha-de-base.json)).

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

### Metas × medido (03/12/2026, release, Windows x86_64)

Primeira medição em release, no PC do dono (Ryzen 5 4600G, interpretador, sem JIT x86_64), com o
crate `desempenho`. Detalhes, máquina e ressalvas em
[desempenho/medicoes-2026-12-03.md](desempenho/medicoes-2026-12-03.md). Linux x86_64 e arm64 só
saem do CI (ver [desempenho/README.md](desempenho/README.md)).

| Medida | Meta | Medido | Situação |
|---|---|---|---|
| ESP32 ocioso | < 1% de um núcleo | 3,35% de um núcleo (29,9× o tempo real); **CI 03/12/2026 (run 47186405242): Windows x86_64 0,65%, Linux x86_64 0,63%, Linux arm64 0,43%** (154–234× o tempo real) | **atingida** com o salto longo do ocioso (`mcus/esp32/src/ocioso.rs`). Ligar a captura da UART1/2 desliga o salto no clássico (L27) |
| ESP32 "IoT" (hello em laço; sem Wi-Fi/MQTT ainda) | ≥ 1,0× com < 10% de um núcleo | 22,2× com 4,5% de um núcleo; CI: 58–84× com 1,2–1,7% | atingida (com a ressalva do cenário) |
| 20 ESP32 IoT em 4 núcleos | tempo real | 4 chips em 4 threads: 71× no total, eficiência 90% | extrapolação: 20 × 4,5% = 0,9 núcleo; **não medido com 20** |
| 100 ESP32 IoT em 8 núcleos | tempo real | 100 × 4,5% = 4,5 núcleos | extrapolação; **não medido com 100** |
| ESP32 a 100% de CPU | ≥ 0,5× (interpretador) | 1,84× (73,6 MIPS; teto, laço de 2 instruções) | atingida (e acima de 1,0× mesmo sem JIT, mas só no teto) |
| Memória por ESP32 | ≤ 30 MB | 16,4 MB por chip (9 no processo: 158,5 MB) | atingida |
| Abrir projeto e dar boot | < 1 s até o primeiro byte na serial | 12 ms (até o `Hello world!`: 100 ms) | atingida |
| Interface | 60 fps com 100 dispositivos | — | não medido (fora do crate `desempenho`) |

Operações do laboratório (sem meta ainda; viram linha de base): 1000 comandos em 1,8 ms
(1,8 µs por comando); montar 100 ESP32 com DHCP em 17 ms, com o estado público de 22 KB em 0,24 ms.

**Fechamento das lacunas ([06](06-lacunas-e-pendencias.md)):**

- **L2** (desempenho no Windows x86_64): medido em release. O interpretador chega a 1,84× no pior
  caso e 22× no hello; **não precisa de JIT x86_64 para a meta de 1,0× nos casos medidos**. Falta
  WiFiClient, que depende da pilha de rede do esp32sim.
- **L22** (custo por ESP32): ocioso 3,35% e IoT 4,5% de um núcleo; 16,4 MB. No CI de 03/12/2026
  (run 47186405242, runners do GitHub): ocioso 0,43–0,65%, IoT 1,2–1,7%, 16,2 MB (Linux x86_64),
  20,6 MB (arm64) e 16,4 MB (Windows) por chip, boot até o primeiro byte em 8,8–12 ms.
- **L24** (vários ESP32 no processo): 9 no mesmo processo funcionam, 16,4 MB marginais por chip e
  90% de eficiência em 4 threads. Compartilhar ROM/código entre clones (item 6 de "Emulação") ainda não
  foi feito: é aí que estão os 16 MB por chip.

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

12. `cargo bench -p desempenho` (ou `desempenho medir`) com cenários fixos em Windows x86_64,
    Linux x86_64 e Linux arm64 no CI; cada execução publica o JSON como artefato e **falha com
    piora > 10%** contra `docs/desempenho/linha-de-base.json`. Feito: ocioso, IoT, 100% de CPU,
    boot, memória, 4 chips em paralelo, 1000 comandos e DHCP com 100 dispositivos. Falta: 20 e
    100 IoT juntos (precisa de Wi-Fi no esp32sim). Resultado de cada medição em `docs/desempenho/`.
13. Perfilamento (`perf` no Linux, ETW/WPA no Windows) documentado em `docs/desempenho/como-medir.md`.
