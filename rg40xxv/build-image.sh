#!/usr/bin/env bash
# Builds the Cartridge Shelf OS card image for an Anbernic H700 handheld: the RG35XX Pro (default) or
# the RG40XX V (DEVICE=rg40xx-v). Runs as root on an Ubuntu (x86-64) GitHub Actions runner; see
# .github/workflows/rg40xxv-image.yml.
#   sudo [DEVICE=rg35xx-pro|rg40xx-v] ./rg40xxv/build-image.sh <cartridge-shelf aarch64 binary> <output .img> [cartridge-play aarch64 binary]
# Takes from the ROCKNIX H700 (DDR4) release image: U-Boot, the kernel (with its initramfs), device
# trees, kernel modules and firmware. Everything above the kernel is our own Debian trixie system.
set -euxo pipefail

BIN="$(realpath "$1")"; OUT="$(realpath -m "$2")"; PLAYER="${3:+$(realpath "$3")}"; SHELF_UI="${4:+$(realpath "$4")}"
VERSION="${IMAGE_VERSION:-$(date +%Y%m%d)-local}"
REPO="$(cd "$(dirname "$0")/.." && pwd)"; HERE="$REPO/rg40xxv"
# The H700 boards come with DDR3 or DDR4 memory and ROCKNIX ships a bootloader for each (the DRAM
# setup lives in boot0, the first thing the chip runs: the wrong one hangs before any light comes on).
# The user's RG35XX Pro is a DDR3 board (found on 25 Dec: the DDR4 image gave no light at all, the
# DDR3 bootloader written over its first 4 MB boots), so DDR3 is the default; DRAM=DDR4 picks the other.
DRAM="${DRAM:-DDR3}"
ROCKNIX_URL="${ROCKNIX_URL:-https://github.com/ROCKNIX/distribution/releases/download/20261202/ROCKNIX-H700.aarch64-20261201-$DRAM.img.gz}"
# which handheld: the same kernel and system boot both, only the device tree U-Boot hands the
# kernel differs (ROCKNIX ships one per model; the Pro's is the RG35XX Plus tree with four stick axes)
DEVICE="${DEVICE:-rg35xx-pro}"
case "$DEVICE" in
  rg35xx-pro) DTB="sun50i-h700-anbernic-rg35xx-pro.dtb"; DEVICE_NAME="RG35XX Pro" ;;
  rg40xx-v)   DTB="sun50i-h700-anbernic-rg40xx-v.dtb";   DEVICE_NAME="RG40XX V" ;;
  *) echo "unknown DEVICE '$DEVICE' (rg35xx-pro or rg40xx-v)"; exit 1 ;;
esac
WORK="${WORK:-/mnt/cartridge-work}"; mkdir -p "$WORK"; cd "$WORK"
ROOT="$WORK/root"
cleanup() { set +e; umount -R "$WORK/rflash" "$WORK/oflash" "$WORK/ostorage" 2>/dev/null; losetup -D; }
trap cleanup EXIT

# ---- 1. ROCKNIX image: boot files, kernel modules, firmware
[ -f rocknix.img ] || { curl -fL --retry 3 -o rocknix.img.gz "$ROCKNIX_URL"; gunzip rocknix.img.gz; }
# the partition nodes of a loop device can take a moment to appear on a busy runner
loop_parts() { for i in $(seq 1 40); do [ -b "${1}p1" ] && return 0; partprobe "$1" 2>/dev/null || true; udevadm settle 2>/dev/null || true; sleep 0.5; done; echo "no partitions on $1"; ls -la /dev/loop* ; return 1; }
L=$(losetup -P --show -f rocknix.img)
loop_parts "$L"
mkdir -p rflash && mount -o ro "${L}p1" rflash
ls -la rflash rflash/device_trees | head -40
test -f "rflash/device_trees/$DTB"
rm -rf rsys && unsquashfs -no-xattrs -d rsys rflash/SYSTEM usr/lib/kernel-overlays usr/lib/modules usr/lib/firmware lib/firmware 2>/dev/null || true
KVER=$(ls rsys/usr/lib/kernel-overlays/base/lib/modules | head -1)
echo "kernel $KVER"; test -n "$KVER"

# ---- 2. our Debian root filesystem
PKGS=(systemd udev dbus kmod libpam-systemd sudo procps iproute2 less nano curl ca-certificates
      iwd systemd-resolved systemd-timesyncd bluez avahi-daemon openssh-server zram-tools
      cloud-guest-utils e2fsprogs dosfstools exfatprogs util-linux grim
      cage cog libgl1-mesa-dri libegl-mesa0 libgles2 libgbm1 fonts-dejavu-core libsdl2-2.0-0
      pipewire pipewire-alsa wireplumber alsa-utils plymouth libspa-0.2-bluetooth unzip poppler-utils mpv
      libretro-snes9x libretro-genesisplusgx libretro-beetle-vb libretro-beetle-wswan)   # emulator cores Debian ships
rm -rf "$ROOT"
mmdebstrap --arch=arm64 --variant=apt --include="$(IFS=,; echo "${PKGS[*]}")" \
  --components=main,non-free-firmware,non-free trixie "$ROOT" http://deb.debian.org/debian

# kernel modules and firmware from ROCKNIX, where ROCKNIX's initramfs and Debian's kmod both look
mkdir -p "$ROOT/usr/lib/modules" "$ROOT/usr/lib/kernel-overlays/base/lib/modules" "$ROOT/usr/lib/firmware"
cp -a "rsys/usr/lib/kernel-overlays/base/lib/modules/$KVER" "$ROOT/usr/lib/modules/"
# a relative link: ROCKNIX's initramfs tests this path under /sysroot before the switch, where an absolute
# link dangles ("NEVER TOUCH boot=..." and a 60 s wait at every start, seen at the first boot on 25 Dec)
ln -s "../../../../modules/$KVER" "$ROOT/usr/lib/kernel-overlays/base/lib/modules/$KVER"
for fw in rsys/usr/lib/kernel-overlays/base/lib/firmware rsys/usr/lib/firmware rsys/lib/firmware; do
  [ -d "$fw" ] && cp -an "$fw/." "$ROOT/usr/lib/firmware/" || true
done
chroot "$ROOT" depmod -a "$KVER"
# the drivers this console can't do without: stop here if one is missing
# the drivers this console can't do without: stop here if one is missing (built into the kernel counts)
ls rsys/usr/lib/kernel-overlays/
has() { find "$ROOT/usr/lib/modules/$KVER" -name "$1.ko*" | grep -q . || grep -q "/$1.ko" "$ROOT/usr/lib/modules/$KVER/modules.builtin"; }
echo "GPU drivers in ROCKNIX:"; find rsys \( -iname '*panfrost*' -o -iname '*mali*' -o -iname '*kbase*' \) | head -20
grep -i -E "panfrost|mali|kbase" "$ROOT/usr/lib/modules/$KVER/modules.builtin" || true
has panfrost && echo "GPU driver ok (panfrost)"
has rocknix-singleadc-joypad && echo "joypad driver ok"
has panfrost && has rocknix-singleadc-joypad
ls "$ROOT/usr/lib/firmware/panels/" | grep -i anbernic   # the panel timings the device trees name
du -sh "$ROOT/usr/lib/modules/$KVER" "$ROOT/usr/lib/firmware"
printf '#!/bin/sh\nexit 0\n' > "$ROOT/usr/sbin/kernel-overlays-setup"; chmod 755 "$ROOT/usr/sbin/kernel-overlays-setup"
mkdir -p "$ROOT/flash" "$ROOT/storage"

# our files, the program and the console user
cp -a "$HERE/rootfs/." "$ROOT/"
# git on Windows keeps no file modes: our scripts and sleep hooks must be executable (systemd skips a hook that is not)
chmod 755 "$ROOT"/usr/local/bin/* "$ROOT"/usr/lib/systemd/system-sleep/*
# cp -a keeps the checkout's owner (the CI runner): root must own these, sudo refuses a rules file that is not
# root's (MENU > Turn off / Restart / the card update ran "sudo systemctl ..." and nothing happened)
chown -R root:root "$ROOT/etc" "$ROOT/usr/local" "$ROOT/usr/lib/systemd" 2>/dev/null || true
chmod 755 "$ROOT"/usr/local/bin/*
chmod 440 "$ROOT/etc/sudoers.d/cartridge-shelf"
mkdir -p "$ROOT/opt/cartridge-shelf/models"
install -m 755 "$BIN" "$ROOT/opt/cartridge-shelf/cartridge-shelf"
# the native game player (our cores full screen); the backend uses it when it is there
[ -n "$PLAYER" ] && install -m 755 "$PLAYER" "$ROOT/opt/cartridge-shelf/cartridge-play"
# the speed tool: emu-bench over SSH says how fast our cores run on the console itself
[ -f "$REPO/cores/target/aarch64-unknown-linux-gnu/release/emu-bench" ] && install -m 755 "$REPO/cores/target/aarch64-unknown-linux-gnu/release/emu-bench" "$ROOT/opt/cartridge-shelf/emu-bench"
# libretro cores for the other consoles: Debian's packages, plus the ones built by the
# "Libretro cores" workflow (CORES = a folder of *_libretro.so)
mkdir -p "$ROOT/opt/cartridge-shelf/cores"
for so in "$ROOT"/usr/lib/aarch64-linux-gnu/libretro/*_libretro.so; do [ -f "$so" ] && ln -sf "/usr/lib/aarch64-linux-gnu/libretro/$(basename "$so")" "$ROOT/opt/cartridge-shelf/cores/"; done
if [ -n "${CORES:-}" ] && [ -d "$CORES" ]; then install -m 644 "$CORES"/*_libretro.so "$ROOT/opt/cartridge-shelf/cores/" 2>/dev/null || true; fi
echo "emulator cores:"; ls "$ROOT/opt/cartridge-shelf/cores/"
# the native shelf (the screen itself, no browser); cartridge-kiosk prefers it when present
[ -n "$SHELF_UI" ] && install -m 755 "$SHELF_UI" "$ROOT/opt/cartridge-shelf/cartridge-shelf-ui"
mkdir -p "$ROOT/opt/cartridge-shelf/fonts" && cp "$HERE/shelf/fonts/"*.ttf "$HERE/shelf/fonts/"*.txt "$ROOT/opt/cartridge-shelf/fonts/"
cp -r "$REPO/app" "$ROOT/opt/cartridge-shelf/"
cp "$REPO/models/README.txt" "$ROOT/opt/cartridge-shelf/models/" 2>/dev/null || true
chroot "$ROOT" useradd -m -u 1000 -s /bin/bash -G input,video,render,audio cartridge
mkdir -p "$ROOT/home/cartridge/data" "$ROOT/home/cartridge/roms"
ln -s /home/cartridge/data "$ROOT/opt/cartridge-shelf/data"
# PortMaster's launch scripts look for /roms/ports/PortMaster: the console's games folder
ln -s /home/cartridge/roms "$ROOT/roms"
chroot "$ROOT" chown -R cartridge:cartridge /home/cartridge
# boot screen and chime (same as the Pi console)
mkdir -p "$ROOT/usr/share/plymouth/themes/cartridge"
cp "$REPO"/pi/files/plymouth/* "$ROOT/usr/share/plymouth/themes/cartridge/"
chroot "$ROOT" plymouth-set-default-theme cartridge
echo "cartridge" > "$ROOT/etc/hostname"
printf '127.0.0.1 localhost\n127.0.1.1 cartridge\n' > "$ROOT/etc/hosts"
: > "$ROOT/etc/machine-id"      # generated on first boot (kept in the writable overlay)
chroot "$ROOT" systemctl enable cartridge-shelf cartridge-kiosk cartridge-chime cartridge-firstboot cartridge-tune cartridge-audio iwd systemd-resolved systemd-timesyncd zramswap bluetooth
# mmdebstrap leaves the build machine's resolv.conf behind; the console resolves through systemd-resolved
ln -sf ../run/systemd/resolve/stub-resolv.conf "$ROOT/etc/resolv.conf"
ln -sf /usr/share/zoneinfo/${TIMEZONE:-Europe/Brussels} "$ROOT/etc/localtime"
chroot "$ROOT" systemctl disable ssh getty@tty1 2>/dev/null || true
chroot "$ROOT" systemctl set-default graphical.target
cat > "$ROOT/etc/os-release" <<EOF
PRETTY_NAME="Cartridge Shelf OS ($DEVICE_NAME)"
NAME="Cartridge Shelf OS"
ID=cartridge
ID_LIKE=debian
VERSION_ID="$VERSION"
EOF
echo "$VERSION" > "$ROOT/etc/cartridge-version"
rm -rf "$ROOT/var/cache/apt/archives/"*.deb "$ROOT/var/lib/apt/lists/"*

# ---- 3. SYSTEM squashfs
rm -f SYSTEM && mksquashfs "$ROOT" SYSTEM -comp zstd -Xcompression-level 15 -noappend -no-xattrs -quiet
ls -la SYSTEM
# the update bundle: copy this folder to a games card as "cartridge-update" (or the new files to
# CARTRIDGE/update on the system card) and the console installs it at the next start
UPD="$OUT.update"; rm -rf "$UPD" && mkdir -p "$UPD"
cp SYSTEM "$UPD/SYSTEM" && (cd "$UPD" && md5sum SYSTEM > SYSTEM.md5)
echo "$VERSION" > "$UPD/VERSION"
cat > "$UPD/README.txt" <<EOF
Cartridge Shelf OS update $VERSION for the $DEVICE_NAME.
Copy this whole folder to the root of the games card (slot TF2) under the name "cartridge-update",
put the card in the console and pick MENU -> System update. Or, with the system card in a PC, copy
SYSTEM, SYSTEM.md5 and VERSION into a folder named "update" on the CARTRIDGE drive and start the console.
EOF

# ---- 4. the card image: ROCKNIX's layout (U-Boot at 8 KiB, FAT p1, ext4 p2) with our SYSTEM
cp rocknix.img "$OUT"
O=$(losetup -P --show -f "$OUT")
loop_parts "$O"
# a fresh, zeroed FAT partition (ROCKNIX's old SYSTEM left in free space would bloat the download)
rm -rf flashfiles && mkdir flashfiles && cp -a rflash/. flashfiles/ && rm -f flashfiles/SYSTEM flashfiles/SYSTEM.md5
dd if=/dev/zero of="${O}p1" bs=4M status=none || true
mkfs.vfat -F 32 -n CARTRIDGE "${O}p1"
mkdir -p oflash && mount "${O}p1" oflash
cp -a flashfiles/. oflash/
cp SYSTEM oflash/SYSTEM && (cd oflash && md5sum SYSTEM > SYSTEM.md5)
cp "oflash/device_trees/$DTB" oflash/dtb.img
install -m 644 "$HERE/flash/mount-storage.sh" oflash/mount-storage.sh
install -m 644 "$HERE/flash/post-flash.sh" oflash/post-flash.sh
echo "$VERSION" > oflash/VERSION
sed -i -e 's/LABEL ROCKNIX/LABEL CARTRIDGE/' -e 's/boot=LABEL=ROCKNIX/boot=LABEL=CARTRIDGE/' \
  -e 's/ quiet/ quiet splash loglevel=3 vt.global_cursor_default=0/' oflash/extlinux/extlinux.conf
cat oflash/extlinux/extlinux.conf
cat > oflash/README.txt <<EOF
Cartridge Shelf OS for the Anbernic $DEVICE_NAME ($VERSION)
- Games: put them on a second microSD card (FAT32 or exFAT) in the other slot, any folders.
- Wi-Fi: create wifi.txt here with two lines: network name, password. It is read once at start.
- Factory reset: create an empty file named reset-system here.
- Covers and backgrounds: put your SteamGridDB API key in a file sgdb.txt here (one line); the console
  then fetches art for its games by itself whenever it is online. Or type it in: MENU -> SteamGridDB.
- System update: put the new SYSTEM, SYSTEM.md5 and VERSION in a folder named "update" here, then start the console.
EOF
ls -la oflash
umount oflash
dd if=/dev/zero of="${O}p2" bs=4M status=none || true
mkfs.ext4 -F -L STORAGE -m 0 "${O}p2"         # fresh, empty storage (grown on first boot)
losetup -d "$O"
ls -la "$OUT"
