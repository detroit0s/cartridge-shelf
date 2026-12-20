"""Generate the Cartridge Pocket mini main board schematic (KiCad 10), ESP32-P4 version (v0.1).

Run with KiCad's Python from this folder:
  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" gen_schematic.py

Reuses the S-expression writer of the CM5 handheld (../../../pi/handheld/kicad/tools/kicad_writer.py).
The ESP32-P4 symbol is built here from esp32p4_pins.csv (Espressif datasheet pin table).

Values marked CHECK in a part's description must be confirmed against the datasheet before layout.
See ../../POCKET.md for the design rationale.
"""
import csv, os, sys
from collections import defaultdict
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "pi", "handheld", "kicad", "tools"))
from kicad_writer import Part, Sheet, box_symbol, write_root, write_symbol_lib  # noqa: E402
from p4 import P4_SYMBOL_PINS, p4_power_nets, GPIO_MAP, P4_EXTRA_PARTS          # noqa: E402

OUT = os.path.dirname(HERE)
PROJECT = "pocket_mainboard"
SYM_LIB = "Pocket"

# ------------------------------------------------------------ footprints
FP_R = "Resistor_SMD:R_0402_1005Metric"
FP_C = "Capacitor_SMD:C_0402_1005Metric"
FP_C6 = "Capacitor_SMD:C_0603_1608Metric"
FP_C8 = "Capacitor_SMD:C_0805_2012Metric"
FP_L = "Inductor_SMD:L_Taiyo-Yuden_NR-30xx"
FP_D = "Diode_SMD:D_SOD-323"
FP_LED = "LED_SMD:LED_0603_1608Metric"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_TP = "TestPoint:TestPoint_Pad_D1.0mm"
FP_PAD = "Pocket:MembraneButton_D8mm"          # gold pad under a Game Boy Pocket-size silicone pad
FP_PAD_SMALL = "Pocket:MembraneButton_Oval_8x4mm"  # Start/Select pad
FP_SIDE = "Button_Switch_SMD:SW_SPST_TL3342"

# ------------------------------------------------------------ custom symbols
p4_sym = box_symbol("ESP32-P4NRW32", "U", left=P4_SYMBOL_PINS["left"], right=P4_SYMBOL_PINS["right"],
                    footprint="Pocket:ESP32-P4_QFN104",
                    description="Espressif ESP32-P4NRW32, 32 MB PSRAM in package. Pin table from the ESP32-P4 "
                                "datasheet. Footprint from Espressif's KiCad library")
max17048_sym = box_symbol(
    "MAX17048", "U",
    left=[("3", "VDD", "power_in"), ("2", "CELL", "input"), ("1", "CTG", "passive"), ("6", "QSTRT", "input")],
    right=[("8", "SDA", "bidirectional"), ("7", "SCL", "input"), ("5", "~{ALRT}", "open_collector"),
           ("4", "GND", "power_in"), ("9", "EP", "passive")],
    footprint="Package_DFN_QFN:TDFN-8-1EP_2x2mm_P0.5mm_EP0.8x1.2mm",
    description="1-cell fuel gauge, TDFN-8 2x2 (pinout from datasheet rev 7)")
lvc1t45_sym = box_symbol(
    "SN74LVC1T45DBV", "U",
    left=[("1", "VCCA", "power_in"), ("3", "A", "bidirectional"), ("5", "DIR", "input")],
    right=[("6", "VCCB", "power_in"), ("4", "B", "bidirectional"), ("2", "GND", "power_in")],
    footprint="Package_TO_SOT_SMD:SOT-23-6",
    description="1-bit dual-supply translator (pinout from TI datasheet)")
cart_pins = [  # GBA slot pin: (GBA name, GB/GBC name)
    ("VCC", "VCC"), ("PHI", "CLK"), ("~{WR}", "~{WR}"), ("~{RD}", "~{RD}"), ("~{CS}", "~{CS}")] + \
    [(f"AD{i}", f"A{i}") for i in range(16)] + [(f"A{16 + i}", f"D{i}") for i in range(8)] + \
    [("~{CS2}", "~{RST}"), ("~{IRQ}", "VIN"), ("GND", "GND")]
cart_sym = box_symbol(
    "Cartridge_Slot_GB_GBA", "J",
    left=[(str(i + 1), f"{a} / {b}" if a != b else a,
           "power_in" if a in ("VCC", "GND") else "bidirectional") for i, (a, b) in enumerate(cart_pins[:16])],
    right=[(str(i + 17), f"{a} / {b}" if a != b else a,
            "power_in" if a in ("VCC", "GND") else "bidirectional") for i, (a, b) in enumerate(cart_pins[16:])],
    footprint="Pocket:Cartridge_Slot_32P_P1.5mm",
    description="32-pin Game Boy / GBA cartridge slot (GBA SP replacement part), names GBA / GB. "
                "Notch switch is a separate part. Pin order as Gekkio's Game Boy slot design")
tlv62569_sym = box_symbol(
    "TLV62569DBV", "U",
    left=[("4", "VIN", "power_in"), ("1", "EN", "input")],
    right=[("3", "SW", "power_out"), ("5", "FB", "input"), ("2", "GND", "power_in")],
    footprint="Package_TO_SOT_SMD:SOT-23-5",
    description="2 A step-down, one of the five converters Espressif allows for the ESP32-P4 core (pinout from TI datasheet)")
write_symbol_lib(os.path.join(OUT, SYM_LIB + ".kicad_sym"), [p4_sym, max17048_sym, lvc1t45_sym, cart_sym, tlv62569_sym])

# ------------------------------------------------------------ helpers
counters = defaultdict(int)
def ref(prefix):
    counters[prefix] += 1
    return f"{prefix}{counters[prefix]}"

def R(sheet, value, a, b, note="", fp=FP_R):
    return sheet.add(Part(ref("R"), "Device", "R_Small", value, {1: a, 2: b}, fp, note))

def C(sheet, value, a, b="GND", fp=None, note=""):
    if fp is None:
        fp = FP_C8 if any(v in value for v in ("22u", "47u")) else FP_C6 if any(v in value for v in ("10u", "4.7u", "2.2u", "1u")) else FP_C
    return sheet.add(Part(ref("C"), "Device", "C_Small", value, {1: a, 2: b}, fp, note))

def L(sheet, value, a, b, fp=FP_L, note=""):
    return sheet.add(Part(ref("L"), "Device", "L_Small", value, {1: a, 2: b}, fp, note))

def D(sheet, value, anode, cathode, note=""):
    return sheet.add(Part(ref("D"), "Device", "D_Schottky_Small", value, {1: cathode, 2: anode}, FP_D, note))

def LED(sheet, value, anode, cathode, note=""):
    return sheet.add(Part(ref("D"), "Device", "LED_Small", value, {1: cathode, 2: anode}, FP_LED, note))

def TP(sheet, net):
    return sheet.add(Part(ref("TP"), "Connector", "TestPoint", net, {1: net}, FP_TP))

def BTN(sheet, net, label, fp=FP_PAD):
    return sheet.add(Part(ref("SW"), "Switch", "SW_Push", label, {1: net, 2: "GND"}, fp))

def CONN(sheet, nets, value, fp, note=""):
    return sheet.add(Part(ref("J"), "Connector_Generic", f"Conn_01x{len(nets):02d}", value,
                          {i + 1: v for i, v in enumerate(nets)}, fp, note))

def PMOS(sheet, value, gate, source, drain, note=""):
    return sheet.add(Part(ref("Q"), "Transistor_FET", "Q_PMOS_GSD", value, {1: gate, 2: source, 3: drain}, FP_SOT23, note))

def NMOS(sheet, value, gate, source, drain, note=""):
    return sheet.add(Part(ref("Q"), "Transistor_FET", "Q_NMOS_GSD", value, {1: gate, 2: source, 3: drain}, FP_SOT23, note))

# ------------------------------------------------------------ sheet: ESP32-P4
mcu = Sheet("mcu", "mcu.kicad_sch", "ESP32-P4 - chip, flash, crystal, reset, USB")
p4_nets = p4_power_nets()
p4_nets.update({pin: net for pin, net in GPIO_MAP.items()})
mcu.add(Part(ref("U"), SYM_LIB, "ESP32-P4NRW32", "ESP32-P4NRW32X", p4_nets,
             "Pocket:ESP32-P4_QFN104", "QFN104, 32 MB PSRAM inside. Order the X part (chip revision v3.x)", symbol=p4_sym))
for kind, *args in P4_EXTRA_PARTS:     # decoupling and LDO output caps, from p4.py
    {"C": C, "R": R, "L": L, "TP": TP}[kind](mcu, *args)
mcu.add(Part(ref("U"), "Memory_Flash", "W25Q128JVS", "W25Q128JVSIQ", {
    1: "FLASH_CS", 2: "FLASH_D1", 3: "FLASH_D2", 4: "GND", 5: "FLASH_D0", 6: "FLASH_CLK", 7: "FLASH_D3", 8: "VDD_FLASH"},
    "Package_SO:SOIC-8_5.3x5.3mm_P1.27mm", "16 MB program flash, quad SPI"))
C(mcu, "100n", "VDD_FLASH"); C(mcu, "1u", "VDD_FLASH")
R(mcu, "10k", "VDD_FLASH", "FLASH_CS", "Keeps flash deselected during power-up")
mcu.add(Part(ref("Y"), "Device", "Crystal_GND24", "40 MHz", {1: "XTAL_P", 2: "GND", 3: "XTAL_N", 4: "GND"},
             "Crystal:Crystal_SMD_2016-4Pin_2.0x1.6mm", "Murata XRCGB40M000F1S1DR0 (LCSC C1870453), 40 MHz +-10 ppm, CL 12 pF (from LCSC listing)"))
C(mcu, "18p", "XTAL_P", note="C0G. CL 12 pF = 18 x 18 / 36 + 3 pF stray")
C(mcu, "18p", "XTAL_N", note="C0G")
R(mcu, "10k", "+3V3", "CHIP_PU", "Power-up delay RC with the 1 uF below")
C(mcu, "1u", "CHIP_PU")
BTN(mcu, "BOOT", "Boot (on board, for first flashing)", "Button_Switch_SMD:SW_SPST_PTS810")
R(mcu, "10k", "+3V3", "BOOT", "GPIO35 strap: high = boot from flash. No capacitor on this pin")
# 1.1 V core: the P4 enables the converter (EN_DCDC) and trims its voltage through FB_DCDC
mcu.add(Part(ref("U"), SYM_LIB, "TLV62569DBV", "TLV62569DBVR", {4: "+3V3", 1: "EN_DCDC", 3: "HP_SW", 5: "FB_DCDC", 2: "GND"},
             symbol=tlv62569_sym, note="Exactly this part number: Espressif's list of allowed core converters"))
L(mcu, "2.2u", "HP_SW", "VDD_HP", note="Isat >= 1.5 A, as Espressif's reference")
C(mcu, "4.7u", "+3V3", note="Converter input")
C(mcu, "22u", "VDD_HP", note="Converter output")
R(mcu, "499k", "VDD_HP", "FB_DCDC", "Feedback divider, must be fitted on chip rev v3.x")
R(mcu, "499k", "FB_DCDC", "GND")
C(mcu, "22p", "VDD_HP", "FB_DCDC", note="Feed-forward across the top resistor")
BTN(mcu, "CHIP_PU", "Reset (on board)", "Button_Switch_SMD:SW_SPST_PTS810")
# USB-C data goes to the P4's USB serial/JTAG port: flashing and debugging with no extra chip
R(mcu, "22", "USB_DP", "P4_USB_DP", "Optional on USB serial/JTAG (Espressif); fit 0 ohm if not wanted")
R(mcu, "22", "USB_DN", "P4_USB_DN")
for n in ("UART_TX", "UART_RX", "BOOT", "CHIP_PU", "+3V3", "VDD_HP", "EN_DCDC", "GND"):
    TP(mcu, n)

# ------------------------------------------------------------ sheet: power
pwr = Sheet("power", "power.kicad_sch", "Power - USB-C, charger, 3.3 V, fuel gauge, power switch")
pwr.add(Part(ref("J"), "Connector", "USB_C_Receptacle_USB2.0_16P", "USB-C (bottom edge)", {
    "A1": "GND", "B1": "GND", "A12": "GND", "B12": "GND", "A4": "VBUS", "A9": "VBUS", "B4": "VBUS", "B9": "VBUS",
    "A5": "CC1", "B5": "CC2", "A6": "USB_DP", "B6": "USB_DP", "A7": "USB_DN", "B7": "USB_DN",
    "A8": None, "B8": None, "SH": "GND"}, "Connector_USB:USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal"))
R(pwr, "5.1k", "CC1", "GND", "Sink: asks any USB-C charger for 5 V")
R(pwr, "5.1k", "CC2", "GND")
pwr.add(Part(ref("U"), "Power_Protection", "USBLC6-2SC6", "USBLC6-2SC6",
             {1: "USB_DP", 2: "GND", 3: "USB_DN", 4: "USB_DN", 5: "VBUS", 6: "USB_DP"}, note="USB ESD"))
pwr.add(Part(ref("U"), "Battery_Management", "BQ24074RGT", "BQ24074RGTR", {
    1: "CHG_TS", 2: "BAT", 3: "BAT", 4: "GND", 5: "+3V3", 6: "GND", 7: "CHG_nPGOOD", 8: "GND",
    9: "CHG_nCHG", 10: "SYS", 11: "SYS", 12: "CHG_ILIM", 13: "VBUS", 14: "CHG_TMR", 15: "CHG_ITERM",
    16: "CHG_ISET", 17: "GND"},
    note="Charger with power path: plays from USB while charging. EN2=1/EN1=0 -> input limit set by ILIM (datasheet table 2)"))
C(pwr, "1u", "VBUS"); C(pwr, "10u", "VBUS")
C(pwr, "4.7u", "SYS"); C(pwr, "22u", "SYS")
C(pwr, "4.7u", "BAT")
R(pwr, "1.13k", "CHG_ISET", "GND", "Fast charge 788 mA typ (K_ISET 890 / 1.13k) = 0.4 C for 2000 mAh")
R(pwr, "1.24k", "CHG_ILIM", "GND", "Input limit 1.30 A typ (K_ILIM 1610 / 1.24k)")
R(pwr, "10k", "CHG_TS", "GND", "Battery has no NTC: fixed 10k, as the datasheet says (no temperature protection)")
R(pwr, "47k", "CHG_TMR", "GND", "Safety timers: precharge ~38 min, fast charge ~6.3 h")
R(pwr, "3.01k", "CHG_ITERM", "GND", "Charge ends at ~10% of the charge current (I = 0.03 x R_ITERM / R_ISET = 80 mA)")
R(pwr, "10k", "+3V3", "CHG_nCHG"); R(pwr, "10k", "+3V3", "CHG_nPGOOD")
LED(pwr, "Charge (amber)", "CHG_LED_A", "CHG_nCHG", "On while charging")
R(pwr, "1k", "SYS", "CHG_LED_A")
pwr.add(Part(ref("J"), "Connector", "Conn_01x02_Socket", "LiPo 103450 2000 mAh (with protection)",
             {1: "BAT", 2: "GND"}, "Connector_JST:JST_PH_S2B-PH-SM4-TB_1x02-1MP_P2.00mm_Horizontal",
             "Cell with its own protection board, PH2.0 plug"))
pwr.add(Part(ref("U"), SYM_LIB, "MAX17048", "MAX17048G+T10", {
    1: "GND", 2: "BAT", 3: "BAT", 4: "GND", 5: "GAUGE_nALRT", 6: "GND", 7: "I2C_SCL", 8: "I2C_SDA", 9: "GND"},
    symbol=max17048_sym, note="Fuel gauge, I2C 0x36"))
C(pwr, "1u", "BAT")
R(pwr, "10k", "+3V3", "GAUGE_nALRT")
TP(pwr, "GAUGE_nALRT"); TP(pwr, "CHG_nPGOOD")
R(pwr, "4.7k", "+3V3", "I2C_SCL"); R(pwr, "4.7k", "+3V3", "I2C_SDA")
# power slider: cuts the 3.3 V regulator. Day to day the Menu/power button only sleeps and wakes the P4.
pwr.add(Part(ref("SW"), "Switch", "SW_SPDT", "Power slider (side)", {1: "SYS", 2: "REG_EN", 3: "GND"},
             "Button_Switch_SMD:SW_SPDT_PCM12", "On = SYS to regulator enable, off = ground. Storage/shipping off"))
pwr.add(Part(ref("U"), "Regulator_Switching", "TPS63001", "TPS63001DRCR", {
    1: "+3V3", 2: "BB_L2", 3: "GND", 4: "BB_L1", 5: "SYS", 6: "REG_EN", 7: "SYS", 8: "BB_VINA", 9: "GND",
    10: "+3V3", 11: "GND"}, note="Buck-boost 3.3 V: full battery range 3.0-4.2 V, ~1 A. PS/SYNC high = fixed PWM (quieter audio)"))
L(pwr, "1.5u", "BB_L1", "BB_L2", note="Isat >= 2 A, e.g. 4x4 mm")
R(pwr, "100", "SYS", "BB_VINA", "VINA filter"); C(pwr, "100n", "BB_VINA")
C(pwr, "10u", "SYS"); C(pwr, "10u", "SYS")
C(pwr, "22u", "+3V3"); C(pwr, "22u", "+3V3")
for n in ("VBUS", "SYS", "BAT", "+3V3", "GND", "I2C_SCL", "I2C_SDA"):
    TP(pwr, n)

# ------------------------------------------------------------ sheet: display
dsp = Sheet("display", "display.kicad_sch", "Display - Newhaven 3.5 inch 640x480 MIPI-DSI panel and backlight")
# Newhaven NHD-3.5-640480EF-MSXP (76.9 x 63.9 x 3.2 mm, FL7703NI driver), 40-pin 0.5 mm FPC.
# Pinout from the datasheet's mechanical drawing (Rev 4, 2024-12-07). 2-lane: lanes 2 and 3 tied to ground.
PANEL = {1: "LEDK", 2: "LEDA", 3: None, 4: "GND", 5: "VDD_LCD", 6: None, 7: None, 8: None, 9: None, 10: None,
         11: None, 12: "GND", 13: "DSI_D0_P", 14: "DSI_D0_N", 15: "GND", 16: "DSI_D1_P", 17: "DSI_D1_N", 18: "GND",
         19: "DSI_CLK_P", 20: "DSI_CLK_N", 21: "GND", 22: "GND", 23: "GND", 24: "GND", 25: "GND", 26: "GND",
         27: "GND", 28: None, 29: "LCD_nRST", 30: "LCD_TE", 31: None, 32: "GND", 33: "VDD_LCD", 34: "GND",
         35: "GND", 36: None, 37: None, 38: None, 39: None, 40: None}
dsp.add(Part(ref("J"), "Connector_Generic", "Conn_01x40", "Newhaven NHD-3.5-640480EF-MSXP panel", PANEL,
             "Connector_FFC-FPC:Hirose_FH12-40S-0.5SH_1x40-1MP_P0.50mm_Horizontal",
             "Pins 22-26 = unused lanes 2/3 to ground (datasheet wiring note). T_IM=0 (MIPI), IM1=1, IM0=0, LANSEL=0 "
             "(straight lanes). SPI test pins 7-10 open. 100 ohm differential pairs. CHECK FPC contact side"))
dsp.add(Part(ref("U"), "Regulator_Linear", "TLV75530PDBV", "TLV75530PDBVR",
             {1: "+3V3", 2: "GND", 3: "+3V3", 4: None, 5: "VDD_LCD"},
             "Package_TO_SOT_SMD:SOT-23-5", "Panel supply 3.0 V: the panel's absolute maximum is 3.3 V, so not from +3V3"))
C(dsp, "1u", "+3V3"); C(dsp, "1u", "VDD_LCD"); C(dsp, "100n", "VDD_LCD")
R(dsp, "10k", "VDD_LCD", "LCD_nRST", "Reset pulled to the panel's 3.0 V: the P4 drives this pin open-drain only")
# DSI lanes go straight P4 -> panel; Espressif suggests room for 0 ohm series parts (add at layout)
dsp.add(Part(ref("U"), "Driver_LED", "TPS61165DBV", "TPS61165DBVR",
             {1: "SYS", 2: "BL_PWM", 3: "BL_SW", 4: "GND", 5: "BL_COMP", 6: "BL_FB"},
             note="Backlight boost for the panel's LED string (19.2 V typ at 40 mA). Brightness by PWM on CTRL"))
L(dsp, "10u", "SYS", "BL_SW", note="Isat >= 1 A")
D(dsp, "SS14", "BL_SW", "LEDA", "Fast Schottky, 40 V")
C(dsp, "1u", "LEDA", fp=FP_C6, note="Output cap, 50 V rating")
C(dsp, "220n", "BL_COMP")
R(dsp, "4.99", "BL_FB", "GND", "LED current = 0.2 V / 4.99 R = 40 mA, the panel's typical backlight current")
R(dsp, "0", "LEDK", "BL_FB", "Backlight cathode to the sense resistor")
C(dsp, "4.7u", "SYS")
R(dsp, "100k", "BL_PWM", "GND", "Backlight off until the P4 drives it")
TP(dsp, "VDD_LCD"); TP(dsp, "LEDA")

# ------------------------------------------------------------ sheet: cartridge slot
crt = Sheet("cartridge", "cartridge.kicad_sch", "Cartridge slot - GB / GBC / GBA, level translators, slot power")
slot_nets = {"1": "CART_VCC", "32": "GND", "2": "CB_PHI", "3": "CB_nWR", "4": "CB_nRD", "5": "CB_nCS",
             "30": "CB_nCS2", "31": "CB_nIRQ"}
slot_nets.update({str(6 + i): f"CB_AD{i}" for i in range(16)})
slot_nets.update({str(22 + i): f"CB_A{16 + i}" for i in range(8)})
crt.add(Part(ref("J"), SYM_LIB, "Cartridge_Slot_GB_GBA", "GB/GBC/GBA cartridge slot", slot_nets,
             note="Top-loading on the back, at the top", symbol=cart_sym))
C(crt, "10u", "CART_VCC"); C(crt, "100n", "CART_VCC")
# level translators: A side = P4 (3.3 V), B side = cartridge (5 V for GB/GBC, 3.3 V for GBA).
# Ioff: with CART_VCC off, the B side is high impedance, so a cartridge can be swapped safely.
groups = [("AD0-7 (GB: A0-7)", "CART_DIR_LO", [f"AD{i}" for i in range(8)]),
          ("AD8-15 (GB: A8-15)", "CART_DIR_HI", [f"AD{i}" for i in range(8, 16)]),
          ("A16-23 (GB: D0-7)", "CART_DIR_D", [f"A{i}" for i in range(16, 24)]),
          ("Control, P4 to cartridge only", "+3V3", ["PHI", "nWR", "nRD", "nCS", "nCS2", None, None, None])]
for title, dirnet, sigs in groups:
    nets = {1: "+3V3", 2: dirnet, 11: "GND", 12: "GND", 13: "GND", 22: "CART_nOE", 23: "CART_VCC", 24: "CART_VCC"}
    for i, s in enumerate(sigs):
        nets[3 + i] = f"CA_{s}" if s else "GND"          # unused A inputs tied low
        nets[21 - i] = f"CB_{s}" if s else None
    crt.add(Part(ref("U"), "Logic_LevelTranslator", "SN74LVC8T245", "SN74LVC8T245PWR", nets,
                 "Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm", f"Translator: {title}. DIR high = P4 to cartridge"))
    C(crt, "100n", "+3V3"); C(crt, "100n", "CART_VCC")
crt.add(Part(ref("U"), SYM_LIB, "SN74LVC1T45DBV", "SN74LVC1T45DBVR",
             {1: "+3V3", 2: "GND", 3: "CA_nIRQ", 4: "CB_nIRQ", 5: "GND", 6: "CART_VCC"},
             note="GBA IRQ, cartridge to P4 only (DIR low). GB pin 31 is audio-in, unused", symbol=lvc1t45_sym))
C(crt, "100n", "CART_VCC")
R(crt, "10k", "+3V3", "CART_nOE", "Translators off until the P4 enables them")
for n in ("CART_DIR_LO", "CART_DIR_HI", "CART_DIR_D"):
    R(crt, "10k", n, "GND", "Default: cartridge to P4 (reading)")
R(crt, "100k", "CB_nRD", "CART_VCC", "Read strobe idles high on the cartridge side")
R(crt, "100k", "CB_nWR", "CART_VCC", "Write strobe idles high: never writes by accident")
R(crt, "100k", "CB_nCS", "CART_VCC"); R(crt, "100k", "CB_nCS2", "CART_VCC")
# notch switch: Game Boy / Color cartridges have a notch the GBA ones don't; the GBA SP uses the same trick.
# Pressed by a GB/GBC cartridge -> CART_GB high.
crt.add(Part(ref("SW"), "Switch", "SW_Push", "Notch switch (in the slot)", {1: "CART_GB", 2: "+3V3"},
             FP_SIDE, "Side-push switch beside the slot, pressed by the body of a GB/GBC cartridge (GBA cartridges are notched there). CHECK position on a real cartridge"))
R(crt, "100k", "CART_GB", "GND")
# slot power: 5 V (GB/GBC) from a small boost, or 3.3 V (GBA).
crt.add(Part(ref("U"), "Regulator_Switching", "MT3608", "MT3608", {1: "C5_SW", 2: "GND", 3: "C5_FB", 4: "CART_5V_ON", 5: "SYS", 6: None},
             "Package_TO_SOT_SMD:SOT-23-6", "5 V boost for Game Boy cartridges (~100 mA)"))
L(crt, "4.7u", "SYS", "C5_SW", note="Isat >= 1 A")
D(crt, "SS14", "C5_SW", "CART_5V")
R(crt, "73.2k", "CART_5V", "C5_FB", "4.99 V with the 0.6 V reference")
R(crt, "10k", "C5_FB", "GND")
C(crt, "22u", "CART_5V"); C(crt, "10u", "SYS")
PMOS(crt, "Si2301", "C5_G", "CART_5V", "CART_VCC", "5 V to the slot")
R(crt, "100k", "CART_5V", "C5_G")
NMOS(crt, "2N7002", "CART_5V_ON", "C5_MID", "C5_G", "Firmware asks for 5 V ...")
NMOS(crt, "2N7002", "CART_GB", "GND", "C5_MID", "... and the hardware only allows it with a GB/GBC cartridge in (interlock)")
# 3.3 V path: back-to-back PMOS so 5 V on the slot can never flow back into +3V3
PMOS(crt, "Si2301", "C3_G", "C3_MID", "+3V3", "3.3 V to the slot (blocks 5 V coming back)")
PMOS(crt, "Si2301", "C3_G", "C3_MID", "CART_VCC", "3.3 V to the slot")
R(crt, "100k", "C3_MID", "C3_G")
NMOS(crt, "2N7002", "CART_3V3_ON", "GND", "C3_G")
R(crt, "100k", "CART_5V_ON", "GND", "Both slot supplies off by default")
R(crt, "100k", "CART_3V3_ON", "GND")
R(crt, "10k", "CART_VCC", "GND", "Discharges the slot supply when switched off")
for n in ("CART_VCC", "CART_GB", "CB_PHI", "CB_nRD"):
    TP(crt, n)

# ------------------------------------------------------------ sheet: audio and controls
ctl = Sheet("controls", "controls.kicad_sch", "Audio and controls - speaker amp, buttons, button expander")
ctl.add(Part(ref("U"), "Audio", "MAX98357A", "MAX98357AETE+T", {
    1: "I2S_DOUT", 2: None, 3: "GND", 4: "AMP_SDMODE", 5: None, 6: None, 7: "SYS", 8: "SYS",
    9: "SPK_P", 10: "SPK_N", 11: "GND", 12: None, 13: None, 14: "I2S_LRCLK", 15: "GND", 16: "I2S_BCLK", 17: "GND"},
    note="Mono speaker amp straight from the battery. GAIN_SLOT open = 9 dB"))
R(ctl, "634k", "AMP_SD", "AMP_SDMODE", "3.3 V through 634k -> 0.45 V on SD_MODE = (L+R)/2 (datasheet table 6); low = shutdown")
R(ctl, "100k", "AMP_SD", "GND", "Amp off until the firmware turns it on")
C(ctl, "10u", "SYS"); C(ctl, "100n", "SYS")
ctl.add(Part(ref("LS"), "Device", "Speaker", "20 mm speaker, 8 ohm", {1: "SPK_P", 2: "SPK_N"},
             "Connector_Wire:SolderWire-0.1sqmm_1x02_P3.6mm_D0.4mm_OD1mm", "Behind the grille, lower right"))
ctl.add(Part(ref("U"), "Interface_Expansion", "PCAL6416APW", "PCAL6416APWR", {
    1: "EXP_nINT", 2: "+3V3", 3: "EXP_nRST", 4: "BTN_UP", 5: "BTN_DOWN", 6: "BTN_LEFT", 7: "BTN_RIGHT",
    8: "BTN_A", 9: "BTN_B", 10: "BTN_START", 11: "BTN_SELECT", 12: "GND",
    13: "BTN_L", 14: "BTN_R", 15: "CHG_nCHG", 16: "CART_GB", 17: "CART_5V_ON", 18: "CART_3V3_ON", 19: "AMP_SD", 20: "SD_DET",
    21: "GND", 22: "I2C_SCL", 23: "I2C_SDA", 24: "+3V3"},
    note="Button expander, I2C 0x20: buttons, charge state, cartridge type, slot power, amp, card detect. Menu is on a P4 pin (wakes it)"))
C(ctl, "100n", "+3V3")
R(ctl, "10k", "+3V3", "EXP_nINT"); R(ctl, "10k", "+3V3", "EXP_nRST")
for net, label in (("BTN_UP", "Up"), ("BTN_DOWN", "Down"), ("BTN_LEFT", "Left"), ("BTN_RIGHT", "Right"),
                   ("BTN_A", "A"), ("BTN_B", "B")):
    BTN(ctl, net, label)
for net, label in (("BTN_START", "Start"), ("BTN_SELECT", "Select")):
    BTN(ctl, net, label, FP_PAD_SMALL)
BTN(ctl, "BTN_MENU", "Menu / sleep-wake", FP_SIDE)
R(ctl, "10k", "+3V3", "BTN_MENU", "GPIO14 is a low-power (VDD_LP) pin: wakes the P4 from deep sleep; +3V3 stays on in sleep")
CONN(ctl, ["BTN_L", "GND"], "Left shoulder switch (flex)", "Connector_Wire:SolderWire-0.1sqmm_1x02_P3.6mm_D0.4mm_OD1mm", "Solder pads for the shoulder switch flex")
CONN(ctl, ["BTN_R", "GND"], "Right shoulder switch (flex)", "Connector_Wire:SolderWire-0.1sqmm_1x02_P3.6mm_D0.4mm_OD1mm", "Solder pads for the shoulder switch flex")
# microSD (games, saves, shelf pictures)
ctl.add(Part(ref("J"), "Connector", "Micro_SD_Card_Det1", "microSD (games, saves, shelf pictures)", {
    1: "SD_D2", 2: "SD_D3", 3: "SD_CMD", 4: "+3V3", 5: "SD_CLK", 6: "GND", 7: "SD_D0", 8: "SD_D1",
    9: "SD_DET", "SH": "GND"}, "Connector_Card:microSD_HC_Hirose_DM3AT-SF-PEJM5", "Push-push, bottom edge"))
for n in ("SD_CMD", "SD_D0", "SD_D1", "SD_D2", "SD_D3", "SD_DET"):  # SD_DET: expander input
    R(ctl, "10k", "+3V3", n)
C(ctl, "10u", "+3V3"); C(ctl, "100n", "+3V3")

# ------------------------------------------------------------ root: power flags
root_parts = []
for net in ("GND", "VBUS", "CART_VCC", "CART_5V", "VDD_HP", "BB_VINA"):  # SYS, BAT, +3V3 are driven by chips
    root_parts.append(Part(f"#FLG{len(root_parts) + 1:02d}", "power", "PWR_FLAG", "PWR_FLAG", {1: net}))

sheets = [mcu, pwr, dsp, crt, ctl]
pages = write_root(PROJECT, sheets, root_parts, OUT, "Cartridge Pocket mini main board")

# connectivity sanity check: nets with a single connection
count = defaultdict(list)
for s in sheets + [type("x", (), {"parts": root_parts})]:
    for p in s.parts:
        for num, net in p.nets.items():
            if net:
                count[net].append(f"{p.ref}.{num}")
single = {n: v for n, v in count.items() if len(v) == 1}
print("parts:", sum(len(s.parts) for s in sheets), "nets:", len(count))
if single:
    print("SINGLE-CONNECTION NETS:", single)

with open(os.path.join(OUT, "sym-lib-table"), "w", newline="\n") as f:
    f.write('(sym_lib_table\n  (version 7)\n  (lib (name "Pocket")(type "KiCad")(uri "${KIPRJMOD}/Pocket.kicad_sym")(options "")(descr "Cartridge Pocket mini symbols"))\n)\n')
pro = os.path.join(OUT, PROJECT + ".kicad_pro")
if not os.path.exists(pro):
    with open(pro, "w", newline="\n") as f:
        f.write('{\n  "meta": {\n    "filename": "%s.kicad_pro",\n    "version": 3\n  }\n}\n' % PROJECT)
