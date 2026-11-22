#!/usr/bin/env bash
# Cartridge Shelf console setup for a Raspberry Pi (Compute Module 5) running
# Raspberry Pi OS Lite (64-bit, Bookworm). Run it from the unpacked release folder:
#     sudo ./pi/install.sh
# Running it again updates the program and keeps your games, saves and settings.
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then echo "Run it with sudo:  sudo ./pi/install.sh"; exit 1; fi
SRC="$(cd "$(dirname "$0")/.." && pwd)"
USER_NAME="${SUDO_USER:-}"
if [ -z "$USER_NAME" ] || [ "$USER_NAME" = root ]; then echo "Run it with sudo from your normal user account."; exit 1; fi
HOME_DIR="$(getent passwd "$USER_NAME" | cut -d: -f6)"
USER_ID="$(id -u "$USER_NAME")"; GROUP_ID="$(id -g "$USER_NAME")"
DEST="$HOME_DIR/cartridge-shelf"
[ -x "$SRC/cartridge-shelf" ] || { echo "cartridge-shelf program not found next to pi/ (unpack the release first)"; exit 1; }

echo "==> Installing the packages the console needs"
apt-get update
apt-get install -y --no-install-recommends cage curl fonts-dejavu-core pipewire pipewire-pulse wireplumber bluez
apt-get install -y --no-install-recommends chromium || apt-get install -y --no-install-recommends chromium-browser

echo "==> Copying Cartridge Shelf to $DEST (your data folder is kept)"
systemctl stop cartridge-kiosk.service cartridge-shelf.service 2>/dev/null || true
mkdir -p "$DEST" "$HOME_DIR/roms"
rm -rf "$DEST/app"
cp -r "$SRC/app" "$DEST/"
mkdir -p "$DEST/models"; cp -n "$SRC"/models/* "$DEST/models/" 2>/dev/null || true
install -m 755 "$SRC/cartridge-shelf" "$DEST/cartridge-shelf"
chown -R "$USER_NAME:$USER_NAME" "$DEST" "$HOME_DIR/roms"
# controllers, GPU and sound
usermod -aG input,video,render,audio "$USER_NAME"

echo "==> Services: the backend, and Chromium full screen on the TV (tty1)"
sed -e "s|@USER@|$USER_NAME|g" -e "s|@DEST@|$DEST|g" -e "s|@HOME@|$HOME_DIR|g" "$SRC/pi/files/cartridge-shelf.service" > /etc/systemd/system/cartridge-shelf.service
sed -e "s|@USER@|$USER_NAME|g" -e "s|@HOME@|$HOME_DIR|g" "$SRC/pi/files/cartridge-kiosk.service" > /etc/systemd/system/cartridge-kiosk.service
install -m 755 "$SRC/pi/files/cartridge-kiosk" /usr/local/bin/cartridge-kiosk
install -m 644 "$SRC/pi/files/pam-cartridge" /etc/pam.d/cartridge-kiosk

echo "==> USB sticks mount by themselves under /media/usb-*"
sed -e "s|@UID@|$USER_ID|g" -e "s|@GID@|$GROUP_ID|g" "$SRC/pi/files/cartridge-usb-mount" > /usr/local/bin/cartridge-usb-mount
chmod 755 /usr/local/bin/cartridge-usb-mount
install -m 644 "$SRC/pi/files/99-cartridge-usb.rules" /etc/udev/rules.d/99-cartridge-usb.rules
udevadm control --reload-rules

echo "==> Let the shelf's menu turn the console off and restart it"
echo "$USER_NAME ALL=(root) NOPASSWD: /usr/bin/systemctl poweroff, /usr/bin/systemctl reboot" > /etc/sudoers.d/cartridge-shelf
chmod 440 /etc/sudoers.d/cartridge-shelf
visudo -cf /etc/sudoers.d/cartridge-shelf

echo "==> Quiet boot (no text scrolling past, no rainbow screen)"
BOOT=/boot/firmware; [ -d "$BOOT" ] || BOOT=/boot
if ! grep -q "logo.nologo" "$BOOT/cmdline.txt"; then
  cp "$BOOT/cmdline.txt" "$BOOT/cmdline.txt.before-cartridge-shelf"
  sed -i '1 s/$/ quiet loglevel=3 logo.nologo vt.global_cursor_default=0 consoleblank=0/' "$BOOT/cmdline.txt"
fi
grep -q "^disable_splash=1" "$BOOT/config.txt" || echo "disable_splash=1" >> "$BOOT/config.txt"

echo "==> Boot screen (Cartridge Shelf logo) and power-on chime"
apt-get install -y --no-install-recommends plymouth alsa-utils
THEME=/usr/share/plymouth/themes/cartridge
mkdir -p "$THEME"
cp "$SRC"/pi/files/plymouth/* "$THEME/"
grep -qw "splash" "$BOOT/cmdline.txt" || sed -i '1 s/$/ splash plymouth.ignore-serial-consoles/' "$BOOT/cmdline.txt"
plymouth-set-default-theme -R cartridge   # also rebuilds the initramfs so the logo shows early
install -m 755 "$SRC/pi/files/cartridge-chime" /usr/local/bin/cartridge-chime
install -m 644 "$SRC/pi/files/cartridge-chime.service" /etc/systemd/system/cartridge-chime.service

systemctl daemon-reload
systemctl disable getty@tty1.service 2>/dev/null || true
systemctl enable cartridge-shelf.service cartridge-kiosk.service cartridge-chime.service
systemctl set-default graphical.target

echo
echo "Done. Reboot to start the console:  sudo reboot"
echo "Put games in $HOME_DIR/roms or on a USB stick."
