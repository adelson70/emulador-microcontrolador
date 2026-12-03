# f5-desempenho — ESP32 ocioso e plano do JIT x86_64

Ramo `fase/f5-desempenho`. O agente parou com o disco cheio (03/12/2026); trabalho sem commit,
integrado e validado na integração 2.

## O que foi feito

- `mcus/esp32/src/ocioso.rs`: salto do tempo ocioso no ESP32 clássico. Com os dois núcleos em
  `WAITI`, anda de uma vez até o próximo prazo dos periféricos ou `CCOMPARE`, em vez de passos
  de 512 ciclos. Só salta quando nada fora dessas fronteiras anda sozinho (detalhes no cabeçalho
  do arquivo). Testes de ouro novos em `mcus/esp32/testes/ouro.rs` (mesma saída com e sem o
  salto).
- `desempenho/src/cenarios.rs` ajustado para o cenário `esp32_ocioso`.
- `docs/desempenho/jit-x86_64.md`: plano do JIT x86_64 em etapas J0–J5 (nada de código ainda).

## O que falta

- Medir de novo o `esp32_ocioso` (era 3,35 % de um núcleo; meta < 1 %) e publicar em
  `docs/desempenho/`.
- Patch equivalente no esp32sim (depois o módulo sai).
- JIT x86_64 (J0–J5).
