# Cartridge Pocket: build plan

The handheld is built in stages. Each stage proves one thing before money goes into the next.

| Stage | What | Proves | Cost (approx.) |
|---|---|---|---|
| **1. Desk prototype** | Pi 5 + Waveshare screen on the desk, running Cartridge OS | Software, screen, speed, emulators at 640 × 480 | ~€200 |
| 2. Breadboard controls | Buttons, sticks, amp and speaker on a breadboard on the Pi's header | GPIO map, button driver, sticks, audio | ~€40 |
| 3. Shell test print | First shell print with dummy boards inside | Size, grip, button reach, fit | ~€30–60 |
| 4. Main board | KiCad layout of [MAINBOARD.md](MAINBOARD.md), order from JLCPCB | The real electronics | ~€60–120 for 5 |
| 5. Assembly | Everything in the shell, battery, charging | A working handheld | battery samples on quote |

## Stage 1: desk prototype parts (checked 2026-12-20)

| Part | Shop | Price | Stock |
|---|---|---|---|
| [Raspberry Pi 5 4GB](https://www.raspberrystore.nl/PrestaShop/en/Raspberry_pi_5/507-raspberry-pi-5-4gb-5056561803319.html) | Raspberry Store (NL, approved reseller) | €124.95 | In stock |
| [Active Cooler for the Raspberry Pi 5](https://www.raspberrystore.nl/PrestaShop/en/Raspberry_pi_5/510-active-cooler-voor-de-raspberry-pi-5-5056561803357.html) | Raspberry Store | €5.95 | In stock |
| [Raspberry Pi 27W USB-C power supply (EU)](https://www.raspberrystore.nl/PrestaShop/en/Raspberry_pi_5/524-raspberry-pi-27w-usb-c-power-supply-zwart-eu-voor-raspberry-pi-5-5056561803418.html) | Raspberry Store | €12.95 | In stock |
| [Micro-HDMI to HDMI cable, 0.2 m](https://www.raspberrystore.nl/PrestaShop/en/kabels/237-micro-hdmi-naar-hdmi-contrastekker-zwart-02m-5412810325542.html) | Raspberry Store | €4.95 | Listed (desk use; the handheld gets a flat flexible cable later) |
| [Waveshare 5.5" 2K IPS touch LCD, 2560 × 1440, HDMI](https://www.waveshare.com/5.5inch-1440x2560-lcd.htm) (choose the version without case) | Waveshare (ships from China) | $64.99 + shipping and import VAT | Listed; no EU stock found yet |
| microSD card, 64 GB, A2 class | any | ~€10 | (you may already have one) |

The Raspberry Store is closed from 24 December to 5 January.

Total: about **€149** at the Raspberry Store plus about **€62** for the screen, so roughly **€210** plus shipping and VAT on the screen.

When the screen arrives, check the box for its USB cable (touch goes over USB) and its power cable.

(The 3.5" and official 5" screens from earlier designs are no longer needed: v0.4 uses the Waveshare 5.5" 2K LCD.)

## Stage 1: steps

1. Flash **Raspberry Pi OS (64-bit)** to the microSD with Raspberry Pi Imager.
2. Fit the Active Cooler. Bolt the Pi to the screen's back, connect the micro-HDMI cable (Pi HDMI0 to the screen),
   the screen's USB touch cable to a Pi USB port, and the screen's power, following Waveshare's wiki for the
   5.5inch 1440×2560 LCD. Rotate to landscape (2560 × 1440) in the display settings.
3. Install Cartridge OS from the `pi-console` branch (`pi/install.sh`).
4. Test with a USB or Bluetooth gamepad for now:
   - the 3D shelf on the 2K screen: rendering at 1280 × 720 and scaling up, versus full 2560 × 1440,
   - emulators from Game Boy up to N64 and DS,
   - power draw with a USB-C power meter, to confirm the 3 A boost and the battery life estimate.

## Stage 2 preview (order later)

Breakout boards that match the main board chips, so the same Linux drivers and GPIO map work before the PCB exists:
Adafruit MAX98357A amp + a small speaker, an ADS1015 breakout + two thumbstick modules, tactile buttons,
a breadboard and jumper wires.
