#!/usr/bin/env bash
# Controls test, run as root on the (x86) build runner: a virtual gamepad made with uinput presses
# buttons; the Cartridge Shelf backend must report them at /padstate (what app/console-pad.js reads).
#   sudo ./rg40xxv/test-pad.sh native/target/release/cartridge-shelf
set -euo pipefail
BIN="$(realpath "$1")"
modprobe uinput || true
python3 - <<'EOF' &
import time
from evdev import UInput, AbsInfo, ecodes as e
ui = UInput({e.EV_KEY: [e.BTN_SOUTH, e.BTN_EAST, e.BTN_NORTH, e.BTN_WEST, e.BTN_START, e.BTN_SELECT, e.BTN_TL, e.BTN_TR],
             e.EV_ABS: [(e.ABS_X, AbsInfo(0, -1800, 1800, 0, 0, 0)), (e.ABS_HAT0X, AbsInfo(0, -1, 1, 0, 0, 0))]},
            name='virtual handheld pad')
time.sleep(6)                                   # the backend looks for new devices every 2 s
for code, val in [(e.BTN_EAST, 1)]:
    ui.write(e.EV_KEY, code, val); ui.syn()
time.sleep(1.5)
ui.write(e.EV_ABS, e.ABS_HAT0X, 1); ui.write(e.EV_ABS, e.ABS_X, -1800); ui.syn()
time.sleep(1.5)
ui.write(e.EV_KEY, e.BTN_EAST, 0); ui.write(e.EV_ABS, e.ABS_HAT0X, 0); ui.syn()
time.sleep(3)
ui.close()
EOF
PADPID=$!
cd "$(dirname "$BIN")"
"$BIN" > /tmp/shelf-pad.log 2>&1 &
SHELF=$!
trap 'kill $SHELF $PADPID 2>/dev/null || true' EXIT
for i in $(seq 1 50); do curl -s -o /dev/null http://127.0.0.1:47900/ && break; sleep 0.2; done
TOKEN=$(curl -s http://127.0.0.1:47900/ | grep -o 'LAUNCHER_TOKEN = "[0-9a-f]*"' | grep -o '[0-9a-f]\{32\}')
test -n "$TOKEN"
poll() { curl -s "http://127.0.0.1:47900/padstate/$TOKEN?since=$1"; }
S=$(poll 999999); echo "start: $S"
SEQ=$(echo "$S" | python3 -c 'import json,sys; print(json.load(sys.stdin)["seq"])')
deadline=$((SECONDS + 15)); ok_present=0; ok_a=0; ok_right=0; ok_axis=0
while [ $SECONDS -lt $deadline ]; do
  S=$(poll "$SEQ"); SEQ=$(echo "$S" | python3 -c 'import json,sys; print(json.load(sys.stdin)["seq"])')
  echo "$S"
  echo "$S" | grep -q '"present":true' && ok_present=1
  python3 - "$S" <<'EOF' && ok=1 || ok=0
import json, sys
s = json.loads(sys.argv[1])
sys.exit(0 if s["buttons"][1] == 1 else 1)          # right face button (BTN_EAST) = Nintendo-style A
EOF
  [ $ok = 1 ] && ok_a=1
  echo "$S" | python3 -c 'import json,sys; s=json.load(sys.stdin); sys.exit(0 if s["buttons"][15]==1 else 1)' && ok_right=1 || true
  echo "$S" | python3 -c 'import json,sys; s=json.load(sys.stdin); sys.exit(0 if s["axes"][0] <= -0.9 else 1)' && ok_axis=1 || true
  [ $ok_present$ok_a$ok_right$ok_axis = 1111 ] && break
done
echo "present=$ok_present A=$ok_a dpad-right=$ok_right stick-left=$ok_axis"
cat /tmp/shelf-pad.log | tail -5
[ $ok_present$ok_a$ok_right$ok_axis = 1111 ]
echo "controls test passed"
