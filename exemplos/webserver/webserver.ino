// Exemplo WebServer do emulador-microcontrolador (MIT OR Apache-2.0).
// O ESP32 entra no Wi-Fi do roteador do laboratório, pega IP pelo DHCP e serve uma página na
// porta 80. Com `rede_publicar dispositivo=esp32-1`, a página abre no navegador do PC.
// Usa as bibliotecas WiFi e WebServer do núcleo arduino-esp32 (não vêm neste repositório).

#include <WiFi.h>
#include <WebServer.h>

const char *SSID = "laboratorio"; // o SSID do roteador (rede_wifi)
const char *SENHA = "";           // vazio = rede aberta

WebServer servidor(80);
unsigned long visitas = 0;

void pagina() {
  visitas++;
  String html = "<!doctype html><meta charset=\"utf-8\"><title>ESP32</title>";
  html += "<h1>Olá do ESP32 emulado</h1>";
  html += "<p>IP: " + WiFi.localIP().toString() + "</p>";
  html += "<p>Visitas: " + String(visitas) + "</p>";
  html += "<p>Ligado há " + String(millis() / 1000) + " s</p>";
  servidor.send(200, "text/html; charset=utf-8", html);
}

void setup() {
  Serial.begin(115200);
  WiFi.mode(WIFI_STA);
  WiFi.begin(SSID, SENHA);
  Serial.print("Conectando");
  while (WiFi.status() != WL_CONNECTED) {
    delay(250);
    Serial.print(".");
  }
  Serial.println();
  Serial.print("IP: ");
  Serial.println(WiFi.localIP());
  servidor.on("/", pagina);
  servidor.begin();
  Serial.println("servidor web pronto na porta 80");
}

void loop() {
  servidor.handleClient();
  delay(2);
}
