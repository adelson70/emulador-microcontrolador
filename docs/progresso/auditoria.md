# Progresso — auditoria de segurança (03/12/2026)

## O que foi feito

- Auditoria `security-audit` perfil quick sobre `main` 6b037e3. Resultado e decisões em
  [docs/seguranca/auditoria-03-12-2026.md](../seguranca/auditoria-03-12-2026.md). Arquivos da rodada fora
  do repositório: `~/security-audit-skill/emulador-microcontrolador/run-1`.
- Corrigido EMU-SA-01 (alta): o firmware não alcança mais a API do emulador pelo NAT; destino `127.x`
  do dispositivo é descartado.
- Corrigido EMU-SA-03 (baixa): teto de 256 remetentes por porta UDP publicada.
- Endurecido o carregamento do Npcap (só caminhos absolutos do sistema).
- docs/12 atualizado (convenções da rede).

## Como testar

```
cargo test -p servidor --test seguranca_rede
cargo test -p servidor a_rede_do_lab_bloqueia_a_porta_da_api
cargo test -p rede --test rede loopback_do_pc_so_pelo_roteador
cargo test -p rede --test rede udp_publicado_limita_remetentes
```

Verificação completa feita: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo clippy -p rede --features ponte --all-targets -- -D warnings` e `cargo test --workspace`
(466 testes ok, 0 falhas).

## O que falta

- EMU-SA-02 (média): segredo por sessão na API e no MCP Remoto. Precisa de ok do dono porque muda CLI,
  interface, MCP e os testes com Obscura.
- EMU-SA-04: validar num Linux com dois usuários (pasta temporária comum).
- Itens adiados: bloqueio do modo Publicada em rede pública (prometido no docs/12, não achado no código);
  limites do axum; injeção de prompt indireta pela saída serial no MCP.
- Não verificado: interface no navegador (nenhuma mudança visual; Obscura não foi usado), ponte real
  (feature desligada), comportamento com firmware ESP32 real fazendo a conexão (o teste usa a estação
  virtual, que manda os mesmos quadros pelo switch).
- Para o integrador: incluir a auditoria no docs/08 e as novas funções públicas
  (`RedeLaboratorio::bloquear_porta_do_pc`, `Rede::bloquear_porta_pc`, `ConfigRede::portas_pc_bloqueadas`,
  `MAX_REMETENTES_UDP`) no docs/09 se for o caso.
