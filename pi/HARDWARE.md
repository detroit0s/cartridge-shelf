# Building the Cartridge Shelf console

A plan for the hardware, from a first working prototype to your own console. Prices are in US
dollars from late 2026 and change often (Raspberry Pi raised prices several times in 2026), so
check a reseller before buying.

## Stage 1: prototype (get it working on the TV)

Easiest: the **official CM5 Development Kit** (about **$190–200**). It contains everything:
a CM5 (4 GB RAM, 32 GB eMMC, Wi-Fi/Bluetooth), the IO Board inside its case, the cooler,
the Wi-Fi antenna, the 27 W power supply and cables.

Or buy the parts:

| Part | Pick | Approx. price | Why |
|---|---|---|---|
| Compute Module 5 | **4 GB RAM, 32 GB eMMC, with wireless** | $125–140 | 4 GB is plenty (Chromium, the shelf and a DS game together stay well under 2 GB). eMMC = no SD card. Wireless for Bluetooth controllers and downloading box art. |
| Carrier board | Official **CM5 IO Board** | ~$20–50 | HDMI, USB, power button, fan header. Lets you build and test before designing your own. |
| Cooling | Official **CM5 Cooler** (or a fan on the IO board's header) | ~$5–10 | The CM5 slows down when hot; long 3D sessions need it. |
| Power | Official **27 W USB-C** supply (5 V 5 A) | ~$12 | Weaker phone chargers cause slowdowns and USB problems. |
| Antenna | The CM5 antenna kit | ~$5 | Only if your board/case blocks the signal (a metal case does). |
| Controllers | Any USB or Bluetooth pad (8BitDo, Xbox, PlayStation, Switch Pro) | – | All work in the shelf and the games. |
| Game sticks | Small USB sticks | – | These become your "cartridges" (see below). |
| Cable | HDMI (the IO Board has full-size HDMI) | – | |

Then follow [README.md](README.md) to install the console software.

## Stage 2: your own console

### What the board needs

The CM5 does the computing; the carrier board you design only connects things. Raspberry Pi
publishes the **CM5 IO Board design files (KiCad)**, so the usual way is to start from those and
remove what you don't need.

| Feature | How | Notes |
|---|---|---|
| Power in | USB-C, 5 V 5 A (USB-PD) | Copy the IO board's power section. |
| Power button | CM5 `PWR_BUT` pin | Works like the Pi 5 button: press to turn on, press again for a clean shutdown (the shelf's menu does the same). |
| Status light | CM5 `LED_PWR` / `LED_ACT` pins, or a GPIO | Red = standby, green = on, blinking = busy. |
| Video | 1 × HDMI | Copy from the IO board (it needs careful routing). |
| Sound | Over HDMI | The CM5 has no headphone output. For a headphone jack, add an I2S DAC chip (e.g. PCM5102A). |
| Controllers | 2–4 × USB-A on the front | USB 2 is enough for pads. |
| "Cartridge slot" | 1 × USB-A on top, recessed | See below. |
| Wireless | CM5 with radio + its antenna (U.FL) | Put the antenna near a plastic part of the case. |
| Cooling | Fan header (CM5 `FAN_PWM` / tach) + small 5 V fan | Or a passive heatsink with good vents. |
| Storage | eMMC on the CM5 | Optional: an SD or M.2 slot for a big game library. |
| Updates | A USB-C port in "boot" mode (`nRPIBOOT` jumper/button) | Needed to reflash the eMMC from a PC. |

Not needed: camera/display connectors, PCIe (unless you want M.2), Ethernet (optional).

### Real cartridges (decided 2026-12-20)

The console gets **slots for original Nintendo cartridges: Game Boy / GBA, NES, SNES and N64**. A small
cartridge board with an RP2350 microcontroller reads the cartridge, the game appears on the shelf, and saves
are written back to the cartridge. Design: [CARTRIDGE_READER.md](CARTRIDGE_READER.md).

The earlier idea, USB sticks inside 3D-printed cartridge shells, still works for games you have as files.

### Decisions so far (2026-12-20)

- **Brain:** Raspberry Pi **CM5** (the 2GB Lite with Wi-Fi, CM5102000, was the pick for the handheld; for the
  console 4 GB with eMMC is still an option, see stage 1).
- **Our own controller**, designed in-house (sticks, D-pad, A/B/X/Y, shoulders, Start/Select, Home), to be designed.
- **Cartridge slots** for Game Boy / GBA, NES, SNES and N64.
- The handheld ([handheld/](handheld/)) continues in parallel as its own project.

### Case

- 3D-print it (PLA or PETG). Design it in Fusion 360, Onshape or FreeCAD around the carrier board.
- Leave air in and out around the CM5 cooler; keep the Wi-Fi antenna away from metal.
- Front: power button, LED, controller ports. Top: cartridge slot. Back: HDMI, power.
- Rubber feet; screw bosses for the board; a flap over the boot/update port.

### Order of work

1. Development Kit → install the software → play on the TV (stage 1).
2. Design the case around the IO Board, and print cartridge shells for USB sticks.
3. Design your own carrier board (KiCad, starting from the IO Board files) and order a few from a
   PCB maker (JLCPCB, PCBWay). HDMI and power are the tricky parts; review them carefully.
4. Final case around your board.
