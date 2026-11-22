# Cartridge Shelf console (Raspberry Pi)

The same Cartridge Shelf as on the PC, running as a game console: it turns on straight into the
3D shelf, works with a controller only, and reads games from USB sticks.

How it works: the Cartridge Shelf backend runs on the Pi as a small Linux program, and Chromium
shows the shelf full screen (kiosk mode, inside the `cage` compositor). No desktop is installed.
The built-in emulators (Game Boy, Game Boy Color, NES, GBA, DS) and the browser cores (SNES,
Mega Drive...) run exactly as on the PC.

## Try it on your PC first (simulator)

Double-click **Cartridge Console Simulator** in the Cartridge Shelf folder (or run
`"Cartridge Shelf.exe" --console-sim`). It opens the console exactly as the Pi will show it, in a
TV-sized window: the boot logo and chime, the console menus, and only the games the console can play.
It has its own games and saves (in `console-sim\`), separate from your PC shelf.

- **Pretend USB sticks:** every folder in `console-sim\usb-sticks` is a stick. Copy ROMs into one,
  then Menu → **Simulator…** → plug it in (or out) and watch the games appear and disappear.
- **Games stored on the console:** `console-sim\roms` (on the Pi this is `~/roms`).
- **Raspberry Pi speed** (on by default): the emulators run about 3.7× slower, like a CM5's cores, and
  the frame rate is shown. Game Boy, NES and GBA stay at 60; DS 3D games drop to roughly 15–25.
  Turn it off in the Simulator menu to play at full PC speed. (It doesn't slow down the 3D shelf
  itself or the SNES/Mega Drive cores.)
- **Turn off console** closes the window, **Restart console** reloads it.

## Hardware

Shopping list, prices and how to design your own board and case: [HARDWARE.md](HARDWARE.md).
In short:

- **Raspberry Pi Compute Module 5** (4 GB RAM or more; 8 GB recommended for DS games).
  CM5 with eMMC is the most "console-like" (no SD card to lose).
- A carrier board: the official **CM5 IO Board** while building, your own board later.
  It needs HDMI, USB (controllers and game sticks) and power (the 27 W USB-C supply).
- Cooling: the CM5 throttles without a heatsink when running 3D for long.
- Any USB or Bluetooth controller (Xbox, PlayStation, 8BitDo, Switch Pro...).

## Install

1. **Flash Raspberry Pi OS Lite (64-bit)** with [Raspberry Pi Imager](https://www.raspberrypi.com/software/).
   - CM5 with eMMC: put the IO board's "disable eMMC boot" switch on, connect the USB-C port to your
     PC, run `rpiboot` (Imager's site explains it); the eMMC then shows up as a drive in Imager.
   - In Imager's settings: set a username and password, your Wi-Fi, and turn on SSH.
2. **Get the console package.** Every push to the `pi-console` branch builds it on GitHub:
   repository → Actions → "Pi console build" → the latest run → download `cartridge-shelf-pi`.
   Unzip it to get `cartridge-shelf-pi.tar.gz`.
3. **Copy it to the Pi and install** (from your PC, replace `pi` and `cartridge.local` with your
   username and the Pi's name):
   ```
   scp cartridge-shelf-pi.tar.gz pi@cartridge.local:
   ssh pi@cartridge.local
   tar xzf cartridge-shelf-pi.tar.gz
   cd cartridge-shelf
   sudo ./pi/install.sh
   sudo reboot
   ```
4. After the reboot the console starts on the shelf by itself.

To **update**, download a newer package and run the same commands. Your games, saves, play time
and settings are kept (they live in `~/cartridge-shelf/data`).

## Games

- **USB stick:** plug it in, and the games on it (any folders) appear within a few seconds.
  Unplugging hides them again; their play time, saves and art are kept for next time.
- **Inside the console:** copy ROMs into `~/roms` (for example with `scp`, or set up a network
  share with Samba).
- Only systems with an emulator that runs on the console are shown (Game Boy, Game Boy Color,
  NES, GBA, DS and the browser cores). Games that need a PC emulator (GameCube, Wii U, 3DS...) are skipped.

## Using it

- **Controller:** D-pad / stick to browse, A to open a cartridge, Start for the menu.
- **Menu → Turn off console** shuts it down properly (wait for the green light to stop blinking).
- **Menu → Look for new games** rescans by hand.
- **Bluetooth controllers:** pair once over SSH: `bluetoothctl`, then `scan on`,
  `pair <address>`, `trust <address>`, `connect <address>`.
- Box art: Menu → SteamGridDB needs an API key typed once (a USB keyboard helps), then art downloads
  over Wi-Fi like on the PC.

## Good to know

- Speed: GB, GBC, NES, GBA and SNES run at full speed on a CM5. DS games are the heaviest
  (3D games may run below full speed in the browser); a native DS player is the next step
  for the console version.
- Turning on shows the Cartridge Shelf logo with a blinking power light and plays a short chime.
  The chime can be turned off with `sudo systemctl disable cartridge-chime`.
- The 3D shelf uses lighter settings on the console (no anti-aliasing, smaller shadows) to keep it smooth.
- Logs: `journalctl -u cartridge-shelf -u cartridge-kiosk` and `~/cartridge-shelf/data/app.log`.
- Get a terminal on the TV: `Ctrl+Alt+F2` (log in there), `Ctrl+Alt+F1` goes back to the shelf.
- Undo everything: `sudo systemctl disable --now cartridge-kiosk cartridge-shelf`, then
  `sudo systemctl enable getty@tty1` and restore `/boot/firmware/cmdline.txt.before-cartridge-shelf`.
