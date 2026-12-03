# Precisa de validação — run-2

## EMU-SA-11 — compilação no temporário comum (Linux)
`preparar_sketch` copiava o sketch para `temp_dir()/emulador-sketch-<pid>` e o arduino-cli montava o build
em `/tmp/arduino/sketches/<hash>`. Outro usuário poderia pré-criar a pasta e trocar fontes/objetos.
Bloqueio: precisa de duas contas no mesmo Linux e do comportamento do arduino-cli baixado.
Plano: VM descartável com usuários `dono`/`outro`; `outro` pré-cria a pasta; `dono` compila; observar dono e
modo das pastas. Correção já aplicada: cópia e `TMPDIR/TMP/TEMP` na pasta de dados do usuário. Falta:
passar essa pasta por `garantir_pasta_privada` (0700, dono).

## EMU-SA-12 — MCP Remoto sem prova do servidor
A CLI em `AddrInUse` usa `Executor::Remoto`, lê `sessao-<porta>.chave` e manda Bearer + comando a quem
ouvir em `127.0.0.1:<porta>`. Após `kill -9`/queda o arquivo fica; outro usuário que ocupe a porta recebe
os comandos do agente e devolve respostas forjadas. Bloqueio: duas contas; frequência do arquivo órfão.
Plano: teste de integração com ouvinte fictício (mecânica) e VM com dois usuários (bind e recepção).
Correção sugerida: desafio nonce + HMAC(chave, nonce) antes de mandar o comando.

Atualização (03/12/2026, depois do relatório): EMU-SA-12 corrigido em d6e1e05 (`GET /api/prova` com
HMAC-SHA256 da chave sobre desafio aleatório; MCP Remoto e `abrir` só mandam a chave se bater). Mecânica
reproduzida com um ouvinte falso: sem a conferência a chave chegou a ele (`agents/pai/artifacts/sa12-antes.txt`);
com a conferência, não (`sa12-depois.txt`). O bind por outra conta segue sem teste.
