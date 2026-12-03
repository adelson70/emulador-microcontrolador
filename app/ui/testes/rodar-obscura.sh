#!/usr/bin/env bash
# Sobe o app (cópia do executável) e o Obscura no Windows, roda obscura-execucao.mjs e encerra só
# os processos que iniciou (pelo PID). Uso, a partir do WSL:
#
#   app/ui/testes/rodar-obscura.sh <emulador-mcu.exe> <pasta de saída> [porta app] [porta CDP]
#
# Variáveis: OBSCURA (obscura.exe), PLAYWRIGHT (pasta do playwright-core), NODE (node.exe).
set -euo pipefail
EXE=${1:?caminho do emulador-mcu.exe}
SAIDA=${2:?pasta de saída}
PORTA=${3:-4921}
CDP=${4:-5921}
RAIZ=$(cd "$(dirname "$0")/../../.." && pwd)
OBSCURA=${OBSCURA:-/mnt/c/Users/adelson.bittencourt/AppData/Local/obscura/obscura.exe}
PLAYWRIGHT=${PLAYWRIGHT:-/mnt/c/Users/adelson.bittencourt/AppData/Local/npm-cache/_npx/361ceb562f3b3235/node_modules/playwright-core}
NODE=${NODE:-"/mnt/c/Program Files/nodejs/node.exe"}
PS=/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe

TMPWIN=$("$PS" -NoProfile -Command '[System.IO.Path]::GetTempPath()' | tr -d '\r')
COPIA="${TMPWIN}emu-f2-ui-execucao.exe"
cp "$EXE" "$(wslpath -u "$COPIA")"

inicia() { # exe, argumentos → PID do Windows
  "$PS" -NoProfile -Command "\$p = Start-Process -FilePath '$1' -ArgumentList '$2' -WindowStyle Hidden -PassThru; \$p.Id" | tr -d '\r'
}
PID_APP=$(inicia "$COPIA" "abrir --porta $PORTA --sem-navegador")
PID_OBS=$(inicia "$(wslpath -w "$OBSCURA")" "serve -p $CDP --allow-private-network")
echo "app PID $PID_APP, obscura PID $PID_OBS"
encerra() {
  "$PS" -NoProfile -Command "Stop-Process -Id $PID_APP -Force -ErrorAction SilentlyContinue; Stop-Process -Id $PID_OBS -Force -ErrorAction SilentlyContinue" || true
  sleep 1
  rm -f "$(wslpath -u "$COPIA")"
}
trap encerra EXIT
for _ in $(seq 1 50); do
  curl -s -o /dev/null "http://127.0.0.1:$PORTA/" 2>/dev/null && break
  /mnt/c/Windows/System32/curl.exe -s -o NUL "http://127.0.0.1:$PORTA/" 2>/dev/null && break
  sleep 0.3
done
"$NODE" "$(wslpath -w "$RAIZ/app/ui/testes/obscura-execucao.mjs")" "$(wslpath -w "$PLAYWRIGHT")" "$PORTA" "$CDP" \
  "$(wslpath -w "$SAIDA")" "$(wslpath -w "$RAIZ/mcus/esp32/testes/hello-classico")"
