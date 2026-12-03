// I2C: escreve 0x00, 0xAF no endereço 0x3C e imprime o resultado do endTransmission.
#include <Wire.h>
void setup() {
  Serial.begin(115200);
  Wire.begin();
  Wire.beginTransmission(0x3C);
  Wire.write(0x00);
  Wire.write(0xAF);
  byte r = Wire.endTransmission();
  Serial.print("r=");
  Serial.println(r);
}
void loop() {}
