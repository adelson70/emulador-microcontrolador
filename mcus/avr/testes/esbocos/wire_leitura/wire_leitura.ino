// I2C: grava o registrador 0x10 do escravo 0x50 e lê 3 bytes dele.
#include <Wire.h>
void setup() {
  Serial.begin(115200);
  Wire.begin();
  Wire.beginTransmission(0x50);
  Wire.write(0x10);
  Wire.endTransmission(false);
  byte n = Wire.requestFrom(0x50, 3);
  Serial.print("n=");
  Serial.print(n);
  while (Wire.available()) {
    Serial.print(' ');
    Serial.print(Wire.read(), HEX);
  }
  Serial.println();
}
void loop() {}
