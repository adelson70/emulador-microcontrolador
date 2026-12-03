// Watchdog em modo interrupção (16 ms): conta interrupções por 1 s de millis().
#include <avr/wdt.h>
#include <avr/interrupt.h>
volatile unsigned int n = 0;
ISR(WDT_vect) { n++; }
void setup() {
  Serial.begin(115200);
  cli();
  wdt_reset();
  WDTCSR = _BV(WDCE) | _BV(WDE);
  WDTCSR = _BV(WDIE);  // interrupção a cada 16 ms
  sei();
  unsigned long t0 = millis();
  while (millis() - t0 < 1000) {}
  Serial.print("n=");
  Serial.println(n);
}
void loop() {}
