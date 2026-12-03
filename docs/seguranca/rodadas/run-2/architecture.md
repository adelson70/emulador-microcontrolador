# Arquitetura e fronteiras (run-2, quick, main daa9dfe)

Base: run-1 (6b037e3). Esta rodada foca no que entrou depois (53 commits): projeto .zip, aulas e
gravação de ensaio, importadores com placas, rádio (ESP-NOW/BLE), captura .pcap, falhas de rede,
Wi-Fi do roteador, UART1-3, app desktop Tauri e a sessão com segredo (correção do EMU-SA-02).

- **Produto**: emulador local de microcontroladores (ESP32/AVR/RP2040/ESP8266) com protoboard, rede
  virtual e MCP. Rust (workspace Cargo), interface HTML/JS embutida, app desktop Tauri 2.
- **App local** (`app/cli` -> `servidor`): axum em `127.0.0.1:<porta>`. Rotas `/`, estáticos,
  `/api/estado`, `/api/catalogo`, `POST /api/comando`, `/ws`. Controles: `origem_local` (Host/Origin
  locais) e, desde o EMU-SA-02, segredo de sessão (`servidor/src/sessao.rs`: 32 bytes, arquivo de chave em
  pasta privada do usuário, comparação em tempo constante). O agente MCP (stdio) usa o mesmo caminho.
- **Comandos** (`laboratorio::Comando` + ações do servidor): ler/gravar arquivo em caminho livre
  (salvar, abrir, importar, exportar, `rede_captura` com `caminho` .pcap, aula/gravação), compilar
  (arduino-cli), carregar firmware. Caminho livre é capacidade do dono e do agente dele.
- **Arquivos de outras pessoas** (principal de menor confiança: quem manda um projeto/aula ao aluno):
  `laboratorio.json`, projeto `.zip` (`importar/src/projeto.rs`, `zip.rs`: `codigo/<id>/<id>.ino`,
  `id_seguro`, 64 MiB), roteiro de aula `roteiro.json` (`sessao/src/aula.rs`, `servidor/src/aula.rs`),
  gravação de ensaio (`sessao/src/gravacao.rs`, `reproducao.rs`), Wokwi/Fritzing (.fzz)/SimulIDE.
  O laboratório aberto define modos de rede (isolada/nat/publicada/ponte), publicações de porta,
  código dos dispositivos (compilado localmente pelo arduino-cli) e falhas de rede.
- **Rede virtual** (`rede`, `execucao/src/rede_lab.rs`): switch, roteador (DHCP/DNS/NAT com smoltcp),
  broker MQTT, servidor HTTP, PC/celular virtuais. Firmware (código de terceiros dentro do emulador)
  troca quadros. Novos: fila de atrasados e perda por porta (`Falha`), captura em memória (32 MiB),
  Wi-Fi SSID/senha por roteador, rádio entre dispositivos (`radio/`). NAT: `10.0.N.2` = `127.0.0.1` do PC,
  com a porta da API e `127.x` bloqueados (EMU-SA-01). Modo Publicada liga portas em `0.0.0.0` (LAN).
- **Interface** (`app/ui`): renderiza nomes/ids/props do laboratório, eventos de rede (resumos vindos de
  quadros do firmware e da LAN), saída serial e UART1-3, aulas. Usa `innerHTML` em alguns pontos.
- **Desktop** (`app/desktop`): Tauri 2, CSP `default-src 'self'`, janela carrega o servidor local;
  menu com diálogos de arquivo; chave do MCP Remoto em arquivo apagado ao fechar.
- **CI/release** (`.github/workflows`): `ci.yml` (push/PR), `release.yml` (tag v* ou dispatch com
  `tag` e `publicar`), `site.yml`. Sem assinatura de código (decisão do dono).

Principais: dono (interface + agente MCP dele) · autor de arquivo de projeto/aula/gravação · firmware
dentro do emulador · máquinas da LAN (modo Publicada) · outros usuários do mesmo computador · sites
abertos no navegador · quem abre PR no GitHub.

Comparável: Wokwi/SimulIDE/Packet Tracer abrem arquivos de projeto de terceiros; Packet Tracer não
expõe portas à LAN ao abrir um arquivo.

Cobertura anterior: run-1 confirmou EMU-SA-01..04 (todos corrigidos depois: fonte mudou -> revalidar)
e rejeitou CSRF/rebinding, zip slip no .fzz (zip.rs mudou -> reavaliar), wpcap relativo, download sem
SHA-256. Núcleos de CPU, peças, solver elétrico ficaram fora (continuam fora: Rust seguro, só o dono
carrega firmware).

Companheiros: DESKTOP-MOBILE-AND-LOCAL-IPC (API local, Tauri, arquivos), CLIENT-SIDE (interface
renderiza dados de arquivo/firmware/LAN), RESOURCE-EXHAUSTION (fila de atrasados, captura, zip),
SUPPLY-CHAIN-AND-RELEASE (workflows), PROTOCOLS-RPC-AND-MESSAGING (rede virtual/LAN).
