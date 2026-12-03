// Power-down acordado pelo watchdog (interrupção a cada ~1 s). millis() não anda dormindo,
// porque o Timer0 para junto com o relógio de E/S.
#include <avr/sleep.h>
#include <avr/wdt.h>
#include <avr/interrupt.h>
volatile byte acordou = 0;
ISR(WDT_vect) { acordou++; }
void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT);
  cli();
  wdt_reset();
  WDTCSR = _BV(WDCE) | _BV(WDE);
  WDTCSR = _BV(WDIE) | _BV(WDP2) | _BV(WDP1);  // 1 s
  sei();
  set_sleep_mode(SLEEP_MODE_PWR_DOWN);
}
void loop() {
  Serial.print("t=");
  Serial.println(millis());
  Serial.flush();
  sleep_mode();
  digitalWrite(LED_BUILTIN, !digitalRead(LED_BUILTIN));
}
