# sessao — gravar/reproduzir sessão (O5) e modo aula (O8)

Crate sem E/S de rede e sem threads. Usa `laboratorio` (comandos e netlist) e `execucao`
(`Bancada`, chips).

## Ensaio e gravação

`Ensaio` junta o laboratório e os chips num **relógio emulado único** (D13). Cada comando
(`{"acao": ...}`, o mesmo JSON da interface e do MCP) entra num instante emulado exato. Pinos
com fio, peças (campos visíveis: `aceso`, `angulo`, `texto`…) e serial são observados numa grade
fixa (`passo_ns`, padrão 1 ms). Tudo vira uma `Gravacao`:

```json
{
  "formato": "emulador-microcontrolador/sessao", "versao": 1, "nome": "…",
  "passo_ns": 1000000,
  "laboratorio_inicial": { … },
  "observar": [ { "dispositivo": "esp32-1", "pino": "GPIO2" } ],
  "entradas": [ { "t_ns": 0, "comando": { "acao": "fio_ligar", … } } ],
  "eventos": [ { "tipo": "pino|peca|serial|resposta|parou", "t_ns": …, … } ],
  "fim_ns": 2600000000,
  "laboratorio_final": { … },
  "estado_final": { "t_ns": …, "laboratorio": …, "bancadas": { … }, "serial": { … } }
}
```

Comandos aceitos no ensaio: todos os do laboratório (com `desfazer`) e os de execução
(`firmware_carregar`, `executar` com `por_segundos`, `pausar`, `reiniciar`, `serial_ler`,
`serial_escrever`, `serial_esperar` em tempo emulado, `pino_ler`, `pino_definir`,
`peca_ajustar`, `tela_capturar`, `execucao_estado`). Recusados (gravados como resposta de erro):
`compilar` e os que mexem em arquivo (`laboratorio_salvar/abrir/importar/exportar`).

O chip vem de uma `Fabrica`: `FabricaArquivos` lê o firmware do comando (`caminho` ou `base64`,
como o servidor); nos testes, uma closure entrega um chip de teste.

`reproduzir(&gravacao, fabrica)` reaplica as entradas nos mesmos instantes, anda até `fim_ns` e
compara eventos (na ordem) e estado final (números com tolerância de 1e-9 relativa, por causa da
volta pelo JSON). `Reproducao::igual()` e `divergencia` (primeiro evento diferente).

## Modo aula

`Roteiro` (JSON, formato em [exemplos/aulas](../exemplos/aulas/README.md)) → `corrigir(roteiro,
lab, eventos)`, `corrigir_gravacao(roteiro, gravacao)` ou `corrigir_executando(roteiro, lab,
fabrica, firmware)` (roda `duracao_s` emulados e devolve relatório + gravação). `Relatorio`:
`aprovado`, `nota` 0–100, `itens` com `detalhe` em pt-BR, `avisos` (firmware recusado, chip
parou) e `texto()`.

## Testes

```
cargo test -p sessao
```

- `gravar_reproduzir`: sessão com montagem por comandos, firmware, serial, botão e comando
  recusado; salva, abre e reproduz igual; entrada trocada e firmware diferente divergem;
  firmware AVR de verdade (pisca D13 do Uno) grava e reproduz igual.
- `aula`: roteiro de exemplo com resposta certa (nota 100), errada (nota 10), parcial (80),
  só montagem, LED invertido e no pino errado, roteiro inválido.
