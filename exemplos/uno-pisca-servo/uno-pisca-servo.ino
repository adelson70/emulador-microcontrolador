// Arduino Uno: pisca o LED do D13 e varre um servo no D9.
// O pulso do servo é feito à mão, sem biblioteca. Licença: MIT OR Apache-2.0.
const int LED = 13;
const int SERVO = 9;
int passo = 0;

void pulso(int us) {
  digitalWrite(SERVO, HIGH);
  delayMicroseconds(us);
  digitalWrite(SERVO, LOW);
}

void setup() {
  Serial.begin(9600);
  pinMode(LED, OUTPUT);
  pinMode(SERVO, OUTPUT);
  Serial.println("Ola do Uno!");
}

void loop() {
  int us = 1000 + (passo % 11) * 100;  // 1000 a 2000 us = 0 a 180 graus
  for (int i = 0; i < 10; i++) {
    pulso(us);
    delay(18);
  }
  digitalWrite(LED, passo % 2);
  Serial.print("angulo:");
  Serial.println((us - 1000) * 0.18);
  passo++;
}
