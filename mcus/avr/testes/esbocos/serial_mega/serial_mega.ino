// Arduino Mega: uma linha em cada USART (Serial, Serial1, Serial2, Serial3).
void setup() {
  Serial.begin(115200);
  Serial1.begin(9600);
  Serial2.begin(19200);
  Serial3.begin(57600);
  Serial.println("U0");
  Serial1.println("U1");
  Serial2.println("U2");
  Serial3.println("U3");
}
void loop() {
  if (Serial1.available()) Serial1.write(Serial1.read() + 1);
}
