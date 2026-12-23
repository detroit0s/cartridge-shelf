#!/usr/bin/env bash
# Native player test, run as root on the (x86) build runner. A tiny Game Boy program (made here)
# writes 0x42 to its battery save only while A is held. A virtual gamepad (uinput) holds A, the player
# runs with SDL's dummy screen and sound, then gets SIGTERM like the shelf sends; the save file must
# hold 0x42. That covers the core, the controls, SDL, quitting and saving.
#   sudo ./rg40xxv/test-player.sh rg40xxv/player/target/release/cartridge-play
set -euo pipefail
BIN="$(realpath "$1")"
T=$(mktemp -d); cd "$T"
modprobe uinput || true

python3 - <<'PY'
rom = bytearray(0x8000)
rom[0x100:0x104] = bytes([0x00, 0xC3, 0x50, 0x01])            # nop; jp 0x150
rom[0x134:0x13D] = b"PADTEST"
rom[0x147], rom[0x148], rom[0x149] = 0x03, 0x00, 0x02          # MBC1 + RAM + battery, 32 KB, 8 KB RAM
rom[0x150:0x168] = bytes([
    0x3E, 0x0A, 0xEA, 0x00, 0x00,       # ld a,0x0A ; ld (0x0000),a   enable cartridge RAM
    0x3E, 0x10, 0xE0, 0x00,             # loop: ld a,0x10 ; ldh (0x00),a   select action buttons
    0xF0, 0x00, 0xF0, 0x00,             # ldh a,(0x00) twice
    0xCB, 0x47, 0x20, 0xF4,             # bit 0,a ; jr nz,loop          A not pressed
    0x3E, 0x42, 0xEA, 0x00, 0xA0,       # ld a,0x42 ; ld (0xA000),a
    0x18, 0xED])                        # jr loop
rom[0x14D] = (-sum(rom[0x134:0x14D]) - 25) & 0xFF
open("padtest.gb", "wb").write(rom)
PY

"$BIN" --system gb --rom padtest.gb --bench 600

# online play over the network: a host and a guest on this machine run 300 frames in lockstep
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$BIN" --system gb --rom padtest.gb --host --frames 300 > host.log 2>&1 &
HOST=$!
sleep 2
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$BIN" --join 127.0.0.1 --frames 300 > guest.log 2>&1
wait $HOST || true
cat host.log guest.log
grep -q "played 300 frames" guest.log
grep -qE "played (29[0-9]|300) frames" host.log
echo "online play ok"

# save states: a short run leaves an auto state; the next run resumes from it (no mismatch message)
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$BIN" --system gb --rom padtest.gb --states states/padtest --frames 120
test -s states/padtest.auto.state
echo "auto state: $(stat -c %s states/padtest.auto.state) bytes"
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$BIN" --system gb --rom padtest.gb --states states/padtest --resume --frames 30 > resume.log 2>&1
cat resume.log
! grep -q "did not match" resume.log
echo "resume ok"

python3 - <<'PY' &
import time
from evdev import UInput, AbsInfo, ecodes as e
ui = UInput({e.EV_KEY: [e.BTN_SOUTH, e.BTN_EAST, e.BTN_NORTH, e.BTN_WEST, e.BTN_START, e.BTN_SELECT, e.BTN_MODE],
             e.EV_ABS: [(e.ABS_X, AbsInfo(0, -1800, 1800, 0, 0, 0))]}, name='virtual handheld pad')
time.sleep(3)
ui.write(e.EV_KEY, e.BTN_EAST, 1); ui.syn()     # A (right face button) held
time.sleep(8)
ui.close()
PY
PADPID=$!
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$BIN" --system gb --rom padtest.gb --save saves/padtest.sav > play.log 2>&1 &
PLAYER=$!
trap 'kill $PADPID $PLAYER 2>/dev/null || true' EXIT
sleep 8
kill -TERM $PLAYER
for i in $(seq 1 50); do kill -0 $PLAYER 2>/dev/null || break; sleep 0.1; done
wait $PLAYER && code=0 || code=$?
cat play.log
echo "player exit code $code"
test "$code" = 0
test -f saves/padtest.sav
first=$(head -c 1 saves/padtest.sav | od -An -tx1 | tr -d ' ')
echo "save starts with $first ($(stat -c %s saves/padtest.sav) bytes)"
test "$first" = 42
echo "native player test passed"

# a libretro core (Debian's genesis_plus_gx, when installed): a Master System program made here
# paints the whole screen red; the player must load the core, run it and see red
CORE=$(ls /usr/lib/*/libretro/genesis_plus_gx_libretro.so 2>/dev/null | head -1)
if [ -n "$CORE" ]; then
python3 - <<'PY'
rom = bytearray(0x8000)
code = bytes([
    0xF3, 0xED, 0x56, 0x31, 0xF0, 0xDF,            # di ; im 1 ; ld sp,0xDFF0
    0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF,  # CRAM address 0
    0x06, 0x20, 0x3E, 0x03, 0xD3, 0xBE, 0x10, 0xFC,  # all 32 colours = 3 (full red)
    0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x87, 0xD3, 0xBF,  # register 7 = 0: backdrop = sprite palette entry 0
    0x3E, 0x40, 0xD3, 0xBF, 0x3E, 0x81, 0xD3, 0xBF,  # register 1 = 0x40: display on
    0x18, 0xFE])                                    # jr $
rom[0:len(code)] = code
rom[0x7FF0:0x7FF8] = b"TMR SEGA"                   # the header Sega's BIOS looks for
rom[0x7FFF] = 0x4C                                 # 32 KB, export
open("red.sms", "wb").write(rom)
PY
  "$BIN" --system sms --rom red.sms --core "$CORE" --bios "$T" --bench 120 | tee bench.txt
  grep -q "picture 256x192" bench.txt
  grep -E "average colour (2[0-9][0-9]|1[89][0-9]) [0-9] [0-9]$" bench.txt     # red, no green, no blue
  echo "libretro core ok"
  # the same through a window: SDL's renderer, then the OpenGL canvas (what GPU cores use), under Xvfb
  if command -v xvfb-run >/dev/null; then
    for extra in "" "--gl"; do
      SDL_VIDEODRIVER=x11 xvfb-run -a -s "-screen 0 800x600x24" "$BIN" --system sms --rom red.sms --core "$CORE" --bios "$T" --window --frames 30 $extra | tee win.txt
      grep -E "window 640x480, average colour (1[5-7][0-9]) [0-9] [0-9]$" win.txt   # red at 2x in a 640x480 window
    done
    echo "window and OpenGL canvas ok"
  fi
else
  echo "no genesis_plus_gx core on this machine: libretro test skipped"
fi
