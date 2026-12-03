# Precisa de validação (run-1)

## EMU-SA-04 — pasta temporária comum no Linux

- `gravar_esboco` (servidor/src/exec.rs:119-137) grava em `std::env::temp_dir()/emulador-mcu/esbocos/...`.
  No Linux é `/tmp`, comum a todos. `create_dir_all` aceita pasta criada por outro usuário e `fs::write`
  segue link simbólico no `.ino`.
- Bloqueio: não reproduzido (testes rodam no Windows, onde o temp é por usuário).
- Plano local: contêiner Linux com dois usuários; B cria a pasta 0777 e um link
  `esboco_esp.ino -> /home/A/alvo`; A compila pela interface; conferir se `/home/A/alvo` mudou.
- Correção sugerida: pasta por usuário (`$XDG_RUNTIME_DIR` ou pasta de dados do app) criada com 0700 e
  conferência de dono antes de gravar.
