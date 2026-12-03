// Watchdog em modo reset (15 ms): imprime MCUSR a cada partida e trava esperando o reset.
#include <avr/wdt.h>
void setup() {
  byte causa = MCUSR;
  MCUSR = 0;
  wdt_disable();
  Serial.begin(115200);
  Serial.print("boot ");
  Serial.println(causa, HEX);
  Serial.flush();
  wdt_enable(WDTO_15MS);
  while (true) {}
}
void loop() {}
