// SPI a 1 MHz, modo 0: troca dois bytes com CS em D10 e imprime o que voltou.
#include <SPI.h>
void setup() {
  Serial.begin(115200);
  pinMode(10, OUTPUT);
  digitalWrite(10, HIGH);
  SPI.begin();
  SPI.beginTransaction(SPISettings(1000000, MSBFIRST, SPI_MODE0));
  digitalWrite(10, LOW);
  byte a = SPI.transfer(0xA5);
  byte b = SPI.transfer(0x3C);
  digitalWrite(10, HIGH);
  SPI.endTransaction();
  Serial.print(a, HEX);
  Serial.print(' ');
  Serial.println(b, HEX);
}
void loop() {}
