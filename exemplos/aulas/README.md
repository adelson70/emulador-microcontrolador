# Aulas de exemplo (modo aula, O8)

Cada pasta tem um **roteiro** (`roteiro.json`) e laboratórios de exemplo para testar a correção.
O crate [`sessao`](../../sessao/README.md) lê o roteiro, corrige e gera o relatório.

| Pasta | O que pede |
|---|---|
| `pisca-led-gpio2/` | LED no GPIO2 com resistor até o GND; serial imprime "Olá, aula!"; LED pisca a 1 Hz |

Arquivos de `pisca-led-gpio2/`:

- `roteiro.json`: enunciado e 5 checagens (placa, ligação LED + resistor, sem alerta elétrico,
  serial, pisca 1 Hz), com pesos.
- `montagem-certa.json`: laboratório com a montagem certa.
- `montagem-errada.json`: LED direto no GPIO2, sem resistor (erro comum).

Os testes `cargo test -p sessao --test aula` corrigem as duas montagens com um chip de teste
que pisca e escreve na serial (resposta certa: nota 100; errada: nota 10, com o motivo de cada
item).

## Formato do roteiro

```json
{
  "formato": "emulador-microcontrolador/aula",
  "versao": 1,
  "titulo": "…",
  "enunciado": "texto para o aluno",
  "placa": "esp32-devkit-v1",
  "duracao_s": 3,
  "checagens": [
    { "id": "…", "descricao": "texto do relatório", "peso": 1, "regra": "…", "...": "campos da regra" }
  ]
}
```

| `regra` | Campos | Confere |
|---|---|---|
| `dispositivo` | `tipo` | há um dispositivo desse tipo no laboratório |
| `peca` | `tipo`, `quantidade` (1) | ao menos N peças desse tipo na bancada |
| `ligacao` | `de`, `ate`, `passando_por` ([]), `polaridade` (true) | caminho em série de `de` a `ate` pelas peças de dois pinos listadas, em qualquer ordem; com `polaridade`, anodo do LED do lado de `de`. Pino sem prefixo é da placa (`GPIO2`, `GND`, `D13`) |
| `sem_avisos` | `nivel` (`erro`) | nenhum aviso elétrico desse nível ou mais grave (`erro` > `alerta` > `info`) |
| `serial_contem` | `texto`, `ate_s` | a serial mostrou o texto (até `ate_s`) |
| `pisca` | `pino` ou `peca`, `frequencia_hz`, `tolerancia` (0,1), `de_s`, `ate_s` | pino (nível) ou peça (LED `aceso`) pisca na frequência, medida pelas subidas (mínimo 3) |

`placa` escolhe o dispositivo corrigido (o primeiro desse tipo); sem ela, vale o primeiro
microcontrolador. A nota vai de 0 a 100 pelos pesos; `aprovado` só com todas as checagens ok.
