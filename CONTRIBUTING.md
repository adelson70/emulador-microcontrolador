# Como contribuir

Obrigado pelo interesse! O projeto está no começo (veja a fase atual em
[docs/08-roteiro.md](docs/08-roteiro.md)).

1. Leia [AGENTS.md](AGENTS.md) — as regras valem para pessoas e para agentes de IA.
2. Abra uma *issue* antes de mudanças grandes (microcontrolador novo, mudança de arquitetura).
3. Toda mudança de comportamento atualiza a documentação no mesmo PR.
4. Código de terceiros só com licença MIT/Apache e atribuição ([docs/07](docs/07-referencias-e-licencas.md)).
5. `cargo fmt`, `cargo clippy -- -D warnings` e `cargo test` limpos.

Ao enviar uma contribuição você concorda que ela seja licenciada como MIT OR Apache-2.0, sem
termos adicionais.

## Quer adicionar um microcontrolador?

Crie a pasta `mcus/<familia>/`, implemente o trait `Microcontrolador`
([docs/09](docs/09-arquitetura.md)), escreva o `README.md` da pasta com o que é emulado e os
limites, e pelo menos um teste de ouro.
