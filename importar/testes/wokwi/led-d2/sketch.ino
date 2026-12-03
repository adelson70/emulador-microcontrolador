// Exemplo de teste do importador (MIT OR Apache-2.0): pisca o LED no GPIO2.
const int LED = 2;
const int BOTAO = 4;

void setup() {
  pinMode(LED, OUTPUT);
  pinMode(BOTAO, INPUT_PULLUP);
}

void loop() {
  digitalWrite(LED, digitalRead(BOTAO) == LOW ? HIGH : !digitalRead(LED));
  delay(500);
}
