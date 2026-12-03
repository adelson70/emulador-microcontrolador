// Exemplo MQTT do emulador-microcontrolador (MIT OR Apache-2.0).
// O ESP32 entra no Wi-Fi do laboratório, conecta no broker virtual (broker-1, porta 1883) pelo
// nome e publica um contador a cada 2 s em laboratorio/sensor/contador. Assina
// laboratorio/sensor/comando e mostra na serial o que chegar.
// Usa a biblioteca PubSubClient (Nick O'Leary, MIT): `compilar` com bibliotecas=["PubSubClient"].

#include <WiFi.h>
#include <PubSubClient.h>

const char *SSID = "laboratorio";
const char *SENHA = "";
const char *BROKER = "broker-1"; // o DNS do roteador resolve os nomes do Mapa

WiFiClient rede;
PubSubClient mqtt(rede);
unsigned long ultimo = 0;
unsigned long contador = 0;

void chegou(char *topico, byte *dados, unsigned int n) {
  Serial.print("comando: ");
  Serial.write(dados, n);
  Serial.println();
}

void conectar() {
  while (!mqtt.connected()) {
    Serial.println("conectando ao broker...");
    if (mqtt.connect("esp32-sensor")) {
      Serial.println("MQTT conectado");
      mqtt.subscribe("laboratorio/sensor/comando");
    } else {
      delay(1000);
    }
  }
}

void setup() {
  Serial.begin(115200);
  WiFi.begin(SSID, SENHA);
  while (WiFi.status() != WL_CONNECTED) delay(250);
  Serial.print("IP: ");
  Serial.println(WiFi.localIP());
  mqtt.setServer(BROKER, 1883);
  mqtt.setCallback(chegou);
}

void loop() {
  conectar();
  mqtt.loop();
  if (millis() - ultimo > 2000) {
    ultimo = millis();
    String v = String(++contador);
    mqtt.publish("laboratorio/sensor/contador", v.c_str());
    Serial.println("publicado " + v);
  }
}
