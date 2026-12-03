# Progresso — f2-compilar (compilar Arduino sob demanda)

Ramo `fase/f2-compilar`. Crate novo `compilar/`; subcomando `emulador-mcu compilar` em
`app/cli/src/cmd_compilar.rs` (mudança mínima em `main.rs`: um `mod`, uma variante, um braço).

## O que foi feito

- **Download com SHA-256** (`ferramentas.rs`, `baixar.rs`): arduino-cli 1.6.0 e mklittlefs 4.1.0,
  versão e hash fixados no código por plataforma (Windows x64, Linux x64/arm64, macOS). Arquivo com
  hash errado é recusado e apagado; download interrompido não deixa arquivo.
- **Núcleo por projeto** (`nucleo.rs`): `arduino:avr@1.8.8`, `esp32:esp32@3.3.13`,
  `rp2040:rp2040@6.4.0` (versões conferidas nos índices oficiais em 03/12/2026). O projeto troca a
  versão com `--nucleo-versao` (ex.: 2.0.17). Cada núcleo+versão tem pasta isolada.
- **Compilação** (`compilacao.rs`): lê `default_fqbn` do `sketch.yaml`; copia sketch com nome de
  `.ino` diferente da pasta; devolve .hex/.bin/.elf/.map/.uf2, uso de flash/RAM e a saída; falha de
  compilação vira `Resultado` com dicas, não erro.
- **Dicas em pt-BR** (`dicas.rs`): migração do ESP32 2.x→3.x (timer, watchdog, LEDC), `#include`
  com caixa errada (também verificação prévia, que avisa mesmo no Windows), biblioteca faltando
  (com o comando `--biblioteca`), não declarado, ponto e vírgula, estouro de flash/RAM, FQBN inválido.
- **LittleFS** (`littlefs.rs`): imagem a partir de `data/` com o mklittlefs (`--littlefs[=bytes]`).
- Docs: `docs/11` ganhou a tabela de downloads.

## Como testar

Pasta de dados padrão (`%LOCALAPPDATA%\emulador-mcu`); `EMULADOR_DADOS_DIR` troca.

```
cargo test -p compilar                          # unitários + dicas (saídas gravadas, sem rede)
EMULADOR_TESTE_COMPILAR=1 cargo test -p compilar --test real   # baixa arduino-cli + AVR, compila de verdade
emulador-mcu compilar <pasta> --fqbn arduino:avr:uno
```

Saídas de compilador usadas nos testes de dicas: `compilar/testes/saidas/` (as `avr-*` foram
gravadas de execuções reais do arduino-cli no Windows; as `esp32-3x-*` e `linux-*` foram escritas à mão, ver abaixo).

## Verificado nesta máquina (Windows, 03/12/2026)

- Do zero (pasta de dados vazia): `emulador-mcu compilar` baixou o arduino-cli, instalou
  `arduino:avr@1.8.8` e compilou um Blink: `924 bytes` de flash, `.hex` gerado, em ≈ 39 s.
- `cargo test -p compilar` (13 unitários + 17 de dicas) e os 4 testes reais de AVR (Blink, erro com
  dica de biblioteca e recompilação, `.ino` com nome diferente da pasta, imagem LittleFS) passam.
- fmt e clippy `-D warnings` limpos.

## O que falta / não verificado

- **Núcleo ESP32 não foi baixado** (> 300 MB, limite da fase). `blink_esp32_gera_bin_e_elf` existe
  mas só roda com `EMULADOR_TESTE_ESP32=1`; sem a variável ele passa "pulado". Compilar de fato para
  ESP32 está **pendente**. As saídas `esp32-3x-*` de teste das dicas de migração foram escritas à mão
  a partir da doc de migração da Espressif, não de um g++ real do ESP32.
- RP2040: só a resolução do núcleo/URL do índice; nada baixado nem compilado.
- Linux: o código tem os pacotes e hashes do Linux x64/arm64, mas só foi rodado no Windows; as
  saídas `linux-*` dos testes de dicas foram escritas à mão no formato do g++ do Linux.
- Integração com a interface/MCP (comando `compilar` no laboratório) fica para o integrador.
