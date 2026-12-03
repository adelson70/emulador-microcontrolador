// Serial a 9600: imprime uma linha e devolve cada byte recebido somado de 1.
void setup() {
  Serial.begin(9600);
  Serial.println("Ola, AVR");
}
void loop() {
  if (Serial.available()) {
    int c = Serial.read();
    Serial.write(c + 1);
  }
}
