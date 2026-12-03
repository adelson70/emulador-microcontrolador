# 04 — Identidade visual

Ainda não há Figma nem logo. Este doc fixa a direção para que as primeiras telas saiam coerentes;
quando houver Figma, os links de nós, tokens e PNGs entram aqui (e os PNGs em `docs/figma/`).

## Princípios

1. **Bancada, não brinquedo.** Componentes desenhados como as peças reais (proporção, cor do
   corpo, serigrafia), para que o aluno reconheça a peça quando pegar a de verdade.
2. **Chapado.** Cores sólidas, sem degradê, brilho, bolhas ou efeito "cara de IA". Sombra só para
   indicar o que está sendo arrastado.
3. **O circuito é o protagonista.** Interface ao redor em tons neutros; cor forte só nos fios,
   LEDs e estados (rodando/pausado/erro).
4. **Tema claro e escuro** desde a primeira versão (bancada clara × bancada escura).

## Referência de organização: Packet Tracer (D14)

Segue a **organização** do Packet Tracer (Mapa × Bancada, Tempo real × Simulação, paleta embaixo,
janela do dispositivo com abas) com **visual próprio e moderno**: menos bordas, menos barras de
ferramentas, ícones próprios de traço simples. No Mapa, cada dispositivo é um cartão com a foto
estilizada da placa, o nome e o IP; links Wi-Fi tracejados, cabos contínuos; o pacote em
Simulação é um losango colorido por protocolo (MQTT, HTTP, DNS, DHCP, I2C…), não um envelope.

## Paleta inicial (provisória)

| Uso | Claro | Escuro |
|---|---|---|
| Fundo da bancada | `#F4F1EA` | `#1E1F22` |
| Protoboard | `#F7F7F2` (corpo) / `#D9D9D4` (furos) | idem |
| Trilha + (vermelha) / − (azul) | `#D0342C` / `#2B5BB8` | idem |
| Placa ESP32 DevKit | `#1C1C1C` com serigrafia `#FFFFFF` | idem |
| Destaque / ação | `#E86A17` | `#FF8A3D` |
| Rodando | `#2E9E5B` | `#3CC46F` |
| Erro / curto | `#C62828` | `#FF5A4E` |

## Fios

Cores padrão por função, aplicadas automaticamente e trocáveis: vermelho = 3V3/5V, preto =
GND, amarelo/verde/azul/laranja = sinais (rodízio). Fio com curva suave, ponta do jumper desenhada.

## Tipografia

Interface: Inter. Código e monitor serial: JetBrains Mono.

## Ícone e logo

A fazer: um chip estilizado com um pino "ligado" a uma trilha. Vetor em `assets/`, exportado com
resvg — não desenhado à mão em PNG.
