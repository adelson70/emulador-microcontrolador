# Peças declarativas (JSON + SVG)

Peça sem código: um arquivo `.json` com os pinos e o comportamento e um `.svg` com o desenho,
na mesma pasta. O emulador lê a pasta com `pecas::declarativa::carregar_pasta`, valida cada
arquivo e registra as peças válidas. Depois disso elas aparecem em `pecas::info(id)` e
`pecas::criar(id)` como as nativas.

Exemplos desta pasta:

| Arquivo | Id | Comportamento |
|---|---|---|
| `led-azul.json` | `exemplo-led-azul` | `led` |
| `chave-alavanca.json` | `exemplo-chave-alavanca` | `chave` |
| `digito-grande.json` | `exemplo-digito-grande` | `display-segmentos` |

## Formato (versão 1)

```json
{
  "formato": 1,
  "id": "exemplo-led-azul",
  "nome": "LED azul de 5 mm",
  "descricao": "opcional, até 500 caracteres",
  "desenho": "led-azul.svg",
  "largura": 20,
  "altura": 40,
  "pinos": [
    { "nome": "A", "x": 7, "y": 40 },
    { "nome": "K", "x": 13, "y": 40 }
  ],
  "comportamento": { "tipo": "led", "anodo": "A", "catodo": "K", "elemento": "luz" }
}
```

| Campo | Regra |
|---|---|
| `formato` | sempre `1` |
| `id` | 1 a 40 caracteres `a-z`, `0-9`, `-`, começando por letra; não pode ser id de peça nativa |
| `nome` | 1 a 80 caracteres |
| `descricao` | opcional, até 500 caracteres |
| `desenho` | nome do `.svg` na mesma pasta, sem caminho (`a-z`, `0-9`, `-`, `_`, `.`) |
| `largura`, `altura` | tamanho do desenho nas unidades do `viewBox` (0 a 2000) |
| `pinos` | 1 a 64; `nome` de 1 a 16 caracteres (`A-Z a-z 0-9 + - _ .`), sem repetir; `x`, `y` dentro do desenho |
| `comportamento` | um dos três abaixo |

Campo desconhecido é erro (pega erro de digitação). Pinos chamados `VCC`, `VDD`, `V+`, `GND` ou
`VSS` são tratados como alimentação pela bancada.

### Comportamentos

- **`led`**: `anodo`, `catodo` (nomes de pino), `elemento` (id no SVG que acende), `cor`
  (opcional, texto). Acende com o ânodo em alto e o cátodo em baixo.
- **`chave`**: `a`, `b` (pinos do contato), `elemento` (id no SVG da posição ligada),
  `inicial` (`true`/`false`). Ganha a propriedade `ligada` (0 ou 1). Fechada, liga os dois pinos
  no circuito.
- **`display-segmentos`**: `segmentos` (objeto `a`..`g` e `dp` opcional → nome do pino),
  `comum` (pino comum), `anodo_comum` (`true`/`false`), `elementos` (objeto `a`..`g`/`dp` → id
  no SVG). Segmento acende com o pino dele e o comum em lados opostos.

A interface acende um elemento mostrando-o (por exemplo, trocando a opacidade); os ids a acender
saem de `PecaDeclarativa::elementos_acesos()`.

## O que é recusado

- JSON acima de 64 KiB ou SVG acima de 256 KiB; link simbólico; arquivo fora da pasta.
- SVG com `<script>`, atributo `on…=`, `<foreignObject>`, `<!DOCTYPE>`/`<!ENTITY>`, `<iframe>`,
  `<embed>`, `<object>`, `javascript:` ou `@import`.
- `href` ou `url()` que não seja `#id` do próprio desenho (nada de recurso externo, D18).
- Elemento citado no comportamento que não existe no SVG.
- Mais de 64 peças declarativas numa execução.

Cada problema volta numa lista (`Relatorio::erros`), por arquivo, em português.
