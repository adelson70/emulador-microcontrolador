// Captura de entrada do Timer1 em D8 (ICP1), prescaler 8: imprime o intervalo entre duas
// bordas de subida, em ticks de 0,5 us.
volatile unsigned int ant = 0, dif = 0;
volatile byte bordas = 0;
ISR(TIMER1_CAPT_vect) {
  unsigned int c = ICR1;
  dif = c - ant;
  ant = c;
  bordas++;
}
void setup() {
  Serial.begin(115200);
  pinMode(8, INPUT);
  TCCR1A = 0;
  TCCR1B = _BV(ICES1) | _BV(CS11);
  TIFR1 = _BV(ICF1);
  TIMSK1 = _BV(ICIE1);
}
void loop() {
  if (bordas >= 3) {
    noInterrupts();
    unsigned int d = dif;
    bordas = 0;
    interrupts();
    Serial.print("d=");
    Serial.println(d);
  }
}
