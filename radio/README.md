# radio — o "ar" dos rádios virtuais

Crate sem dependências. Decide quem ouve quem entre os rádios do laboratório (LoRa, nRF24, BLE).
As peças de rádio (SX1276, nRF24L01+) ficam em `pecas::radio`.

## Modelo

- **Posição:** cada rádio tem `(x, y)` no Mapa (as coordenadas de `laboratorio::Dispositivo`).
  `metros_por_unidade` converte (padrão 0,1: dois cartões vizinhos, ~210 unidades, ficam a ~21 m).
- **Alcance:** RSSI = potência − perda de percurso. Perda = espaço livre até 1 m e expoente `n`
  depois (padrão 3, dentro de casa). Abaixo da sensibilidade do canal, o quadro não chega.
  Alcances com o padrão: LoRa SF7 a 17 dBm ≈ 4 km; nRF24 a 0 dBm e 1 Mbps ≈ 31 m.
- **Canal:** frequência + modulação. Recebe só quem escuta o mesmo canal (LoRa: SF, largura e
  palavra de sincronismo iguais; nRF24: canal e taxa) **o tempo todo** da transmissão.
- **Colisão:** outra transmissão na mesma frequência e modulação compatível (no LoRa, mesmo SF e
  largura), sobreposta no tempo e audível no receptor, derruba o quadro. `captura_db` liga o
  efeito captura (o mais forte sobrevive se tiver a margem).
- **Perda:** probabilidade global (`perda`) ou por enlace (`definir_perda_enlace`), sorteada com
  semente fixa (`semente`): a mesma semente dá as mesmas perdas.
- **Meio duplex:** quem transmite não recebe.
- **BLE:** `Ar::ble_relatos` faz uma fotografia de quem um ouvinte enxerga (anúncio e resposta à
  varredura), pela distância e pela perda. Sem intervalo de anúncio nem colisão.

## Uso

```rust
let mut ar = Ar::default();
let a = ar.adicionar("esp32-1", 180.0, 140.0);
let b = ar.adicionar("esp32-2", 390.0, 140.0);
ar.registrar(b, EventoAr::Escutar { t: 0, canal: Some(canal) });
ar.registrar(a, EventoAr::Transmitir { t: 1_000, canal, potencia_dbm: 14.0, duracao, dados });
ar.avancar(ar.proximo_evento().unwrap());
for e in ar.tirar_entregas() { /* entregar ao chip e.receptor em e.t */ }
```

Contrato: registre os eventos em ordem de tempo e chame `avancar(t)` antes de entregar algo
posterior a `t`. Eventos com hora anterior a `agora()` contam como `agora()`.

`tempo` tem o tempo no ar de cada quadro (LoRa pela fórmula do datasheet do SX1276, nRF24, BLE).

## Testes

`cargo test -p radio` — alcance, mover no Mapa, colisão, SF diferente, captura, escuta parcial,
meio duplex, perda global/por enlace/repetível, detecção de portadora, tempo no ar e a ponte
BLE com dois controladores HCI do esp32sim (`testes/ble_esp32sim.rs`).
