#!/usr/bin/env bash
# Cross-builds the libretro cores Debian does not package, for the console (aarch64), into a folder:
#   bash rg40xxv/tools/build_cores.sh /tmp/cores
# Needs gcc-aarch64-linux-gnu and g++-aarch64-linux-gnu. A core that fails to build is reported and
# skipped (BUILT.txt lists the outcome of each). The "Libretro cores" workflow runs this and puts the
# result on the cores-arm64 release, where the image build fetches it.
set -uo pipefail
OUT="$(realpath -m "$1")"; mkdir -p "$OUT"; : > "$OUT/BUILT.txt"
W=$(mktemp -d); cd "$W"
J=$(nproc)
CROSS=(CC=aarch64-linux-gnu-gcc CXX=aarch64-linux-gnu-g++ AR=aarch64-linux-gnu-ar LD=aarch64-linux-gnu-g++ STRIP=aarch64-linux-gnu-strip)

build() {   # <core name> <libretro repository> <folder with the makefile> <makefile> [make arguments…]
  local name=$1 repo=$2 dir=$3 mk=$4; shift 4
  echo "=== $name ($repo)"
  local t=$SECONDS
  if git clone --depth 1 --recursive -q "https://github.com/libretro/$repo" "$name" \
     && (cd "$name/$dir" && make -f "$mk" -j"$J" platform=unix "${CROSS[@]}" "$@" > build.log 2>&1); then
    local so; so=$(find "$name" -name "${name}_libretro.so" | head -1)
    if [ -n "$so" ]; then
      aarch64-linux-gnu-strip "$so" && cp "$so" "$OUT/"
      echo "$name ok ($((SECONDS - t)) s, $(du -h "$so" | cut -f1))" | tee -a "$OUT/BUILT.txt"
      rm -rf "$name"; return
    fi
  fi
  echo "$name FAILED" | tee -a "$OUT/BUILT.txt"; tail -40 "$name/$dir/build.log" 2>/dev/null || true
  rm -rf "$name"
}

build pcsx_rearmed      pcsx_rearmed              .                  Makefile.libretro  ARCH=aarch64 DYNAREC=ari64
build mednafen_pce_fast beetle-pce-fast-libretro  .                  Makefile
build mednafen_ngp      beetle-ngp-libretro       .                  Makefile
build stella2014        stella2014-libretro       .                  Makefile
build handy             libretro-handy            .                  Makefile
build prosystem         prosystem-libretro        .                  Makefile
build picodrive         picodrive                 .                  Makefile.libretro  ARCH=aarch64
build fbneo             FBNeo                     src/burner/libretro Makefile
echo; cat "$OUT/BUILT.txt"; ls -la "$OUT"
