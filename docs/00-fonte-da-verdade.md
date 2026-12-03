# 00 — Fonte da verdade

Este arquivo registra **o que foi pedido**, com data, nas palavras do dono do projeto. Quando outro
documento contradisser este, vale este. Mudança de rumo entra aqui primeiro, com data, e só depois
nos demais docs.

## Pedidos

### 03/12/2026 — origem do projeto

Pergunta inicial:

> "existe um emulador de esp32? em executavel rust? onde emula tudo esp32 colocar codigo nele, ter
> protoboard e colocar as coisas, ele ter rede e poder fazer tudo aquilo que poderia fazer num
> real? tem algum emulador free desses?"

Resposta dada: nenhum projeto gratuito junta tudo (executável Rust + protoboard visual + rede).
Os mais próximos eram Wokwi (protoboard e rede, mas fechado), Velxio (protoboard e rede, AGPL,
TypeScript + QEMU), esp32sim (Rust, MIT, rede, sem protoboard) e esp-emulator da Espressif
(rede, distribuído em binários). Detalhes em [07](07-referencias-e-licencas.md).

Pedido seguinte:

> "consegue reunir tudo desses tudo que eles oferecem e criar um open source
> emulador-microcontrolador ai vao ser varios cada um em sua pasta, mas vamos começar pelo esp32
> ou oq achas de ser um unico executavel e a partir dele ir escolhendo qual micro controlador,
> acho que é melhor neh"

> "repo sera do adelson70 deixar sempre bem documentado"

### 03/12/2026 — dores, melhorias e plataformas

> "quero que voce mapeie mais ainda documente sobre dores de quem usa e melhorias que podem ser
> feitas e nao sao feitas versao para win e linux"

Resultado: [10 — Dores e oportunidades](10-dores-e-oportunidades.md) e
[11 — Versões para Windows e Linux](11-plataformas-windows-linux.md).

### 03/12/2026 — interface estilo Packet Tracer e rede real

> "a UI oq acha de ser parecida com o packet tracer?"

Resposta: sim nos **conceitos** (vista Lógica/Física, modo Tempo real/Simulação, janela do
dispositivo com abas, dispositivos de apoio, atividades com correção), com visual próprio. Ver
D14 em [03](03-decisoes-tecnicas.md).

> "e ter isso de rede tb usar a placa do computador para virtualizar a rede e ate quem estiver na
> rede poder acessar ser bem laboratorial mas proximo da realidade total"

Resultado: [12 — Rede](12-rede.md) e D15.

### 03/12/2026 — laboratório com vários controladores, mundo real e desempenho

> "poder ter varios controladores ali laboratorio mesmo! tipo packet tracer que tem varios
> dispositivos e tudo mais e cada um com ip diferente e estando na rede tb local e ate podendo se
> comunicar com microcontroladores publicos e ate fazer reqs publicas, ser o mais proximo do real,
> ultra otimizado, rapido"

Resultado: [13 — Laboratório e desempenho](13-laboratorio-e-desempenho.md) e D16.

### 03/12/2026 — MCP com o agente ao vivo, sem WebAssembly, importar de mais serviços

> "implemente para ter mcp para integrações com as IAs ai pode fazer tudo o MCP"

> "mcp fara tudo para criar, editar, colocar, seria o agente automatizado ali mexendo e criando o
> laboratorio, precisa ser em tempo real aparece o mouse do agente ali e ele vai criando as coisas"

> "importar de mais serviços e n vai ter webassembly sera tudo local"

Resultado: código do laboratório + servidor + MCP + interface com cursor do agente
([14](14-mcp-e-agente.md)); D17, D18, D19 em [03](03-decisoes-tecnicas.md).

### 03/12/2026 — fazer tudo, com um agente por fase

> "preciso que faça tudo! um agente orquestrador e um agente para cada fase e micro fase!"

Resultado: o roteiro ([08](08-roteiro.md)) passou a ser executado de uma vez. Um agente
orquestrador divide o trabalho; cada fase e micro fase tem o seu agente, num ramo próprio
(`fase/<nome>`) e num worktree separado. Cada agente escreve o que fez, como testar e o que falta
em `docs/progresso/<fase>.md`. Um integrador junta os ramos na `main` e consolida `docs/08` e
`docs/09` a partir desses arquivos. Nenhum agente faz push, tag ou merge por conta própria.

Junto veio a orientação para a leitura de código:

> "leitura de codigo da pra usar graphify"

Resultado: os agentes consultam o grafo do **graphify** (`graphify query`, `explain`, `path`)
antes de abrir arquivos, e abrem só os trechos que o grafo aponta (já previsto no
[AGENTS.md](../AGENTS.md)).

## Requisitos que saem daí

| # | Requisito | Origem |
|---|---|---|
| R1 | Open source, repositório na conta **adelson70** do GitHub | "open source", "repo sera do adelson70" |
| R2 | Escrito em **Rust**, distribuído como executável | "em executavel rust" |
| R3 | **Um único executável**; o microcontrolador é escolhido dentro dele | "unico executavel e a partir dele ir escolhendo" |
| R4 | Vários microcontroladores, **cada um na sua pasta** do repositório | "vao ser varios cada um em sua pasta" |
| R5 | Começar pelo **ESP32** | "vamos começar pelo esp32" |
| R6 | Emular o ESP32 por inteiro: rodar o código do usuário | "emula tudo esp32 colocar codigo nele" |
| R7 | **Protoboard** virtual com componentes | "ter protoboard e colocar as coisas" |
| R8 | **Rede** funcionando | "ele ter rede" |
| R9 | Fazer o que se faria numa placa real (no limite do que um emulador consegue; ver [06](06-lacunas-e-pendencias.md)) | "poder fazer tudo aquilo que poderia fazer num real" |
| R10 | Reunir o que os emuladores existentes oferecem | "reunir tudo desses tudo que eles oferecem" |
| R11 | **Sempre bem documentado** | "deixar sempre bem documentado" |
| R12 | Versões para **Windows e Linux**, as duas de primeira classe | "versao para win e linux" |
| R14 | Interface inspirada no **Cisco Packet Tracer** (conceitos, não aparência) | "parecida com o packet tracer" |
| R15 | Rede **laboratorial e próxima da realidade**: usar a **placa de rede do PC**, dispositivos emulados acessíveis por **qualquer um na rede** | "usar a placa do computador para virtualizar a rede e ate quem estiver na rede poder acessar" |
| R16 | **Laboratório com vários microcontroladores** ao mesmo tempo, **cada um com seu IP**, inclusive na rede local | "varios controladores ali laboratorio mesmo", "cada um com ip diferente e estando na rede tb local" |
| R17 | Comunicar com **dispositivos reais** (microcontroladores físicos/públicos) e fazer **requisições públicas** | "se comunicar com microcontroladores publicos e ate fazer reqs publicas" |
| R18 | **Ultra otimizado e rápido**, o mais próximo do real | "ser o mais proximo do real, ultra otimizado, rapido" |
| R19 | **MCP** que faz tudo (criar, editar, colocar) com o **agente visível ao vivo** (cursor na tela) | "pode fazer tudo o MCP", "aparece o mouse do agente ali" |
| R20 | **Sem WebAssembly; tudo local** | "n vai ter webassembly sera tudo local" |
| R21 | **Importar de mais serviços** (não só Wokwi) | "importar de mais serviços" |
| R13 | Resolver as **dores de quem usa** os emuladores atuais e fazer as **melhorias que ninguém faz** | "dores de quem usa e melhorias que podem ser feitas e nao sao feitas" |
| R22 | **Fazer o roteiro inteiro**, com um **agente orquestrador** e **um agente por fase e micro fase** | "preciso que faça tudo! um agente orquestrador e um agente para cada fase e micro fase!" |
| R23 | **Chegar à v1.0** (03/12/2026). Instaladores **sem assinatura** (não há certificado); gerados só no CI do GitHub; núcleo ESP32 do arduino-cli e testes de rede com firmware real ficam com o dono, em outro ambiente; publicar a `v1.0.0` depois da auditoria | "preciso q implemente tudo ate chegar na v1", "Não tenho; publicar sem assinar", "deixe pendente pq vou continuar em outro ambiente", "SIM" |

## Como R3 e R4 convivem

Os dois pedidos não brigam: o repositório é um *workspace* Rust em que cada família de
microcontrolador é um crate na sua pasta (`mcus/esp32`, `mcus/avr`, …), e todos entram no mesmo
executável. Ver [03](03-decisoes-tecnicas.md#d1--um-executável-com-um-crate-por-microcontrolador).

## Como R10 é cumprido sem problema de licença

"Reunir" significa **reaproveitar código cuja licença permite** (MIT/Apache) e **reimplementar
ideias** do que tem licença incompatível ou código fechado. Não se copia código de Velxio (AGPL), SimulIDE (GPL),
QEMU (GPL) nem do simulador do Wokwi (fechado). Tabela completa em [07](07-referencias-e-licencas.md).
