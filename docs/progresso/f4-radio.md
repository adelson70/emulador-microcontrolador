# f4-radio — Rádio: LoRa, nRF24 e BLE

Ramo `fase/f4-radio`. Crate novo `radio/` (membro do workspace) e módulo `pecas::radio`.

## O que foi feito

- **Crate `radio`** (sem dependências): o "ar" compartilhado.
  - `Ar`: rádios com posição no Mapa, quem escuta qual canal (com histórico), transmissões.
    No fim de cada quadro decide, para cada rádio que escutou o canal do começo ao fim: alcance
    (RSSI = potência − perda de percurso log-distância; abaixo da sensibilidade não chega),
    colisão (outra transmissão compatível, sobreposta e audível; efeito captura opcional),
    perda sorteada (global ou por enlace, semente fixa = repetível), meio duplex.
  - `ConfigAr`: `metros_por_unidade` (0,1), `expoente_perda` (3), `perda` (0), `semente`,
    `captura_db` (desligado).
  - `Canal`/`Modulacao`: LoRa (frequência, SF, largura, palavra de sincronismo), GFSK do nRF24
    (canal, taxa), BLE 1M; sensibilidades dos datasheets; regra de interferência.
  - `tempo`: tempo no ar LoRa (fórmula do SX1276), nRF24 (ESB) e BLE.
  - `Estatistica`, `Descarte` (motivo: fora de alcance, colisão, perda) e
    `sinal_no_canal` (detecção de portadora) para a interface.
  - `ble`: `Ar::ble_relatos` (quem um ouvinte BLE enxerga, por distância e perda) e
    `endereco_virtual`.
- **Peças** (`pecas::radio`, no catálogo de `pecas::tipos()`):
  - `Sx1276` (`sx1276`; pinos `VCC GND NSS SCK MOSI MISO RESET DIO0`).
  - `Nrf24` (`nrf24l01`; pinos `GND VCC CE CSN SCK MOSI MISO IRQ`, a ordem do módulo comum).
  - Trait `PecaRadio` (`tirar_eventos_ar`, `receber`) e `BancadaRadio` (integrador mínimo:
    vários chips, um "MCU" direto nos pinos e o `Ar`).
  - Escravo SPI próprio (`EscravoSpi`): o `spi::PortaSpi` existente começa cada transação com
    0xFF e não sabe a hora; o nRF24 precisa devolver o STATUS no byte de comando. Não mexi em
    `spi.rs` (fora da fronteira); o integrador pode unificar.
- **L5 respondida** (`docs/06`, Resolvidas): o esp32sim emula o controlador BLE no nível HCI,
  sem RF; anúncio/varredura entre dispositivos é viável sem mudar o esp32sim. Prova em
  `radio/testes/ble_esp32sim.rs`: dois `Controller` do esp32sim, embrulhados (`Observado`), o
  primeiro anuncia por HCI, o segundo varre e recebe "LE Advertising Report" com os dados, a
  resposta à varredura e o RSSI pela distância; longe demais ou anúncio desligado, some.

## Como testar

```
cargo test -p radio     # ar, tempo no ar e a ponte BLE com o esp32sim
cargo test -p pecas     # inclui testes/radio.rs (nRF24 e LoRa no mesmo ar)
```

Testes de `pecas/testes/radio.rs` (o "MCU" fala SPI como as bibliotecas RF24 e LoRa):

- dois nRF24 a 10 m trocam pacote com ACK (TX_DS, RX_DR no pipe 1, IRQ, FIFOs);
- ACK com carga e carga dinâmica (R_RX_PL_WID, W_ACK_PAYLOAD);
- fora de alcance (500 m): 1 + 3 tentativas, MAX_RT, PLOS_CNT/ARC_CNT; aproxima no Mapa e vai;
- com 30 % de perda: 20 pacotes chegam uma vez cada, em ordem, com retransmissões;
- canais diferentes não se ouvem; sem auto-ack, um só quadro no ar;
- dois LoRa a 1 km trocam pacote nos dois sentidos (TxDone/RxDone no DIO0 na hora exata de
  36,096 ms, RSSI −105 dBm, SNR, volta para standby / segue em RX);
- LoRa fora de alcance (10 km) e com SF diferente; colisão entre dois emissores; perda 100 % e
  0 %; RX único expirando (RxTimeout).

## Estado da verificação (honesto)

- `cargo test -p radio`: **16 testes passaram** (o de tempo do nRF24 a 2 Mbps tinha a conta
  errada no teste — 337 bits, não 345 — e foi corrigido; não rodei de novo depois disso).
- `cargo build -p pecas` compilou sem erro nem aviso.
- `pecas/testes/radio.rs` **não chegou a rodar**: o disco C: encheu (0 a 300 MB livres, limite
  da fase é 6 GB) no meio da compilação dos testes, com outros agentes usando a mesma pasta
  `target`. Parei a compilação como mandam as regras. Corrigi o único erro que o compilador
  mostrou (empréstimo duplo em `iniciar`). Ver "Pendente" abaixo.
- `cargo fmt --all` rodou (não usa a pasta `target`). `clippy -D warnings` e
  `cargo test --workspace` não rodaram: esperei ~25 min e o disco seguiu entre 0 e 300 MB.
- Sem compilar, revisei os testes à mão e achei três erros, já corrigidos: o SX1276 recusava
  entrar em LoRa com a escrita 0x80 feita a partir do standby FSK (a biblioteca LoRa faz isso),
  o helper de teste datava o TX antes do SPI, e o pacote padrão da biblioteca não tem CRC
  (36,096 ms, não 41,216). Pode haver outros que só o compilador e os testes mostram.

## Para o integrador (Onda B)

### Rádios LoRa/nRF24 na execução

1. Um `radio::Ar` por laboratório (ou um por Mapa), configurado pela interface/MCP
   (`ConfigAr`). Cada dispositivo com rádio entra com `ar.adicionar(id, x, y)` e `ar.mover` ao
   arrastar no Mapa.
2. A peça (`Box<dyn Peca>`) precisa dar acesso ao lado de rádio. Proposta: adicionar ao trait
   `Peca` `fn radio(&mut self) -> Option<&mut dyn PecaRadio> { None }` e implementar nos dois
   chips (hoje os testes usam o tipo concreto na `BancadaRadio`).
3. Laço (igual ao de `BancadaRadio::rodar_ate`): alvo = mais cedo entre
   `ar.proximo_evento()`, os `proximo_evento()` das peças e o próximo evento do núcleo;
   avança peças; `tirar_eventos_ar()` → `ar.registrar(id, e)`; `ar.avancar(alvo)`;
   `tirar_entregas()` → `receber(&e)` no chip `e.receptor` (antes, `avancar(e.t)` nele).
4. Vários ESP32 em threads: o `Ar` não é compartilhado entre threads; sincronize por janela de
   tempo (o mesmo esquema do `StationLink`/ESP-NOW) ou rode o ar na thread do agendador.
5. Interface: `ar.estatistica()`, `ar.tirar_descartes()` (motivo por quadro) e
   `Entrega::rssi_dbm` dão o que desenhar no Mapa (alcance, pacote no ar, perdido/colidido).

### BLE entre ESP32 emulados

O código de `radio/testes/ble_esp32sim.rs` é a ponte; vai para `mcus/esp32`:

1. Ao criar o chip com BLE, trocar a sessão: `bus.ble.session = Session::new(Box::new(
   Observado { dentro: Controller::new(link.clone()), link: link.clone(), estado }), link)`
   (os campos `ble` e `session` são públicos no esp32sim; `enable_ble(elf)` continua igual).
2. A cada mudança (anúncio, varredura, posição no Mapa) ou a cada ~100 ms de tempo emulado:
   montar os `AnuncioBle` de quem anuncia e, para quem varre, `ar.ble_relatos(...)` →
   `Nearby { addr, addr_type: 1, rssi, adv, scan_response }` → `session.set_nearby(lista)`.
3. Endereço: o esp32sim dá o mesmo endereço público a todo convidado (`02:53:49:00:00:01`);
   use `endereco_virtual(id)` nos relatos para cada vizinho ter o seu.

## O que falta

- **Rodar** `pecas/testes/radio.rs`, `cargo fmt --all`, `cargo clippy --workspace --all-targets
  -- -D warnings` e `cargo test --workspace` (bloqueado por falta de disco).
- Ligar na execução, na interface (alcance no Mapa, pacotes no Modo Simulação) e no MCP
  (configurar o ar, perda por enlace): Onda B.
- Peças de rádio no catálogo do `laboratorio` (`sx1276`, `nrf24l01`) e desenho na bancada.
- BLE: conexão GATT entre dois ESP32 emulados (ponte de ACL `LinkEvent::Data` ↔
  `LinkAction::Data` e conexão entre dois controladores; hoje o relato é "não conectável");
  intervalo de anúncio e colisão de anúncios; ponte com o adaptador do PC (L20).
- SX1276: modo FSK/OOK, DIO1–5, CAD com detecção real (`Ar::sinal_no_canal` já existe),
  salto de frequência, erro de CRC.
- nRF24: REUSE_TX_PL, onda contínua, limite de 4 ms em TX, RPD pela portadora (hoje só pelo
  último quadro recebido).
- Sem `cargo bench` do ar (com muitos rádios `resolver` é O(rádios × transmissões no ar)).
- Nada conferido com hardware real: tempos e registradores vêm dos datasheets.
