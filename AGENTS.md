# AGENTS.md — instruções para agentes de IA (Codex, Claude Code) e para quem contribui

## Antes de qualquer tarefa

1. Leia `docs/00-fonte-da-verdade.md` (manda sobre todo o resto) e `docs/03-decisoes-tecnicas.md`.
2. Veja em `docs/08-roteiro.md` em que fase o projeto está; não adiante fases sem pedido.
3. Em código grande (o próprio repo ou o esp32sim), consulte o grafo do **graphify**
   (`graphify query "<pergunta>"`; gere com `/graphify .` se `graphify-out/` não existir) antes
   de varrer arquivos.

## Regra de ouro: sempre bem documentado

Toda mudança que altera comportamento, formato, decisão ou escopo atualiza a doc **no mesmo
commit**:

| Mudou… | Atualize |
|---|---|
| pedido/rumo do dono do projeto | `docs/00` (com data e citação) |
| decisão técnica | `docs/03` (nova Dn com data; a antiga é riscada, não apagada) |
| tela ou fluxo | `docs/05` |
| algo que era dúvida | `docs/06` (mover para "Resolvidas" com data e resultado) |
| código de terceiros entrou | `docs/07` + cabeçalho do arquivo + `THIRD_PARTY_LICENSES` |
| fase concluída | `docs/08` (data + commit) |
| pastas, crates, traits | `docs/09` |
| dor nova de usuário ou entrega que resolve uma | `docs/10` (com link de evidência) e o código [Xn] no `docs/08` |
| algo específico de Windows ou Linux | `docs/11` |
| rede (modos, ponte, hotspot, segurança) | `docs/12` |
| vários dispositivos, tempo, desempenho (metas, benchmarks) | `docs/13` e `docs/desempenho/` |
| ferramenta MCP nova ou alterada | `docs/14` (tabela de ferramentas) + `mcp/src/ferramentas.rs` |
| microcontrolador/placa/peça nova | `mcus/<familia>/README.md` ou doc da peça |

Docs em português do Brasil, frases curtas, sem marketing.

## Licenças

O projeto é MIT OR Apache-2.0. **Nunca** copie código GPL, AGPL ou sem licença (QEMU, Velxio,
simulador do Wokwi). Código MIT/Apache de fora entra só com atribuição (ver `docs/07`).

## Código

- Comando novo = variante em `laboratorio/src/comandos.rs` + ferramenta em `mcp/src/ferramentas.rs`
  (mesmo nome) + tratamento na interface se mudar o visual. Usuário e agente usam o mesmo caminho.
- Nada de WebAssembly nem recurso externo (CDN, fonte web): tudo embutido no executável (D18).
- Verificar: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.

- Rust estável, `cargo fmt` e `cargo clippy -- -D warnings` limpos.
- Nomes do nosso domínio em português (`Microcontrolador`, `Peca`, `Circuito`); termos técnicos
  padrão em inglês (`Bus`, `Soc`, `netlist`).
- Correção no núcleo do ESP32 vai primeiro como PR para o esp32sim (D2).
- Teste de ouro para todo periférico ou peça nova (`testes/`).
- Toda funcionalidade funciona em **Windows e Linux**; diferença de plataforma fica atrás de
  módulo próprio e documentada no `docs/11`.
- **Desempenho é requisito:** mudança em caminho quente roda `cargo bench`; regressão > 10% não
  entra sem justificativa no PR.
- Builds pesados (release com LTO, Tauri) só com ok de quem está usando a máquina.

## Ferramentas

- Navegador automatizado para testar a interface: **Obscura** via CDP — nunca Chrome/Chromium
  headless.
- Antes de cada release pública: auditoria `security-audit` (perfil `quick`) e resultado em
  `docs/seguranca/`.

## Commits

Mensagem em português, no imperativo, explicando o porquê. Uma mudança lógica por commit.
