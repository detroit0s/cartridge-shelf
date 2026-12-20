# Cartridge Pocket: build plan

The handheld is built in stages. Each stage proves one thing before money goes into the next.

| Stage | What | Proves | Cost (approx.) |
|---|---|---|---|
| **1. Desk prototype** | CM5 on the official CM5 IO Board + Waveshare screen on the desk, running Cartridge OS | Software, screen, speed, 2 GB RAM, temperature | ~€215 |
| 2. Breadboard controls | Buttons, sticks, amp and speaker on a breadboard on the IO board's 40-pin header | GPIO map, button driver, sticks, audio | ~€40 |
| 3. Shell test print | First shell print with dummy boards inside | Size, grip, button reach, fit | ~€30–60 |
| 4. Boards | KiCad layout of [MAINBOARD.md](MAINBOARD.md) (4-layer CM5 carrier + grip/top boards), order from JLCPCB | The real electronics | ~€80–150 for 5 sets |
| 5. Assembly | The CM5 moves from the IO board to our carrier; everything in the shell | A working handheld | batteries ~€5 |

The desk prototype uses the **same CM5** that goes into the handheld later. The official IO board stays useful
afterwards for flashing and testing.

## Stage 1: desk prototype parts (v0.5, CM5)

| Part | Shop | Price | Note |
|---|---|---|---|
| Raspberry Pi **CM5 2GB Lite, Wi-Fi** (CM5102000; 2 GB RAM, 0 GB eMMC, Wi-Fi) | Dutch shop | €91.99 | Choose 2 GB / 0 GB / Wi-Fi "b/g/n/ac" |
| Raspberry Pi **CM5 IO Board** | Raspberry Store or any approved reseller | ~€25 (est.) | Desk carrier: full-size HDMI, USB, microSD slot, fan header, 40-pin header |
| Heatsink for the CM5 (e.g. the official CM5 Cooler) | approved reseller | ~€6 (est.) | |
| [Raspberry Pi 27W USB-C power supply (EU)](https://www.raspberrystore.nl/PrestaShop/en/Raspberry_pi_5/524-raspberry-pi-27w-usb-c-power-supply-zwart-eu-voor-raspberry-pi-5-5056561803418.html) | Raspberry Store | €12.95 | Powers the IO board |
| Short HDMI cable (full-size both ends) | any | ~€5 (est.) | The IO board has full-size HDMI |
| [Waveshare 5.5" 2K IPS touch LCD, 2560 × 1440, HDMI](https://www.waveshare.com/5.5inch-1440x2560-lcd.htm) (choose the version without case) | Waveshare (ships from China) | $64.99 + shipping and import VAT | |
| microSD card, 64 GB, A2 class | any | ~€10 | The Lite module boots from it |

Total: roughly **€215** plus shipping and VAT on the screen. Prices marked "est." still need checking in the shop.
The Raspberry Store is closed from 24 December to 5 January.

(v0.4 used a Raspberry Pi 5 4GB, its Active Cooler and a micro-HDMI cable instead; those are no longer needed.)

## Stage 1: steps

1. Fit the CM5 on the IO board (press both connectors down evenly) and the heatsink.
2. Flash **Raspberry Pi OS (64-bit)** to the microSD with Raspberry Pi Imager.
3. Connect the screen with the HDMI cable (HDMI0), its USB touch cable to an IO board USB port, and its power,
   following Waveshare's wiki for the 5.5inch 1440×2560 LCD. Rotate to landscape (2560 × 1440).
4. Install Cartridge OS from the `pi-console` branch (`pi/install.sh`).
5. Test with a USB or Bluetooth gamepad for now:
   - the 3D shelf on the 2K screen: rendering at 1280 × 720 and scaling up, versus full 2560 × 1440,
   - emulators from Game Boy up to N64, DS and PSP, **watching memory use on 2 GB** (`free -h`),
   - CPU temperature under load with just a heatsink, then with a fan (`vcgencmd measure_temp`),
   - power draw with a USB-C power meter, to confirm the 3 A boost and the battery life estimate.

## Stage 2 preview (order later)

Breakout boards that match the main board chips, so the same Linux drivers and GPIO map work before the PCB exists:
Adafruit MAX98357A amp + a small speaker, an ADS1015 breakout + two thumbstick modules, tactile buttons,
a breadboard and jumper wires. They plug into the CM5 IO board's 40-pin header.
