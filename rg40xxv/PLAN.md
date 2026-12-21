# Cartridge Shelf OS for the Anbernic RG40XX V

Our own operating system for a bought handheld: it turns on straight into the Cartridge Shelf, with our
boot logo and chime, games from the microSD card, no EmulationStation / RetroArch menus.

**Console:** Anbernic RG40XX V. Allwinner H700 (4× Cortex-A53 1.5 GHz, Mali-G31 MP2), 1 GB LPDDR4,
4" 640×480 IPS, 2 microSD slots, Wi-Fi 5 + BT 4.2 (Realtek RTL8821CS), mini-HDMI, 1 stick, 3200 mAh.
Bought from Gamesellers.nl (€84.95, without card) or RetroGear (€89.95). No internal storage: whatever is on
the microSD *is* the OS, so nothing on the console is ever overwritten.

## Approach (decided 2026-12-21)

Keep what the ROCKNIX project has already made work on this console, replace everything the user sees.

| Layer | From | Why |
|---|---|---|
| U-Boot (mainline v2026.01, DDR4 build, written at 8 KiB) | ROCKNIX H700 release image | Tested on the RG40XX V |
| Kernel 7.3 (`KERNEL` on the FAT partition, initramfs built in) + modules + firmware + `dtb.img` | ROCKNIX H700 release image | Panel, joypad, sound, Wi-Fi, battery, HDMI all patched and working |
| **`SYSTEM` (the whole root filesystem)** | **ours**: Debian trixie arm64, built with mmdebstrap | apt packages: Mesa/Panfrost, Wayland, a browser engine, PipeWire |
| UI | **ours**: Cartridge Shelf backend (Rust, aarch64) + the shelf in a lightweight web view (cage + WPE/cog), our emulators | Same program as the PC and Pi console |

ROCKNIX's boot is simple enough to make this work (read from their source, `next` branch):
`extlinux.conf` → `KERNEL` → its initramfs mounts `/flash/SYSTEM` (a squashfs) read-only, mounts
`/storage` (second partition, grown on first boot), then `switch_root` to `/usr/lib/systemd/systemd`.
A Debian squashfs with systemd at that path, empty `/flash` and `/storage`, the kernel modules at
`/usr/lib/modules/<ver>` and `/usr/lib/kernel-overlays/base/lib/modules/<ver>`, and the firmware,
should boot. Writable state (`/etc`, `/var`, settings, saves) lives on `/storage` through overlay mounts.

Rejected for now:
- ROCKNIX + our app through its autostart hooks: fast to try, but no package manager, so no browser
  engine; still ROCKNIX's boot and branding.
- Building inside the ROCKNIX build system: hours-long builds that don't fit free CI, and every
  dependency (a browser engine especially) must be ported to their package format.

## Build (GitHub Actions, no Linux needed on the PC)

Workflow `rg40xxv-image`: on a push to the branch, an `ubuntu` runner
1. downloads the latest ROCKNIX H700 (DDR4) release image, takes its FAT partition (U-Boot, `KERNEL`,
   device trees, `extlinux`) and extracts the matching kernel modules and firmware from its `SYSTEM`;
2. builds the Debian rootfs with mmdebstrap (arm64 through qemu-user): systemd, cage, cog/WPE,
   mesa (panfrost), pipewire, bluez, wpasupplicant/iwd, plymouth, zram, our units;
3. cross-builds the Cartridge Shelf backend for aarch64 and copies the app;
4. adds the H700 hardware helpers ported from ROCKNIX (battery, volume/brightness keys, Wi-Fi re-probe,
   suspend), uses `panfrost` (blacklists `mali_kbase`);
5. squashes it into `SYSTEM`, sets `dtb.img` to `sun50i-h700-anbernic-rg40xx-v.dtb`, assembles the
   card image and uploads `cartridge-shelf-rg40xxv.img.gz`.

You flash that file to a microSD with Raspberry Pi Imager or balenaEtcher, put it in the console, done.

## Performance plan

1 GB RAM, four A53 cores. Estimates (to measure on the console):
- kernel + minimal Debian + cage ≈ 150–200 MB; WPE/cog ≈ 150–250 MB; Chromium 300–500 MB. WPE first,
  zram swap on.
- The 3D shelf at 640×480 on Mali-G31 with Panfrost: expected to be fine; a "lite" shelf mode if not.
- Games: our Rust cores run natively (as on the Pocket), launched full screen by the backend
  (SDL2 on KMS/Wayland) rather than inside the web view: Game Boy, GBC, NES, GBA, SNES at full speed;
  PS1 likely; DS at the limit.

## Steps

1. Build pipeline that produces a booting image (Debian + our splash + a shell on screen). *Before the
   console arrives.*
2. Shelf in the web view, controller input (joypad → Gamepad API), Wi-Fi setup screen, power menu.
3. Native game runner for our cores; save states / saves on `/storage`.
4. Hardware polish: battery %, sleep, brightness/volume keys, HDMI out, LED.
5. Updates: a new `SYSTEM` file copied to the card (or an over-Wi-Fi update later).

## First day with the console

1. Flash the plain ROCKNIX H700 image once, to check the console and its panel revision work (v1/v2 panel
   device trees exist; ROCKNIX's update script picks by `rocknix-dt-id`).
2. Then flash our image. A USB-C serial adapter is not needed; if it doesn't boot, ROCKNIX's
   `systemd.debug_shell` and our logs on the FAT partition tell us why.

`rg40xxv.dts` in this folder is ROCKNIX's device tree for the console (reference).
