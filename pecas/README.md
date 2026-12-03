# pecas — comportamento das peças

Crate cuja única dependência é `radio` (o "ar" dos rádios, também sem dependências; `laboratorio`
só nos testes; o JSON das peças declarativas tem leitor próprio). Cada peça reage a **eventos de pino datados
em ns** e devolve o que passa a dirigir. Não conhece o núcleo (`Microcontrolador`): o integrador
liga as peças ao circuito depois.

## Contrato (trait `Peca`)

- `ao_mudar_pino(t, pino, nivel, saidas)`: um pino da peça mudou de nível em `t`. O nível é o do
  **nó resolvido** (inclui pull-up e o que a própria peça dirige).
- `avancar(ate, saidas)` e `proximo_evento()`: temporizadores internos (resposta do DHT22, eco do
  HC-SR04, ricochete do botão, atraso do relé, reset do NeoPixel). Quem integra deve chamar
  `avancar(t)` antes de entregar um evento em `t` se `proximo_evento() <= t`.
- `definir_propriedade(t, nome, valor, saidas)`: o usuário muda temperatura, distância, botão…
  Valores fora da faixa (`InfoPropriedade`) são recusados.
- Saída: `EventoPeca::Pino { t, pino, saida }` (`Solto`/`Baixo`/`Alto`, dreno aberto) e
  `EventoPeca::Chave { t, a, b, fechada }` (contato interno: botão, relé).
- `analogico()`: resistência (LDR, NTC) ou razão (potenciômetro) para o solver do circuito.
- `estado_visual()`: o que a interface desenha (ângulo, frequência, cores, texto, bits da tela).
  Display de 7 segmentos usa `Bits` com largura 8: uma linha por dígito, da esquerda para a
  direita `a b c d e f g dp`.
- `analogico()`: também `Picofarads` (eletrodo de toque do ESP32).
- `como_any_mut()`: acesso mutável ao tipo concreto (o `como_any!()` já implementa).
- Alimentação (VCC/GND) não é modelada aqui; o circuito avisa pino solto ou sem energia.

## Barramentos

- `i2c`: `PortaI2c` (escravo, bit a bit pelas bordas de SCL/SDA, ACK/NACK, leitura, START
  repetido) e `DecodificadorI2c` (analisador passivo; `agrupar` junta em transações).
- `spi`: `PortaSpi` (escravo, modos 0 e 3) e `DecodificadorSpi` (modos 0 a 3).
- `uart`: `TransmissorUart` e `ReceptorUart` (8N1, amostra no meio do bit, erro de quadro).
- `umfio`: `EscravoUmFio` (1-Wire: reset/presença, slots, camada de ROM com busca) +
  `DispositivoUmFio` para a parte de função; `crc8` e `rom`.

## Peças declarativas

`declarativa::carregar_pasta(pasta)` lê `*.json` + `.svg` de uma pasta do usuário, valida e
registra. Depois `pecas::info(id)` e `pecas::criar(id)` acham a peça. Comportamentos: `led`,
`chave`, `display-segmentos`. Formato, regras e exemplos em `exemplos/pecas/`.

## Peças

Veja `docs/progresso/f4-pecas.md` e `docs/progresso/f4-pecas-mais.md` (pinos e propriedades)
ou rode
`cargo run -p pecas --example catalogo`.

## Rádio (`pecas::radio`)

- `Sx1276` (`sx1276`): LoRa por SPI (registradores, FIFO de 256 bytes, TX, RX contínuo e único,
  CAD sem detecção), DIO0, RSSI/SNR do pacote, RESET.
- `Nrf24` (`nrf24l01`): SPI (comandos e registradores), FIFOs de 3, 6 pipes, auto-ack com
  retransmissão (ARD/ARC), PID e duplicatas, carga dinâmica e carga no ACK, IRQ.
- Trait `PecaRadio`: `tirar_eventos_ar()` (o que o chip fez no ar) e `receber(entrega)` (o que o
  ar entregou). `BancadaRadio` junta chips e `radio::Ar` e serve de modelo de integração.

Detalhes, limites e como ligar na execução: `docs/progresso/f4-radio.md`.

## Testar sem o núcleo

`Banco` é um mini-circuito digital: redes com pull-up opcional, um "MCU" que dirige as redes e
peças ligadas por nome de pino. Contatos fechados (botão, relé, teclado, chave) juntam as redes
dos dois pinos. Os testes (`testes/`) escrevem o lado do MCU com os tempos do
datasheet (DHT22 por bit-banging, I2C a 100 kHz, SPI, WS2812 a 800 kHz…).

```
cargo test -p pecas
```

## Limites conhecidos

Sem analógico dentro das peças digitais (tensão do sinal, corrente), sem ruído nem jitter, sem
rolagem por hardware do SSD1306, sem leitura do HD44780 (busy flag), cartão SD só em modo SPI.
