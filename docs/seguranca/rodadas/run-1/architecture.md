# Arquitetura e fronteiras (run-1, quick, main 6b037e3)

- **App local** (`app/cli` → `servidor`): axum em `127.0.0.1:<porta>` (4810 padrão). Rotas `/`, JS/CSS
  embutidos, `/api/estado`, `/api/catalogo`, `POST /api/comando`, `/ws`. Controle: `origem_local`
  (Host local + Origin local quando presente). Sem segredo de sessão.
- **Comandos** (`laboratorio::Comando`, mesmo caminho para interface e MCP): incluem ler/gravar arquivo em
  caminho livre (salvar, abrir, importar, exportar), compilar (arduino-cli), carregar firmware.
- **MCP** (`mcp`): stdio; modo Local (mesmo processo) ou Remoto (`POST /api/comando` em 127.0.0.1).
- **Rede virtual** (`rede`, montada por `execucao/src/rede_lab.rs`): switch, roteador com DHCP/DNS/NAT
  (smoltcp "qualquer IP"), `10.0.N.2` = `127.0.0.1` do PC (`pc_acessivel`), publicações TCP/UDP
  (`127.0.0.1` no NAT, `0.0.0.0` no Publicada). Ponte real só com a feature `ponte` (desligada no app).
- **Firmware** (ESP32 com Wi-Fi) troca quadros com o switch: é código de terceiros rodando dentro do
  emulador.
- **Downloads** (`compilar`): curl HTTPS + SHA-256 fixado; tar extrai; arduino-cli baixa núcleos de
  índices fixos.
- **Importadores** (`importar`): zip em memória com limites, XML via roxmltree, JSON, pastas.

Principais: dono (interface + agente MCP dele) · firmware dentro do emulador · máquinas da LAN (modo
Publicada) · outros usuários do mesmo computador · sites abertos no navegador.
