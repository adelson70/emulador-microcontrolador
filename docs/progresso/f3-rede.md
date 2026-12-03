# Progresso — f3-rede (rede virtual dos dispositivos)

Ramo `fase/f3-rede`, 03/12/2026. Crate novo `rede/` (Fase 3, [docs/12](../12-rede.md)).
Gancho no ESP32 em `mcus/esp32/src/rede.rs`.

## O que foi feito

- **Pesquisa do esp32sim** (registrada no [docs/12](../12-rede.md)): Wi-Fi emulado em 802.11 com
  AP virtual dentro do chip, NAT próprio em Rust; sem OpenETH, sem SLIRP. O ponto de ligação é o
  modo relé (quadros Ethernet crus).
- **`rede::Rede`**: switch/AP virtual, roteador, serviços, estações, ESP-NOW e eventos, movidos
  por `avancar(instante_us)`.
- **Roteador** (`gateway.rs`): DHCP, DNS, NAT TCP/UDP com smoltcp (0BSD) em modo "qualquer IP",
  portas publicadas TCP e UDP.
- **Modos**: Isolada, NAT, Publicada (`Alcance::Lan` só nela). Ponte em feature desligada.
- **ESP-NOW** entre MACs (peer, broadcast, canal) + quadro de ação 802.11.
- **MQTT** (broker virtual) e **HTTP** (servidor virtual) sobre TCP de verdade.
- **Registro de eventos** serializável (`protocolo`, `origem`, `destino`, `instante_us`, `resumo`).
- **Estacao**: PC virtual com cliente DHCP e sockets UDP/TCP (usado nos testes e pelo Mapa).
- **Ponte** (`ponte.rs`, feature `ponte`): Npcap por `libloading` (Windows) e `AF_PACKET`
  (Linux). `PonteReal::abrir` exige `confirmado = true`.
- **Gancho no ESP32**: `Esp32::rede_ligar`, `rede_quadros_enviados`, `rede_receber_quadro`
  (arquivo novo `mcus/esp32/src/rede.rs` + `mod rede;` no `lib.rs`).

## Como testar

```
cargo test -p rede                 # 28 unidade + 20 integração (1 ignorado) + 1 doctest
cargo test -p mcu-esp32 --lib rede
cargo clippy --workspace --all-targets -- -D warnings
cargo check -p rede --features ponte                                   # Windows
cargo check -p rede --features ponte --target x86_64-unknown-linux-gnu # Linux (só compila)
cargo test -p rede --test rede -- --ignored    # abre 0.0.0.0: alerta do firewall (manual)
```

(no Windows, com `--target-dir` compartilhado e `nice`, como em `AGENTS.md`.)

Critério de pronto, teste a teste (`rede/testes/rede.rs`):

| Critério | Teste |
|---|---|
| dois dispositivos trocam UDP pelo switch | `dois_dispositivos_trocam_udp_pelo_switch` |
| DHCP entrega IP | `dhcp_entrega_ip_de_verdade`, `reserva_de_ip_do_mapa_vale_no_dhcp` |
| NAT faz HTTP GET de verdade para servidor local | `nat_faz_http_get_de_verdade_para_servidor_local` (servidor em `127.0.0.1`, via `10.0.2.2`), `nat_leva_volume_nos_dois_sentidos_com_conexoes_simultaneas` |
| Publicada encaminha porta local | `publicada_leva_porta_do_pc_ao_dispositivo`, `publica_udp_do_pc_para_o_dispositivo_e_volta` |
| ESP-NOW entre MACs | `espnow_entrega_quadro_entre_macs_e_registra`, `espnow_pelo_quadro_80211_do_radio` |
| eventos registrados | `eventos_saem_em_json_para_o_modo_simulacao` e as asserções de eventos nos outros |

Extras: Isolada não deixa sair, DNS local e encaminhado, MQTT entre dois dispositivos, HTTP
virtual, ponte com placa falsa em memória, 802.11 <-> Ethernet, porta derrubada.

## O que NÃO foi verificado

- **Ponte com placa real**: nunca executada (afeta a LAN; precisa de admin/Npcap). O código do
  Windows foi compilado (`cargo check --features ponte`); o do Linux só passou em
  `cargo check --target x86_64-unknown-linux-gnu` (instalei o alvo no rustup). Nada rodou.
- **Publicar em `0.0.0.0`** (IP da LAN): o teste existe mas está `#[ignore]` (alerta do firewall
  no PC de trabalho); não rodei. Só a regra de modo e o loopback estão verificados.
- **Firmware real no gancho do ESP32**: o teste só liga o relé nos dois chips e confere a API;
  nenhum firmware associou ao AP e trocou quadros com o `rede::Rede`.
- **Linux**: nada do crate `rede` rodou no Linux (só o `check` da feature `ponte`).
- NAT para a internet pública não foi testado de propósito (só servidor local); resolução DNS
  pelo PC só com `localhost`.
- Comportamento com muitos dispositivos (20/100) e desempenho: não medido.
- Ping para fora e RST tardio de NAT falho: descritos no docs/12 como "pelo código".

## O que falta

Ver "Pendências desta área" no [docs/12](../12-rede.md): ponte real (cabo, depois MAC-NAT do
Wi-Fi), mDNS, perda/latência por porta, pcap, ESP-NOW com firmware real, IPv6; ligar `Rede`
ao `laboratorio` (hoje o IP do Mapa entra por `reservar_ip`), à interface (Mapa/modo
Simulação consomem `retirar_eventos`) e ao MCP.

## Para o integrador

- `Cargo.toml` raiz: `rede` entra em `members`; `Cargo.lock` ganha smoltcp, managed, heapless,
  byteorder, hash32, stable_deref_trait, bitflags (e libloading/libc só com a feature).
- `docs/07` e `THIRD_PARTY_LICENSES` (fora da minha fronteira): smoltcp é dependência **0BSD**
  (sem exigência de aviso). Sugestão de linha para o docs/07: *smoltcp (0BSD, Rust) — pilha
  TCP/IP em espaço de usuário, dependência do crate `rede`*. Texto em `rede/NOTICE.txt`.
- `docs/09`: nova pasta/crate `rede/` (módulos `switch`, `gateway`, `dhcp`, `dns`, `relay`,
  `pilha`, `servico`, `estacao`, `http`, `mqtt`, `espnow`, `wifi`, `eventos`, `ponte`, `rede`).
- Troca de mensagens de erro da ponte e do gancho do ESP32 estão em português.
