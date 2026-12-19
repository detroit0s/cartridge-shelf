# Cartridge Pocket: main board design (v0.2)

v0.2 moves to a vertical handheld with a back grip, inspired by the clear vertical handhelds
from RG35XX-style makers. It keeps our own shell shape, colours and Cartridge logo.
- a **grip on the back of the lower half** (the shell goes from 25 mm thick at the top to 35 mm at the grip),
- **four shoulder buttons on the back**, above the grip (L1/R1 inside, L2/R2 outside),
- **two analog sticks** under the D-pad and A/B/X/Y (with L3/R3 click),
- **USB-C, two LEDs and a 3.5 mm headphone jack on the top edge**,
- **power and volume on the right side**.

The main board sits in the lower half, under the screen. It replaces the CM5 IO board (desk only)
and every loose module (IP5328P board, Adafruit amp, Pico).

Status: **first schematic draft in [kicad/](kicad/README.md)** (KiCad 10, 0 ERC errors, values marked CHECK still
to confirm). No PCB layout yet.

## Shell

| Zone | Size | Holds |
|---|---|---|
| Top half (screen) | 86 wide, 25 mm thick | Screen; battery behind it; the 4 rear shoulder buttons above the grip |
| Bottom half (grip) | 86 wide, 35 mm thick, rounded back | Main board, CM5 with the **official CM5 Cooler** (12.7 mm now fits), speaker |
| Overall | 86 × 135 × 25–35 mm | Clear resin, 2 mm walls |

The grip's three back grooves are **air vents** over the cooler. The speaker fires out of a slot in the bottom edge.

## Boards

| Board | Size | Layers | Holds |
|---|---|---|---|
| Main board | 80 × 62 × 1.6 mm | 4 (CM5 high-speed lines need a ground plane) | CM5 sockets, power, audio, face buttons, sticks, microSD, side buttons, display connector |
| Top board | 70 × 10 × 1.0 mm | 2 | USB-C, headphone jack, charge and activity LEDs; 16-pin FPC plus 2 power wires to the main board |
| Rear shoulder boards (×2) | 16 × 16 × 0.8 mm | 2 | Two low-profile (1.6 mm) tactile switches each (L1+L2, R1+R2), screwed to the inside of the back shell behind the battery; wired to the main board |

Finish: **ENIG (gold)**. The face buttons press carbon-coated silicone pads onto gold
pads printed on the board (like commercial handhelds), so bare copper would corrode.

## Block diagram

```
USB-C (top board) ──► BQ25895 charger ──► SYS 3.5–4.4 V ──► TPS61089 boost ──► 5.1 V / 3 A ──┬─► CM5 (5V in)
  │                      │   ▲                                ▲ EN (soft latch)           ├─► MAX98357A amp ─► speaker 4 Ω
  │                      │   └── LiPo 3500 mAh (JST-PH)       │                           └─► TLV62569 ─► 3.3 V ─► display FPC
  │                      └── I2C ── MAX17048 fuel gauge       power button + GPIO4 hold
  └── USB 2.0 D+/D- ──► CM5 USB2 (flashing, gadget mode)

CM5 ── DSI1 (2 lanes) + I2C ──► 22-pin FPC ──► Waveshare 3.5" DSI LCD (E)
CM5 ── SD interface ──► microSD push-push socket (CM5 Lite boots from it)
CM5 ── GPIO ──► D-pad, A/B/X/Y, Start/Select/Home, volume, power hold, interrupts
CM5 ── I2C1 ──► PCAL6408A expander (L1, L2, R1, R2, L3, R3, headphone detect)
CM5 ── I2C1 ──► ADS1015 ADC (2 sticks × 2 axes)
CM5 ── I2S (GPIO18/19/21) ──┬─► MAX98357A (speaker)
                            └─► PCM5102A DAC ──► 3.5 mm jack (top board)
```

## Power

| Block | Part | Why |
|---|---|---|
| USB-C input | USB-C receptacle (16-pin, mid-mount) on the top board, 5.1 kΩ on CC1/CC2 | Sink-only, any USB-C charger gives 5 V. VBUS and GND reach the main board through 2 wires (up to 3 A), the rest through the FPC |
| Charger + power path | **TI BQ25895** (QFN-24, I2C) | Runs the console from USB while charging; charge current set over I2C; reports battery voltage |
| Charge current | 1.75 A (0.5 C for 3500 mAh; the pack allows 2 A), input limit 3 A | Full charge in about 2.5 h |
| 5 V boost | **TI TPS61089** (7 A switch, VQFN-11) + 1 µH inductor (≥ 7 A sat.) | CM5 needs 5 V and up to ~3 A peaks; a 3.7 V cell needs a strong boost. (Was TPS61088; the TPS61089 is the same family, smaller, in KiCad's library, and 7 A covers the ~5 A battery-side peak) |
| 5 V load switch | P-MOSFET (Si2333DDS, ≤ 40 mΩ) driven by PWR_EN | A boost converter passes the battery voltage through when it's off, so the CM5 would see ~3.7 V. The switch cuts the 5 V rail completely |
| 3.3 V for display | **TI TLV62569** buck (2 A) from 5 V | The display is powered through the FPC's 3.3 V pins; CM5's own 3.3 V output is too weak for the backlight |
| Fuel gauge | **Analog Devices MAX17048** (I2C) | Accurate battery % for the Cartridge OS status bar |
| Battery | **LP905456, 3.7 V 3500 mAh (12.95 Wh), 9.0 × 54 × 56 mm**, with protection circuit (PCM), 3 A max continuous discharge | Behind the screen, away from the hot CM5. Ask the seller for a JST PHR-2 lead instead of the default JST SYR-02T |

### Soft power switch

The **power button is on the right side**, momentary.

1. Off: PWR_EN is pulled low, so the TPS61089 and the 5 V load switch are off and nothing draws power except the charger's
   quiescent current (µA).
2. Press: the button pulls EN high through a diode, so the boost starts and the CM5 boots.
3. Boot: Linux sets **GPIO4 (POWER_HOLD)** high through a second diode, so the board stays on after release
   (`gpio-poweroff` overlay).
4. Press while on: the button also drives the CM5 **PWR_BUT** pin (through a transistor), so the CM5 does a clean
   shutdown, then releases GPIO4, and the board turns off.
5. Hold 10 s: a forced cut, through the BQ25895 ship mode over I2C or a hardware timer (to decide in schematic).

### Battery life and heat

The system uses roughly 3.5–5 W while playing (CM5 2.5–4 W, screen ~0.8 W, audio ~0.3 W).
The LP905456 holds 12.95 Wh, or about 11 Wh after boost losses. That gives **about 2.2–3.1 hours**
(the Adafruit 2500 mAh cell gave 1.5–2.2 h).

Current limit: the pack is rated for 3 A continuous. A full-load CM5 peak (~9 W) pulls about 3 A from
the cell, so set the TPS61089 current limit (ILIM resistor) to keep battery current at or below 3 A.

Fit: the pack sits as far forward as the screen allows (front face at z +1.9 mm, 0.5 mm behind the
screen board's chips; back face at z −7.1 mm). That leaves a 3.4 mm gap in front of the back wall for the
rear shoulder boards (0.8 mm board + 1.6 mm low-profile switches), which can then overlap the battery.
In y it runs from +2.5 to +58.5 mm (shell centre), just under the top board.

Where to get it: [lithium-polymer-akkus.de, LP905456](https://www.lithium-polymer-akkus.de/lipo-akku-pack-lp905456-3-7v-3500mah-12-95wh-mit-pcm-jst-anschluss-syr-02t-syr-02ty/)
(the German site of a Chinese manufacturer: price on quote, samples from 5 pieces). A bigger option from the
same maker is the **LP925857, 3900 mAh, 9.2 × 58 × 57 mm**, which also fits with the same stacking.

The grip is used for **cooling**, not for the battery: a LiPo pressed against a CM5 heatsink would
run hot, and that shortens its life and is unsafe. With the official cooler and vents, the CM5 should
throttle much less than with a thin heatsink.

Ways to stretch it further:
- CPU frequency capping for 8/16-bit systems (Cartridge OS can set a profile per system),
- lower screen brightness by default.

## Display

- **22-pin 0.5 mm FPC connector** (the same pinout as Raspberry Pi 5 and the CM5 IO board "DISP" port), so the
  Waveshare 3.5" DSI LCD (E) cable plugs straight in.
- CM5 **DSI1, 2 data lanes + clock**: 100 Ω differential pairs, length-matched, on the inner ground plane.
  Copy the routing rules from the CM5 IO board.
- Touch I2C on the same FPC, wired the way the CM5 IO board wires its DISP connector.
- On the **front** side, top edge, centre (clear of the D-pad).

## Audio

- **MAX98357A** as a bare chip (QFN-16, 3 × 3 mm): I2S from GPIO18 (BCLK), GPIO19 (LRCLK), GPIO21 (DIN).
  Powered from 5.1 V, so 3.2 W into the 4 Ω PUI AS04004PO-2-R speaker in the bottom of the grip.
- **TI PCM5102A** DAC on the same I2S lines for the **3.5 mm headphone jack** on the top edge.
  The jack's detect switch goes to the expander: plugging in headphones mutes the speaker (amp SD_MODE on GPIO9)
  and unmutes the DAC (XSMT on GPIO23).
- Bluetooth headphones also work (built into the CM5).

## Controls

Face buttons use gold interdigitated pads with silicone domes: no parts, the dome is the
button. Side and rear buttons are small tactile switches.

Positions are in mm from the main board centre (front side). The board centre is 34 mm below the shell centre.

| Button | Type | Position |
|---|---|---|
| D-pad (4 directions) | 4 pads under one cross | (-23, 16) |
| A / B / X / Y | 4 pads, 9 mm domes, diamond | A (32, 16), B (23, 7), X (23, 25), Y (14, 16) |
| Home (Cartridge menu) | 1 pad, 6 mm dome | (0, 22) |
| Select / Start | 2 pads, pill domes, angled | (-7, 3), (7, 3) |
| Left / right analog stick | stick modules with click (L3 / R3), soldered on the front | (-21, -16), (21, -16) |
| Power / Volume + / Volume − | side tactile switches, right edge | (40, 26), (40, 16), (40, 6) |
| L1 / R1 | tactile switches on the rear shoulder boards, inner | back of shell, x ∓28.5, y +26 from shell centre |
| L2 / R2 | same boards, outer | back of shell, x ∓36.5, y +26 |

**Decided (2026-12-19):** keep all buttons; shoulder buttons on the back above the grip; add two analog sticks.
GBA and SNES use L1/R1; PS1 needs L2/R2 and the sticks; N64, DS and PSP-era games use the sticks too.

The CM5 has no analog inputs, so the sticks go through a **TI ADS1015** (12-bit, 4-channel I2C ADC).
The CM5's GPIO pins are all used, so L1, L2, R1, R2, L3, R3 and the headphone detect go through an
**NXP PCAL6408A** (8-bit I2C expander) with its interrupt on GPIO22. Linux sees one gamepad
(`gpio-keys` + `pca953x` + an `ads1015`-based joystick driver).

## GPIO map (CM5, BCM numbering)

| GPIO | Use | GPIO | Use |
|---|---|---|---|
| 0 / 1 | Display touch I2C (as CM5 IO board) | 14 / 15 | Debug UART (test pads) |
| 2 / 3 | I2C1: BQ25895, MAX17048, PCAL6408A, ADS1015 | 16 | A |
| 4 | POWER_HOLD | 17 | Y |
| 5 | Up | 18 / 19 / 21 | I2S to MAX98357A and PCM5102A |
| 6 | Down | 20 | B |
| 7 | Volume − | 22 | Expander INT (L1, L2, R1, R2, L3, R3, headphone detect) |
| 8 | Volume + | 23 | PCM5102A XSMT (headphone mute) |
| 9 | Amp SD_MODE (speaker mute) | 24 | Start |
| 10 | Charger INT | 25 | Select |
| 11 | Fuel gauge ALRT | 26 | Right |
| 12 | X | 27 | Home |
| 13 | Left | | |

All buttons are active-low with internal pull-ups. No RP2040 is needed.

## Other

- **microSD**: push-push socket on the CM5 SD interface, right edge so the card slides out the side.
- **USB-C data**: D+/D- go to CM5 USB2, used for flashing and as a USB gadget (copy ROMs from a PC).
  nRPIBOOT is a test pad.
- **LEDs on the top edge**: charge (BQ25895 STAT) and activity (CM5 LED pin).
- **Test points**: 5V, 3V3, SYS, BAT, GND, UART TX/RX, nRPIBOOT, EN.

## Placement (main board)

| Part | Side | Position (mm from board centre) | Notes |
|---|---|---|---|
| CM5 (2 × Amphenol 10164227-1001A1RLF) | back | (0, 10), 55 × 40 | Same sockets as the CM5 IO board; official cooler faces the grip vents |
| Power section (BQ25895, TPS61089, inductors) | back | (-22, -17), 32 × 14 | Short, wide traces; thermal vias; power wires from the top board land here |
| MAX98357A | back | (-3, -13) | Speaker wires to pads next to it |
| PCM5102A | back | (8, -13) | |
| ADS1015 | back | (16, -13) | Short traces to the stick modules |
| PCAL6408A | back | (-34, -2) | Rear shoulder board wires land next to it |
| microSD socket | back | (35, 10), right edge | |
| Battery JST-PH | back | (-35, 27), top edge | Battery sits above, behind the screen |
| MAX17048 | back | (-33, 18) | Next to the battery connector |
| Top board FPC (16-pin) | back | (35, 27), top edge | Runs up past the battery's right side |
| Display FPC (22-pin) | front | (0, 29), top edge | |
| TLV62569 (3.3 V) | front | (-10, 29) | Next to the display FPC |
| Mounting holes (M2) | — | (±38, -6), (-36, -28) | Match the shell's screw posts |

## Main parts list

| Part | Manufacturer number | Qty |
|---|---|---|
| CM5 board-to-board connector | Amphenol 10164227-1001A1RLF (as CM5 IO board) | 2 |
| Charger | TI BQ25895RTWR | 1 |
| Boost | TI TPS61089RNRR | 1 |
| 5 V load switch | Vishay Si2333DDS + 2N7002 driver | 1 + 1 |
| microSD power switch | Richtek RT9742GGJ5 (as CM5 IO board) | 1 |
| 3.3 V buck | TI TLV62569DBVR | 1 |
| Fuel gauge | Analog Devices MAX17048G+T10 | 1 |
| Speaker amplifier | Analog Devices MAX98357AETE+T | 1 |
| Headphone DAC | TI PCM5102APWR | 1 |
| Stick ADC | TI ADS1015IDGSR | 1 |
| Button expander | NXP PCAL6408AHKX | 1 |
| Analog sticks | thumbstick modules with click (Hall-effect preferred, so they don't drift) | 2 |
| 3.5 mm jack | 4-pole, SMD, with detect switch | 1 |
| CM5 cooler | Raspberry Pi Cooler for CM5 (56 × 41 × 12.7 mm) | 1 |
| Display connector | 22-pin 0.5 mm FPC, bottom contact | 1 |
| Top board connector | 16-pin 0.5 mm FPC | 2 |
| microSD socket | push-push, top mount | 1 |
| USB-C | 16-pin receptacle, mid-mount | 1 |
| Battery connector | JST S2B-PH-SM4-TB | 1 |
| Tactile switches | side-mount (power, volume ×2), rear boards (L1, L2, R1, R2) | 7 |
| Inductors, caps, resistors, diodes | from the TI reference designs | — |

Rough cost at JLCPCB for 5 sets of boards, 4-layer ENIG with back-side assembly: roughly **€100–180 total**,
before the CM5. This is an estimate; get a real quote once the KiCad files exist.

## To verify before ordering

- CM5 pin numbers for PWR_BUT, DSI1, SD and USB2 against the official CM5 datasheet and IO board schematic.
- Waveshare 3.5" (E) current draw on the FPC 3.3 V pins (backlight).
- Real CM5 power draw while playing, to confirm the 3 A boost and the battery life estimate.
- Exact stick module (size, height, Hall or potentiometer) before fixing the face layout.
- Silicone dome sizes, to be ordered with the shell (or reused from a generic handheld repair kit).
