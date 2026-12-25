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
# the console's cores are Cortex-A53s: the compilers carry the target so every makefile gets it
CROSS=("CC=aarch64-linux-gnu-gcc -mcpu=cortex-a53" "CXX=aarch64-linux-gnu-g++ -mcpu=cortex-a53" AR=aarch64-linux-gnu-ar "LD=aarch64-linux-gnu-g++ -mcpu=cortex-a53" STRIP=aarch64-linux-gnu-strip)
A53="-mcpu=cortex-a53"

build() {   # <core name> <repository: a libretro one by name, any other as owner/name> <folder with the makefile> <makefile> [make arguments…]
  local name=$1 repo=$2 dir=$3 mk=$4; shift 4
  case $repo in */*) ;; *) repo=libretro/$repo ;; esac
  echo "=== $name ($repo)"
  local t=$SECONDS
  if git clone --depth 1 --recursive -q "https://github.com/$repo" "$name" \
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

# ---- home computers and the classic consoles
build bluemsx          blueMSX-libretro          .                  Makefile.libretro
build fmsx             fmsx-libretro             .                  Makefile
build puae             libretro-uae              .                  Makefile
build vice_x64         vice-libretro             .                  Makefile           EMUTYPE=x64
build fuse             fuse-libretro             .                  Makefile
build dosbox_pure      dosbox-pure               .                  Makefile
# yabause: its makefile only drops the x86-only -mfpmath=sse flag when the build host itself is aarch64
build yabause          yabause                   yabause/src/libretro Makefile           HAVE_SSE=0
build gearcoleco       drhelius/Gearcoleco       platforms/libretro Makefile
build freeintv         FreeIntv                  .                  Makefile
build vecx             libretro-vecx             .                  Makefile
build pokemini         PokeMini                  .                  Makefile
build gw               gw-libretro               .                  Makefile
build o2em             libretro-o2em             .                  Makefile
build atari800         libretro-atari800         .                  Makefile
build a5200            a5200                     .                  Makefile
build freechaf         FreeChaF                  .                  Makefile
build potator          potator                   platform/libretro  Makefile

# ---- the cores that render with the GPU (OpenGL ES): N64 and PSP. They link against GLES and EGL,
# so the arm64 development files come from Ubuntu's ports archive through multiarch; if that part
# of the runner setup fails, these two are skipped and the rest stands.
gles_ok=0
if sudo dpkg --add-architecture arm64; then
  # the runner's own sources stay amd64; Ubuntu's ports archive brings the arm64 packages
  for f in /etc/apt/sources.list.d/*.sources; do [ -f "$f" ] && grep -q '^Architectures:' "$f" || sudo sed -i '/^Suites:/a Architectures: amd64' "$f"; done
  [ -f /etc/apt/sources.list ] && sudo sed -i 's/^deb /deb [arch=amd64] /' /etc/apt/sources.list
  printf 'Types: deb\nURIs: http://ports.ubuntu.com/ubuntu-ports\nSuites: noble noble-updates\nComponents: main universe\nArchitectures: arm64\n' | sudo tee /etc/apt/sources.list.d/arm64-ports.sources >/dev/null
  sudo apt-get update || true
  sudo apt-get install -y --no-install-recommends libgles-dev:arm64 libegl-dev:arm64 zlib1g-dev:arm64 libpng-dev:arm64 cmake && gles_ok=1
fi
if [ "$gles_ok" = 1 ]; then
  build mupen64plus_next mupen64plus-libretro-nx . Makefile ARCH=aarch64 WITH_DYNAREC=aarch64 FORCE_GLES=1 HAVE_PARALLEL_RDP=0 HAVE_PARALLEL_RSP=0 HAVE_THR_AL=1
  # PPSSPP builds with CMake (its own ffmpeg for aarch64 comes with it)
  echo "=== ppsspp"; t=$SECONDS
  if git clone --depth 1 --recursive -q https://github.com/hrydgard/ppsspp ppsspp \
     && cmake -S ppsspp -B ppsspp/build -DCMAKE_BUILD_TYPE=Release -DLIBRETRO=ON -DUSING_GLES2=ON -DUSING_EGL=ON -DUSE_SYSTEM_FFMPEG=OFF \
          -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=aarch64 -DCMAKE_C_COMPILER=aarch64-linux-gnu-gcc -DCMAKE_CXX_COMPILER=aarch64-linux-gnu-g++ \
          -DCMAKE_C_FLAGS="$A53" -DCMAKE_CXX_FLAGS="$A53" \
          -DARM64=ON -DUSE_WAYLAND_WSI=OFF -DUSE_VULKAN=OFF -DUSE_DISCORD=OFF -DHEADLESS=OFF > ppsspp-cmake.log 2>&1 \
     && cmake --build ppsspp/build -j"$J" --target ppsspp_libretro > ppsspp-build.log 2>&1; then
    so=$(find ppsspp/build -name 'ppsspp_libretro.so' | head -1)
    aarch64-linux-gnu-strip "$so" && cp "$so" "$OUT/" && echo "ppsspp ok ($((SECONDS - t)) s, $(du -h "$so" | cut -f1))" | tee -a "$OUT/BUILT.txt"
  else
    echo "ppsspp FAILED" | tee -a "$OUT/BUILT.txt"; tail -40 ppsspp-cmake.log ppsspp-build.log 2>/dev/null || true
  fi
  rm -rf ppsspp
  # Dreamcast: flycast, CMake as well (its own deps come with it)
  echo "=== flycast"; t=$SECONDS
  if git clone --depth 1 --recursive -q https://github.com/flyinghead/flycast flycast \
     && cmake -S flycast -B flycast/build -DCMAKE_BUILD_TYPE=Release -DLIBRETRO=ON -DUSE_GLES2=ON -DUSE_VULKAN=OFF -DUSE_HOST_LIBZIP=OFF -DUSE_HOST_GLSLANG=OFF \
          -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=aarch64 -DCMAKE_C_COMPILER=aarch64-linux-gnu-gcc -DCMAKE_CXX_COMPILER=aarch64-linux-gnu-g++ \
          -DCMAKE_C_FLAGS="$A53" -DCMAKE_CXX_FLAGS="$A53" > flycast-cmake.log 2>&1 \
     && cmake --build flycast/build -j"$J" > flycast-build.log 2>&1; then
    so=$(find flycast/build -name 'flycast_libretro.so' | head -1)
    aarch64-linux-gnu-strip "$so" && cp "$so" "$OUT/" && echo "flycast ok ($((SECONDS - t)) s, $(du -h "$so" | cut -f1))" | tee -a "$OUT/BUILT.txt"
  else
    echo "flycast FAILED" | tee -a "$OUT/BUILT.txt"; tail -40 flycast-cmake.log flycast-build.log 2>/dev/null || true
  fi
  rm -rf flycast
else
  echo "no arm64 GLES development files: mupen64plus_next and ppsspp skipped" | tee -a "$OUT/BUILT.txt"
fi
echo; cat "$OUT/BUILT.txt"; ls -la "$OUT"
