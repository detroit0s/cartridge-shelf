# Cartridge Pocket: main board design

## v0.5 (2026-12-20): Compute Module 5 2GB Lite instead of the Pi 5

**Same shape, screen, batteries and controls as v0.4 below; the brain changes.** A **Raspberry Pi CM5 2GB Lite
with Wi-Fi (CM5102000, €91.99)** plugs into our own **carrier board** behind the screen, instead of a full
Raspberry Pi 5 4GB (€124.95). The GPIO map is unchanged, so the power, audio and controls circuits stay as they are.

| | v0.4 (Pi 5 4GB) | v0.5 (CM5 2GB Lite) |
|---|---|---|
| Brain | Pi 5 board, 85 × 56 mm, USB-A/Ethernet desoldered | CM5 module, 55 × 40 mm, on 2 × 100-pin Hirose DF40 connectors (1.5 mm mated) |
| RAM | 4 GB | 2 GB: enough for everything up to PSP; Cartridge Shelf frees its covers while a game runs |
| Storage | microSD on the Pi (inside the shell) | **microSD on our carrier**, push-push slot reachable from the bottom edge |
| Screen link | Micro-HDMI port + flat cable looped round the Pi | **HDMI traces on the carrier** to a 20-pin FPC, flat cable to the screen's HDMI socket |
| Touch + screen power | Wires soldered to a Pi USB pad | JST SH 4-pin from the carrier (CM5 USB 2.0 + 5 V) to the screen's micro-USB |
| Link to our boards | 40-pin ribbon + 5 V wires | Flat cables between carrier, grip and top boards (no ribbon) |
| Power button | Pi 5 J2 pads | CM5 PWR_BUT pin |
| Cooling | Active Cooler (fan) | Low-profile heatsink + 5 V blower on the CM5's fan header (PWM + tach) |
| Carrier PCB | — | **4 layers** (controlled impedance for HDMI and USB) |

**Thickness stays ~26 mm for now.** The 18650 cells set the grips (32 mm), and with a fan the centre stack
(screen 8.7 + carrier + module + heatsink/fan) is about the same as before. If desk tests show the CM5 stays
cool enough with a passive heat spreader, the centre can drop to ~24 mm.

**Cost:** about €15–25 cheaper per handheld than v0.4, mainly from the module (−€33) and the dropped ribbon,
partly eaten by the 4-layer carrier and the DF40 connectors.

**Risk:** the carrier is now a real high-speed board (HDMI 2K at 100 Ω differential, USB at 90 Ω).
Plan for a second board revision.

### Open points for v0.5
- Confirm in the CM5 datasheet: HDMI DDC levels and pull-ups, HOTPLUG input level, USB_OTG_ID for host mode
  (marked CHECK in the schematic).
- Pick the flat HDMI cable kit (20-pin FPC to HDMI-A plug) and match the FPC pinout.
- Pick the heatsink and blower; measure CM5 temperature in a closed test shell.
- Measure memory use of Cartridge Shelf + emulators on 2 GB (desk prototype).

---

# Previous version: v0.4 (Raspberry Pi 5 4GB)

## v0.4 (2026-12-20): horizontal, 5.5" 2K screen, two batteries

**This section replaces the vertical layout below.** The electronics (charger, boost, audio, sticks, buttons,
GPIO map) stay the same; the shape, screen, battery and board split change.

### Layout

| | |
|---|---|
| Shape | **Horizontal**, ~**206 × 88 mm** (a Switch Lite is 208 × 91), grips on both sides |
| Thickness | **~26 mm** in the centre with the Pi's USB-A and Ethernet ports removed (~33 mm if kept); grips ~32 mm |
| Screen | **Waveshare 5.5" 2K IPS touch LCD**, 1440 × 2560 used in landscape (2560 × 1440), glass 140.4 × 74.8 mm, picture 121.8 × 68.7 mm, frame only 9.3 mm left/right and 3 mm top/bottom, **8.7 mm thick** ([Waveshare, $64.99](https://www.waveshare.com/5.5inch-1440x2560-lcd.htm)). **HDMI** input and **USB** touch |
| Brain | **Raspberry Pi 5 4GB** bolted to the screen's back on M2.5 posts, Active Cooler facing the back vents. The shelf and games render at 1280 × 720 and scale up to 2K |
| Screen link | A thin flexible micro-HDMI to HDMI cable (FPC type) inside; touch on a short USB cable soldered to one of the Pi's USB port pads (the USB-A housings are removed) |
| Battery | **Two 18650 cells, 3500 mAh each** (e.g. Samsung INR18650-35E), one upright in each grip, wired in parallel: **7000 mAh, about 3.5–5 h** of play (the 5.5" 2K backlight uses more than the 5") |
| Controls | **Switch-style layout** (own button shapes): left stick on top with the D-pad below it; A/B/X/Y on top with the right stick below. Select and Start in the top inner corners. **Menu** button below the D-pad, **Home** below the right stick. L1/R1 on the top corners, L2/R2 triggers behind them |
| Top edge | USB-C (charging), 3.5 mm jack, power button, volume rocker |

### Why these choices
- **The 5.5" 2K LCD** gives a Switch Lite-sized screen in a Switch Lite footprint, sharper than the Switch Lite's
  720p, at half the price of the 5.5" AMOLED. The official 5" display was cheaper but its 16 mm frame made the
  handheld 212 × 100 mm. The glass sets the minimum width: controls must sit beyond ±70.2 mm.
- **18650 cells** because each grip is only ~33 mm wide next to the screen; a flat 54 mm pouch doesn't fit.
  18650s are cheap, easy to buy in the EU, and handle the current easily. They need a protection circuit
  (one 1S protection IC on the board, e.g. TI BQ2970) and should be bought as a **matched pair**.
- **Removing the Pi's USB-A and Ethernet ports** (desoldering, a common handheld mod) saves ~7 mm of thickness
  and ~30 g. Keeping them is possible with a 32 mm centre.

### Boards
| Board | Holds |
|---|---|
| Left grip board | Left stick, D-pad, Select, Menu, L1 switch; power section (charger, boost, load switch, fuel gauge) in front of the left cell |
| Right grip board | A/B/X/Y, right stick, Start, Home, R1 switch; audio (amp, headphone DAC), ADC, button expander in front of the right cell |

Control positions (mm from the handheld centre, front view): left stick (−84, 14), D-pad (−84, −18), Select (−76, 36),
Menu (−80, −37); A/B/X/Y centre (84, 14), right stick (84, −18), Start (76, 36), Home (80, −37).
(Home and Menu moved out from ±76 so they clear the screen corners.)
The **Menu** button uses the PCAL6408A's spare input P7 (quick save, screenshot, or the Cartridge menu).
| Top board | USB-C, headphone jack, power button, volume, charge LED |
| Link | Flat cables between the grip boards across the back of the screen; a 40-pin ribbon to the Pi; 5 V wires to the Pi and the screen's power connector |

The schematic sheets stay the same (power, audio, controls, Pi 5 connection); only the board split and
connectors change when we lay out the PCBs.

### Open points for v0.4
- On the real screen: where its HDMI, power and USB connectors sit on the back board, and the post heights.
  The Pi must sit clear of the HDMI socket (or the socket is replaced by the flat cable's own connector).
- Screen power: the 2K LCD's backlight current, to confirm the battery life estimate (probably ~1.5–2 W).
- Pick the 1S protection IC and the cell holders, and add them to the schematic.
- microSD access: the Pi's card slot ends up inside the shell, so either a small flap on the back or a
  microSD extension ribbon to the bottom edge.

---

# Previous version: v0.3 (vertical, Raspberry Pi 5)

**v0.3 (2026-12-20): the brain is a normal Raspberry Pi 5 4GB instead of a CM5.** Same chip, same speed and
software, easy to buy, and it makes our own board much simpler. The CM5 version (v0.2) stays in git history
(commit `320e2e7`) for a slimmer "v2" later.

The handheld is vertical with a back grip, in our own clear shell with the Cartridge logo:
- a **grip on the back of the lower half** (25 mm thick at the top, 35 mm at the grip); the Pi 5 sits in it,
- **L1/R1 as curved bumpers on the top corners** and **L2/R2 as contoured triggers on the back**, just above the grip,
- **two analog sticks** under the D-pad and A/B/X/Y (with L3/R3 click),
- **USB-C, a charge LED and a 3.5 mm headphone jack on the top edge**,
- **power and volume on the right side**.

Status: **schematic draft in [kicad/](kicad/README.md)** (KiCad 10, values marked CHECK still to confirm).
No PCB layout yet.

## What changed from the CM5 version

| | CM5 (v0.2) | Pi 5 (v0.3) |
|---|---|---|
| Shell width | 86 mm | **92 mm** (the Pi 5 is 85 mm plus ~2 mm of port overhang) |
| Main board | 4 layers, CM5 sockets, DSI lines, microSD, 3.3 V for the display | **2 layers possible**: buttons, sticks, audio, power. Joins the Pi through its 40-pin header |
| Display | On our board | **Straight into the Pi 5's own 22-pin display connector** (powered by the Pi) |
| microSD | On our board | On the Pi 5 (card slot faces the shell's left side) |
| Power button | CM5 PWR_BUT pin | Pi 5's **J2 power-button pads** |
| Cooling | Official CM5 Cooler | **Raspberry Pi 5 Active Cooler** (fan) in the grip, behind the vents |
| Speaker | Bottom of the grip | **Front, between the sticks** (the Pi fills the grip) |
| USB-C | Charging + data to the CM5 | Charging only (copy ROMs over Wi-Fi) |

## Shell

| Zone | Size | Holds |
|---|---|---|
| Top half (screen) | 92 wide, 25 mm thick | Screen; battery behind it; L1/R1 bumpers on the top corners; L2/R2 triggers on the back above the grip |
| Bottom half (grip) | 92 wide, 35 mm thick, rounded back | Main board (front), Raspberry Pi 5 with Active Cooler (behind it), speaker |
| Overall | 92 × 135 × 25–35 mm | Clear resin, 2 mm walls |

**Grip shape (2026-12-20):** one sculpted surface instead of a flat slab:
- a **finger ledge**: the grip rises in a smooth S-curve from y +1 to −10 mm, right under the L2/R2 triggers,
- **two palm lobes** (full 10 mm depth) with a shallow **centre valley** (7 mm) for the fingertips,
- a **rounded-square bottom** (superellipse from y −50 mm) that tucks into the base,
- **soft-touch TPU pads** with a fine diamond texture on both lobes (printed in TPU and glued in, or overmoulded later).

Checked against the Pi 5 inside: every part clears the inside of the grip wall (2 mm wall) by at least 1.3 mm
(USB-A 2.1, Ethernet 2.5, 40-pin ribbon plug 1.3, fan 5.4).

The grip's centre grooves are **air vents** for the Active Cooler's fan. The microSD slot and the Pi's
USB-A/Ethernet ports face the shell sides; only the microSD gets an opening.

## Stack in the grip (front to back)

1. Face buttons and sticks (through the front shell).
2. **Main board** (80 × 62 mm), components on its back.
3. **Raspberry Pi 5**, components side facing **back** toward the grip, so the fan and the tall ports
   use the grip's depth. Its 40-pin header points back.
4. A short **40-pin ribbon (2.54 mm)** wraps around the Pi's top edge from the header to a 40-pin socket on the
   back of the main board. It carries signals only.
5. **5 V power** goes to the Pi through two separate 0.5 mm² wires soldered to header pins 2/4 and 6 (a ribbon's
   thin wires can't carry 3 A).

Depth: Pi board front face at z 0, ports reach z −17.6 mm, grip inner wall at about −20.5 mm. It fits with
the USB-A and Ethernet ports left on. Removing them (a common handheld mod) saves ~30 g and leaves more air
for the fan, but isn't required.

## Boards

| Board | Size | Layers | Holds |
|---|---|---|---|
| Main board | 80 × 62 × 1.6 mm | 2 (4 for easier routing) | Power, audio, face buttons, sticks, side buttons, 40-pin socket to the Pi |
| Top board | 70 × 10 × 1.0 mm | 2 | USB-C, headphone jack, charge LED; 16-pin FPC plus 2 power wires to the main board |
| Rear trigger boards (×2) | 16 × 16 × 0.8 mm | 2 | One low-profile (1.6 mm) tactile switch each (L2, R2), behind the battery; wired to the main board |

Finish: **ENIG (gold)**. The face buttons press carbon-coated silicone pads onto gold
pads printed on the board (like commercial handhelds), so bare copper would corrode.

## Block diagram

```
USB-C (top board) ──► BQ25895 charger ──► SYS 3.5–4.4 V ──► TPS61089 boost ──► load switch ──► 5.1 V / 3 A ──┬─► Pi 5 (5 V pins)
                         │   ▲                                ▲ EN (soft latch)                            └─► MAX98357A amp ─► speaker
                         │   └── LiPo 3500 mAh (JST-PH)       │
                         └── I2C ── MAX17048 fuel gauge       power button + GPIO4 hold

Pi 5 ── 22-pin display connector ──► Waveshare 3.5" DSI LCD (E)        (not on our board)
Pi 5 ── 40-pin header (ribbon) ──► main board:
         GPIO ──► D-pad, A/B/X/Y, Start/Select/Home, volume, power hold, interrupts
         I2C1 ──► BQ25895, MAX17048, PCAL6408A expander (L1, L2, R1, R2, L3, R3, headphone detect), ADS1015 (sticks)
         I2S  ──┬─► MAX98357A (speaker)
                └─► PCM5102A DAC ──► 3.5 mm jack (top board)
```

## Power

| Block | Part | Why |
|---|---|---|
| USB-C input | USB-C receptacle (16-pin, mid-mount) on the top board, 5.1 kΩ on CC1/CC2 | Sink-only, any USB-C charger gives 5 V. VBUS and GND reach the main board through 2 wires (up to 3 A) |
| Charger + power path | **TI BQ25895** (QFN-24, I2C) | Runs the console from USB while charging; charge current set over I2C; reports battery voltage |
| Charge current | 1.75 A (0.5 C for 3500 mAh; the pack allows 2 A), input limit 3 A | Full charge in about 2.5 h |
| 5 V boost | **TI TPS61089** (7 A switch, VQFN-11) + 1 µH inductor (≥ 7 A sat.) | The Pi 5 needs 5 V and up to ~3 A peaks; a 3.7 V cell needs a strong boost |
| 5 V load switch | P-MOSFET (Si2333DDS, ≤ 40 mΩ) driven by PWR_EN | A boost converter passes the battery voltage through when it's off, so the Pi would see ~3.7 V. The switch cuts the 5 V rail completely |
| Fuel gauge | **Analog Devices MAX17048** (I2C) | Accurate battery % for the Cartridge OS status bar |
| Battery | **LP905456, 3.7 V 3500 mAh (12.95 Wh), 9.0 × 54 × 56 mm**, with protection circuit (PCM), 3 A max continuous discharge | Behind the screen, away from the hot Pi. Ask the seller for a JST PHR-2 lead instead of the default JST SYR-02T |

**Pi 5 settings** for powering it through the header (no USB-C power negotiation):
`usb_max_current_enable=1` in `config.txt`, and `PSU_MAX_CURRENT=3000` plus `POWER_OFF_ON_HALT=1` in the Pi's
EEPROM config. The Pi's own 3.3 V header pins power our logic chips (ADC, expander, DAC).

### Soft power switch

The **power button is on the right side**, momentary.

1. Off: PWR_EN is pulled low, so the TPS61089 and the 5 V load switch are off and nothing draws power except the
   charger's quiescent current (µA).
2. Press: the button pulls EN high through a diode, so the boost starts and the Pi boots.
3. Boot: Linux sets **GPIO4 (POWER_HOLD)** high through a second diode, so the board stays on after release
   (`gpio-poweroff` overlay).
4. Press while on: the button also shorts the Pi 5's **J2 power-button pads** (through a transistor), so the Pi
   does a clean shutdown, then releases GPIO4, and the board turns off.
5. Hold 10 s: a forced cut, through the BQ25895 ship mode over I2C or a hardware timer (to decide in schematic).

### Battery life and heat

The system uses roughly 3.5–5 W while playing (Pi 5 2.5–4 W, screen ~0.8 W, audio ~0.3 W). The Pi 5 board has a
few more parts awake than a CM5 (Ethernet, USB hub), so count on the lower end of the range.
The LP905456 holds 12.95 Wh, or about 11 Wh after boost losses: **about 2–3 hours**.

Current limit: the pack is rated for 3 A continuous. A full-load peak (~9 W) pulls about 3 A from
the cell, so set the TPS61089 current limit (ILIM resistor) to keep battery current at or below 3 A.

Battery fit: front face at z +1.9 mm (0.5 mm behind the screen board's chips), back face at z −7.1 mm, y from
+2.5 to +58.5 mm (shell centre). The rear trigger boards sit in the 3.4 mm gap behind it.

Where to get it: [lithium-polymer-akkus.de, LP905456](https://www.lithium-polymer-akkus.de/lipo-akku-pack-lp905456-3-7v-3500mah-12-95wh-mit-pcm-jst-anschluss-syr-02t-syr-02ty/)
(the German site of a Chinese manufacturer: price on quote, samples from 5 pieces). The shell is now 92 mm wide,
so the bigger **LP925857, 3900 mAh, 9.2 × 58 × 57 mm** fits even more easily.

The grip is for **cooling**, not the battery: a LiPo against a hot processor wears out faster and is unsafe.

## Audio

- **MAX98357A** as a bare chip (QFN-16): I2S from GPIO18 (BCLK), GPIO19 (LRCLK), GPIO21 (DIN), powered from 5.1 V.
- **Speaker: a small micro speaker (about 20 × 15 × 4 mm, phone/handheld type) on the front of the main board,
  between the sticks**, firing through a grille in the front shell. Part still to pick; run the amp at its lowest
  gain setting if the speaker is rated below 3 W.
- **TI PCM5102A** DAC on the same I2S lines for the **3.5 mm headphone jack** on the top edge.
  Plugging in headphones mutes the speaker (amp SD_MODE on GPIO9) and unmutes the DAC (XSMT on GPIO23).
- Bluetooth headphones also work (built into the Pi 5).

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
| Speaker | micro speaker, front side | (0, -21) |
| Power / Volume + / Volume − | side tactile switches, right edge | (40, 26), (40, 16), (40, 6) |
| L1 / R1 | curved corner bumpers; right-angle tactile switches at each end of the top board | top corners of the shell |
| L2 / R2 | contoured triggers, one tactile switch each on the rear trigger boards | back of shell, x ∓34, y +13 from shell centre (just above the grip) |

**Ergonomics (2026-12-20):** the first rear layout had four small tabs in the middle of the back, which are hard
to find and press. Now L1/R1 sit on the top corners, where the index fingers rest, and L2/R2 are wide triggers
right above the grip, where the fingers curl. L1/R1 reach the main board through two spare pins of the top board FPC.

The Pi has no analog inputs, so the sticks go through a **TI ADS1015** (12-bit, 4-channel I2C ADC).
L1, L2, R1, R2, L3, R3 and the headphone detect go through an **NXP PCAL6408A** (8-bit I2C expander) with its
interrupt on GPIO22. Linux sees one gamepad (`gpio-keys` + `pca953x` + an `ads1015`-based joystick driver).

## 40-pin header map (Pi 5)

GPIO numbers are unchanged from the CM5 design. GPIO0/1 (pins 27/28) are left free: the Pi reserves them for HAT
ID EEPROMs, and the display now uses the Pi's own connector.

| Pin | Use | Pin | Use |
|---|---|---|---|
| 1 | 3.3 V out (logic supply) | 2 | 5 V in (+ power wire) |
| 3 | GPIO2 I2C SDA | 4 | 5 V in (+ power wire) |
| 5 | GPIO3 I2C SCL | 6 | GND (+ power wire) |
| 7 | GPIO4 POWER_HOLD | 8 | GPIO14 UART TX (test pad) |
| 9 | GND | 10 | GPIO15 UART RX (test pad) |
| 11 | GPIO17 Y | 12 | GPIO18 I2S BCLK |
| 13 | GPIO27 Home | 14 | GND |
| 15 | GPIO22 expander INT | 16 | GPIO23 DAC mute (XSMT) |
| 17 | 3.3 V out | 18 | GPIO24 Start |
| 19 | GPIO10 charger INT | 20 | GND |
| 21 | GPIO9 amp SD_MODE | 22 | GPIO25 Select |
| 23 | GPIO11 fuel gauge ALRT | 24 | GPIO8 Volume + |
| 25 | GND | 26 | GPIO7 Volume − |
| 27 | GPIO0 (free, HAT ID) | 28 | GPIO1 (free, HAT ID) |
| 29 | GPIO5 Up | 30 | GND |
| 31 | GPIO6 Down | 32 | GPIO12 X |
| 33 | GPIO13 Left | 34 | GND |
| 35 | GPIO19 I2S LRCLK | 36 | GPIO16 A |
| 37 | GPIO26 Right | 38 | GPIO20 B |
| 39 | GND | 40 | GPIO21 I2S DOUT |

All buttons are active-low with internal pull-ups.

## Placement (main board)

| Part | Side | Position (mm from board centre) | Notes |
|---|---|---|---|
| 40-pin socket (2 × 20, 2.54 mm) | back | (0, 26), top edge | Ribbon to the Pi's header |
| 5 V power wire pads | back | (-30, 26) | Two 0.5 mm² wires to Pi pins 2/4 and 6 |
| Power chips (BQ25895, TPS61089, load switch) | back | (-22, -17), 32 × 14 | Low parts only; short, wide traces; thermal vias |
| Power inductors and bulk capacitors | **front** | free corners at (±35, -20) | Too tall for the 4.4 mm gap to the Pi; the corners beside the sticks are free |
| MAX98357A | back | (-3, -13) | Close to the speaker |
| PCM5102A | back | (8, -13) | |
| ADS1015 | back | (16, -13) | Short traces to the stick modules |
| PCAL6408A | back | (-34, -2) | Rear trigger wires land next to it |
| Battery JST-PH | back | (-35, 27), top edge | Battery sits above, behind the screen |
| MAX17048 | back | (-33, 18) | Next to the battery connector |
| Top board FPC (16-pin) | back | (35, 27), top edge | Runs up past the battery's right side |
| Pi J2 power-button wires | back | (30, 20) | Two thin wires to the Pi's J2 pads |
| Mounting holes (M2.5) | — | match the Pi 5's holes (58 × 49 mm) | Stand-offs hold main board and Pi together |

The Pi covers the board's back from y −30 to +26 with a 4.4 mm gap, so **back-side parts there must stay
≤ 1.5 mm tall**. Tall back-side parts (40-pin socket, battery connector, top board FPC) go in the 5 mm strip
along the top edge (y +26 to +31), which sits above the Pi.

## Main parts list

| Part | Manufacturer number | Qty |
|---|---|---|
| Computer | Raspberry Pi 5 4GB + Raspberry Pi 5 Active Cooler | 1 + 1 |
| Header socket + ribbon | 2 × 20 female socket (2.54 mm) + 40-pin IDC ribbon, ~6 cm | 1 + 1 |
| Charger | TI BQ25895RTWR | 1 |
| Boost | TI TPS61089RNRR | 1 |
| 5 V load switch | Vishay Si2333DDS + 2N7002 driver | 1 + 1 |
| Fuel gauge | Analog Devices MAX17048G+T10 | 1 |
| Speaker amplifier | Analog Devices MAX98357AETE+T | 1 |
| Headphone DAC | TI PCM5102APWR | 1 |
| Stick ADC | TI ADS1015IDGSR | 1 |
| Button expander | NXP PCAL6408AHKX | 1 |
| Analog sticks | thumbstick modules with click (Hall-effect preferred, so they don't drift) | 2 |
| Micro speaker | ~20 × 15 × 4 mm, 8 Ω, 1 W (to pick) | 1 |
| 3.5 mm jack | 4-pole, SMD, with detect switch | 1 |
| Top board connector | 16-pin 0.5 mm FPC | 2 |
| USB-C | 16-pin receptacle, mid-mount | 1 |
| Battery connector | JST S2B-PH-SM4-TB | 1 |
| Tactile switches | side-mount (power, volume ×2), right-angle on the top board (L1, R1), low-profile on the rear boards (L2, R2) | 7 |
| Inductors, caps, resistors, diodes | from the TI reference designs | — |

Rough cost at JLCPCB for 5 sets of boards (2-layer ENIG, back-side assembly): roughly **€60–120 total**,
before the Pi. This is an estimate; get a real quote once the layout exists.

## To verify before ordering

- Pi 5 J2 power-button pad behaviour with the transistor, and the header 5 V powering settings above.
- Ribbon routing around the Pi's top edge, and stand-off heights, on the real parts.
- Real Pi 5 power draw while playing, to confirm the 3 A boost and the battery life estimate.
- Exact stick module and micro speaker (sizes) before fixing the face layout.
- Silicone dome sizes, to be ordered with the shell (or reused from a generic handheld repair kit).
