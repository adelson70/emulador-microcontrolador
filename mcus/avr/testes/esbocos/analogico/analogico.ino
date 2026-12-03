// analogRead em A0 e comparador analógico (AIN0 = D6, AIN1 = D7) com interrupção na subida.
volatile byte subidas = 0;
ISR(ANALOG_COMP_vect) { subidas++; }
void setup() {
  Serial.begin(115200);
  ACSR = _BV(ACI) | _BV(ACIE) | _BV(ACIS1) | _BV(ACIS0);
  Serial.print("a0=");
  Serial.println(analogRead(A0));
}
void loop() {
  static byte ultimo = 0;
  if (subidas != ultimo) {
    ultimo = subidas;
    Serial.print("s=");
    Serial.print(subidas);
    Serial.print(" aco=");
    Serial.println((ACSR >> ACO) & 1);
  }
}
