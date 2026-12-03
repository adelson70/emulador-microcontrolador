# 01 — Visão e objetivos

## Em uma frase

Um laboratório de eletrônica no computador: escolha o microcontrolador, monte o circuito na
protoboard, rode o firmware de verdade e veja o resultado — LED acendendo, display desenhando,
requisição HTTP saindo pela rede — sem placa, sem nuvem e sem pagar nada.

## Para quem

| Público | O que ganha |
|---|---|
| Quem está aprendendo (Arduino/ESP32) | Testa sem comprar peça e sem medo de queimar nada; recebe avisos didáticos ("LED sem resistor") |
| Quem desenvolve firmware | Itera rápido sem gravar placa; depura com breakpoints, trace de GPIO e captura de rede (pcap) |
| Times e CI | Roda o firmware em testes automatizados pela linha de comando (sem tela) |
| Professores | Distribui um projeto (`projeto.json` + código) que abre igual em qualquer máquina |

## Objetivos

1. **Fidelidade de chip.** Executar a ROM, o bootloader e o app sem patch. Se roda no emulador,
   o mesmo `.bin` roda na placa — e vice-versa, dentro dos periféricos emulados.
2. **Montagem visual.** Protoboard, placa e componentes arrastáveis, fios coloridos, como numa
   bancada.
3. **Rede utilizável.** Wi-Fi virtual com internet real; servidor web do ESP32 acessível pelo
   navegador do PC.
4. **Um programa, vários chips.** ESP32 primeiro; depois as outras variantes ESP32, AVR
   (Arduino Uno/Nano/Mega), RP2040 (Pico) e o que vier.
5. **Offline e gratuito.** Nada depende de servidor externo (fora a internet que o próprio
   firmware usar).
6. **Documentado.** Cada decisão, cada periférico e cada componente com doc.

## O que não é

- **Não é simulador de circuito analógico (SPICE).** A parte elétrica é simplificada: níveis
  lógicos, pull-up/down, divisores resistivos e corrente aproximada no LED. Filtros, transitórios
  e RF ficam de fora.
- **Não substitui o teste na placa** em coisas que dependem do físico: alcance e interferência do
  rádio, consumo real, ruído no ADC, temporização em microssegundos sob carga.
- **Não é clone de outro produto.** Formato de projeto, interface e componentes são próprios;
  importar um `diagram.json` do Wokwi é só conveniência de migração.

## Como saberemos que deu certo (v1.0)

- Um iniciante instala, abre, escolhe "ESP32 DevKit V1", monta LED + resistor + botão, cola o
  exemplo *Blink* e vê piscar em menos de 5 minutos.
- Um exemplo de servidor web no ESP32 abre no navegador do PC.
- Um exemplo MQTT publica num broker público.
- Os testes de ouro (saída serial esperada) passam no CI em Windows, Linux e macOS.
