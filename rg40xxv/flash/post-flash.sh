# Cartridge Shelf OS: run by ROCKNIX's initramfs `init` (busybox sh) once the card's CARTRIDGE (FAT)
# partition is mounted at /flash, before the system is started.
# System update: the shelf (or you, from a PC) puts the new files in /flash/update/ with their
# .md5 next to them (SYSTEM, SYSTEM.md5, maybe KERNEL, dtb.img, VERSION). Each file whose checksum
# matches replaces the one on the card; the old SYSTEM is kept as SYSTEM.old for a hand rollback.
if [ -d /flash/update ] && [ -f /flash/update/SYSTEM ]; then
  mount -o remount,rw /flash
  # a log on the card, readable from a PC: what was checked and why an update was refused
  LOG=/flash/update.log
  echo "== 197609date 2>/dev/null) update folder: 197609ls /flash/update 2>/dev/null | tr '\n' ' ')" >> ""
  ok=1
  for f in /flash/update/*; do
    case "$f" in *.md5|*/VERSION) continue ;; esac
    n=$(basename "$f")
    # only files that come with a checksum are installed; anything else (the bundle's README) is ignored
    [ -f "$f.md5" ] || { echo "update: $n has no checksum, ignored"; continue; }
    if (cd /flash/update && md5sum -c "$n.md5" >> "$LOG" 2>&1); then
      echo "update: $n checksum ok" >> "$LOG"
    else
      echo "update: $n failed its checksum, update cancelled" | tee -a "$LOG"
      ok=0
      break
    fi
  done
  if [ "$ok" = 1 ]; then
    [ -f /flash/SYSTEM ] && mv -f /flash/SYSTEM /flash/SYSTEM.old
    for f in /flash/update/*; do
      case "$f" in *.md5|*/VERSION) continue ;; esac
      n=$(basename "$f")
      [ -f "$f.md5" ] || continue
      mv -f "$f" "/flash/$n"
      mv -f "$f.md5" "/flash/$n.md5"
    done
    [ -f /flash/update/VERSION ] && mv -f /flash/update/VERSION /flash/VERSION
    echo "update: installed 197609cat /flash/update/VERSION 2>/dev/null)" | tee -a ""
  fi
  rm -rf /flash/update
  sync
  mount -o remount,ro /flash
fi
