# Progresso — f4-importadores (importar e exportar)

*03/12/2026 — ramo `fase/f4-importadores`.*

## O que foi feito

- **Fritzing** (`importar/src/fritzing.rs`): `.fzz` (zip) e `.fz` convertem de verdade.
  `moduleIdRef` → catálogo; protoboard do Fritzing (`pin12E`, trilhas `W/X/Y/Z`) → furos e
  encaixes; fios com pontos de dobra viram um fio só; ESP32 pelos nomes de pino do `.fzp`.
- **SimulIDE** (`simulide.rs`): `.sim1`/`.simu` (só o formato). Terra e nós viram redes; o circuito
  vai para um ESP32 vazio.
- **Arduino IDE** (`arduino.rs`): pasta do sketch (`.ino` + abas) e `sketch.yaml` → placa,
  bibliotecas, código. **PlatformIO** (`platformio.rs`): `platformio.ini` (`default_envs`,
  `extends`, `${secao.chave}`) + `src/`.
- `placas.rs`: FQBN e `board` do PlatformIO → família; só o ESP32 é aceito agora (as outras
  famílias dão erro claro até as fases 6 a 8).
- **Exportar** (`exportar.rs`): `diagram.json` do Wokwi (ida e volta com o importador) e netlist
  KiCad (`.net`) com as redes pela ligação elétrica real.
- Comando `laboratorio_exportar` (`laboratorio/src/comandos.rs`), tratamento no servidor
  (`servidor/src/lib.rs`: lê sem mudar o laboratório; `caminho` grava o arquivo) e ferramentas MCP
  novas/atualizadas em `mcp/src/ferramentas.rs` (24 ferramentas).
- **Velxio**: pendente. Sem formato de projeto documentado publicamente.
- Docs: `docs/14` (importar/exportar), `docs/03` D19, `docs/10` O12.

## Como testar

```
cargo test -p importar        # 26 unitários + 8 de formatos + 5 do Wokwi
cargo test -p servidor        # inclui exportar_wokwi_e_kicad_sem_mudar_o_laboratorio
cargo clippy --workspace --all-targets -- -D warnings
```

Arquivos de teste (escritos por nós): `importar/testes/{wokwi,fritzing,simulide,arduino,platformio}/`.
MCP por stdin (porta própria): `emulador-mcu mcp --porta 4905 --sem-navegador`, mandar
`initialize`, `tools/list`, `tools/call` de `laboratorio_importar` (um `.fzz`, uma pasta
PlatformIO, uma pasta Arduino, um `.sim1`) e de `laboratorio_exportar` (`wokwi` e `kicad` com
`caminho`). Resultado de 03/12: 24 ferramentas, todas as importações ok e os dois arquivos gravados.

## O que falta / limites

- **Nenhum arquivo real** do Fritzing ou do SimulIDE foi usado (sem licença livre à mão): os ids de
  conector do núcleo do Fritzing, a polaridade das trilhas e os nomes de atributo/pino do SimulIDE
  são o que se sabe do formato. Trocar por arquivos reais quando houver.
- Código dos sketches é lido e resumido, mas **não guardado** (precisa do modelo de firmware, fase 1).
- Velxio, ESP-IDF, KiCad (importar) e EasyEDA: não feitos.
- Netlist KiCad sem símbolos de biblioteca; footprint só para LED, resistor e botão. Não foi aberto
  no KiCad real (não verificado): só a sintaxe foi conferida (parênteses balanceados e estrutura).
- Sem botão Importar/Exportar na interface (fora da minha fronteira).
- `mcp/src/lib.rs` (texto de instruções do servidor MCP) ainda cita só o Wokwi; fora da minha
  fronteira, o integrador pode atualizar.
- Aviso para quem usa a pasta `target` compartilhada: worktrees diferentes geram o mesmo hash de
  crate e se sobrescrevem. Se um teste não enxergar código novo, `touch` nos `lib.rs` e rode de
  novo (aconteceu com `servidor` e `importar`).
