"""Generate the Cartridge Pocket main board schematic (KiCad 10), Compute Module 5 version (v0.5).

Run with KiCad's Python:
  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" gen_schematic.py <cm5io_dir>

<cm5io_dir> is the unpacked Raspberry Pi "CM5 IO Board, revision 2, KiCAD files"
(for the CM5 and RT9742 symbols and the CM5 / microSD footprints).

A CM5 2GB Lite (Wi-Fi, no eMMC) plugs into the carrier board behind the screen. The carrier
has the microSD slot, the HDMI link to the Waveshare 5.5" 2K screen, its USB touch link and
the fan connector; the grip and top boards hold power, audio and controls.

Values marked CHECK in a part's description must be confirmed against the
datasheet before layout. See ../MAINBOARD.md for the design rationale.
"""
import os, sys, shutil
from collections import defaultdict
sys.path.insert(0, os.path.dirname(__file__))
from kicad_writer import (Part, Sheet, get_symbol, sym_pins, box_symbol, write_root, write_symbol_lib, q)

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.dirname(HERE)
PROJECT = "cartridge_mainboard"
CM5IO = sys.argv[1] if len(sys.argv) > 1 else r"D:\claude_projectes\cm5io-ref\src"
CM5IO_SYM = os.path.join(CM5IO, "CM5IO.kicad_sym")

# ------------------------------------------------------------ footprints
FP_R = "Resistor_SMD:R_0402_1005Metric"
FP_C = "Capacitor_SMD:C_0402_1005Metric"
FP_C6 = "Capacitor_SMD:C_0603_1608Metric"
FP_C8 = "Capacitor_SMD:C_0805_2012Metric"
FP_LPWR = "Inductor_SMD:L_Bourns_SRP5030T"
FP_L = "Inductor_SMD:L_0805_2012Metric"
FP_D = "Diode_SMD:D_SOD-323"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_TP = "TestPoint:TestPoint_Pad_D1.0mm"
FP_PAD = "Cartridge:MembraneButton_D8mm"          # gold pad under a silicone dome (to draw)
FP_SIDE = "Button_Switch_SMD:SW_SPST_TL3342"

# ------------------------------------------------------------ custom symbols
SYM_LIB = "Cartridge"
cm5_sym = get_symbol(CM5IO_SYM, "ComputeModule5-CM5")
rt9742_sym = get_symbol(CM5IO_SYM, "RT9742GGJ5")
for _s, _n in ((cm5_sym, "ComputeModule5-CM5"), (rt9742_sym, "RT9742GGJ5")):
    _s[1] = q(_n)
max17048_sym = box_symbol(
    "MAX17048", "U",
    left=[("3", "VDD", "power_in"), ("2", "CELL", "input"), ("1", "CTG", "passive"), ("6", "QSTRT", "input")],
    right=[("8", "SDA", "bidirectional"), ("7", "SCL", "input"), ("5", "~{ALRT}", "open_collector"),
           ("4", "GND", "power_in"), ("9", "EP", "passive")],
    footprint="Package_DFN_QFN:TDFN-8-1EP_2x2mm_P0.5mm_EP0.8x1.2mm",
    description="1-cell fuel gauge, TDFN-8 2x2. CHECK pinout against datasheet")
stick_sym = box_symbol(
    "Thumbstick", "JS",
    left=[("1", "VCC", "power_in"), ("4", "GND", "power_in"), ("5", "SW_A", "passive"), ("6", "SW_B", "passive")],
    right=[("2", "X", "output"), ("3", "Y", "output")],
    footprint="Cartridge:Thumbstick_Hall",
    description="Analog thumbstick module with click (Hall-effect preferred). Pinout depends on the module chosen")
write_symbol_lib(os.path.join(OUT, "Cartridge.kicad_sym"), [cm5_sym, rt9742_sym, max17048_sym, stick_sym])

# ------------------------------------------------------------ helpers
counters = defaultdict(int)
def ref(prefix):
    counters[prefix] += 1
    return f"{prefix}{counters[prefix]}"

def R(sheet, value, a, b, note="", fp=FP_R):
    return sheet.add(Part(ref("R"), "Device", "R_Small", value, {1: a, 2: b}, fp, note))

def C(sheet, value, a, b="GND", fp=None, note=""):
    if fp is None:
        fp = FP_C8 if any(v in value for v in ("22u", "47u")) else FP_C6 if "10u" in value or "4.7u" in value else FP_C
    return sheet.add(Part(ref("C"), "Device", "C_Small", value, {1: a, 2: b}, fp, note))

def L(sheet, value, a, b, fp=FP_L, note=""):
    return sheet.add(Part(ref("L"), "Device", "L_Small", value, {1: a, 2: b}, fp, note))

def D(sheet, value, anode, cathode, note=""):
    return sheet.add(Part(ref("D"), "Device", "D_Schottky_Small", value, {1: cathode, 2: anode}, FP_D, note))

def TP(sheet, net):
    return sheet.add(Part(ref("TP"), "Connector", "TestPoint", net, {1: net}, FP_TP))

def BTN(sheet, net, label, fp=FP_PAD):
    return sheet.add(Part(ref("SW"), "Switch", "SW_Push", label, {1: net, 2: "GND"}, fp))

def CONN(sheet, nets, value, fp, note=""):
    n = len(nets)
    return sheet.add(Part(ref("J"), "Connector_Generic", f"Conn_01x{n:02d}", value,
                          {i + 1: v for i, v in enumerate(nets)}, fp, note))

# ------------------------------------------------------------ sheet: CM5 carrier
cm5 = Sheet("cm5", "cm5.kicad_sch", "CM5 carrier - module, microSD, HDMI and touch to the screen, fan")
GPIO = {  # BCM GPIO -> net (same map as v0.4, see MAINBOARD.md)
    2: "I2C_SDA", 3: "I2C_SCL", 4: "PWR_HOLD", 5: "BTN_UP", 6: "BTN_DOWN", 7: "BTN_VOLDN", 8: "BTN_VOLUP",
    9: "AMP_SD", 10: "CHG_INT", 11: "GAUGE_ALRT", 12: "BTN_X", 13: "BTN_LEFT", 14: "UART_TX", 15: "UART_RX",
    16: "BTN_A", 17: "BTN_Y", 18: "I2S_BCLK", 19: "I2S_LRCLK", 20: "BTN_B", 21: "I2S_DOUT", 22: "EXP_INT",
    23: "DAC_XSMT", 24: "BTN_START", 25: "BTN_SELECT", 26: "BTN_RIGHT", 27: "BTN_HOME",
}
cm5_nets, by_name = {}, {}
for unit, num, name, et, *_ in sym_pins(cm5_sym):
    cm5_nets[num] = "GND" if name == "GND" else None
    by_name[name] = num
for g, net in GPIO.items():
    cm5_nets[by_name[f"GPIO{g}"]] = net
cm5_nets.update({
    **{n: "+5V" for n in ("77", "79", "81", "83", "85", "87")},
    "84": "+3V3", "86": "+3V3", "78": "+3V3",            # 3.3 V out; GPIO bank at 3.3 V
    "92": "PWR_BUT", "93": "nRPIBOOT", "21": "LED_nACT",
    "57": "SD_CLK", "62": "SD_CMD", "63": "SD_DAT0", "67": "SD_DAT1", "69": "SD_DAT2", "61": "SD_DAT3",
    "75": "SD_PWR_ON",
    "103": "USB_DN", "105": "USB_DP", "101": "USB_OTG_ID",
    "170": "HDMI_D2_P", "172": "HDMI_D2_N", "176": "HDMI_D1_P", "178": "HDMI_D1_N",
    "182": "HDMI_D0_P", "184": "HDMI_D0_N", "188": "HDMI_CK_P", "190": "HDMI_CK_N",
    "199": "HDMI_SDA", "200": "HDMI_SCL", "151": "HDMI_CEC", "153": "HDMI_HPD",
    "19": "FAN_PWM", "16": "FAN_TACH",
})
cm5.add(Part("U1", SYM_LIB, "ComputeModule5-CM5", "CM5 2GB Lite Wi-Fi (CM5102000)", cm5_nets,
             "CM5IO:Raspberry-Pi-5-Compute-Module", "2x Hirose DF40 100-pin receptacles (1.5 mm mated height)",
             symbol=cm5_sym))
for v in ("22u", "22u", "10u", "100n", "100n"):
    C(cm5, v, "+5V")
C(cm5, "10u", "+3V3"); C(cm5, "100n", "+3V3")
R(cm5, "10k", "USB_OTG_ID", "GND", "USB 2.0 as host for the touch controller. CHECK against CM5 datasheet")
R(cm5, "1k", "LED_nACT", "ACT_LED_K", "Activity LED (on top board) current limit")
# microSD (the Lite module has no eMMC and boots from here)
R(cm5, "10k", "+3V3", "SD_PWR_ON", "As CM5 IO board R13")
cm5.add(Part(ref("J"), "Connector", "Micro_SD_Card_Det2", "microSD", {
    1: "SD_DAT2", 2: "SD_DAT3", 3: "SD_CMD", 4: "SD_PWR", 5: "SD_CLK", 6: "GND", 7: "SD_DAT0", 8: "SD_DAT1",
    9: None, 10: None, "SH": "GND"}, "CM5IO:SDCARD_MOLEX_503398-1892", "Push-push, reachable from the bottom edge"))
cm5.add(Part(ref("U"), SYM_LIB, "RT9742GGJ5", "RT9742GGJ5", {1: "SD_PWR", 2: "GND", 3: None, 4: "SD_PWR_ON", 5: "+3V3"},
             symbol=rt9742_sym, note="microSD power switch, as CM5 IO board"))
C(cm5, "10u", "SD_PWR")
# HDMI0 to the Waveshare 5.5" 2K screen: 20-pin FPC with HDMI-A pin order (FPV-style flat HDMI kit)
cm5.add(Part(ref("F"), "Device", "Polyfuse_Small", "0.5A", {1: "+5V", 2: "HDMI_5V"}, "Fuse:Fuse_0603_1608Metric",
             "HDMI +5 V for the screen's EDID"))
R(cm5, "4.7k", "HDMI_5V", "HDMI_SDA", "DDC pull-up. CHECK level against CM5 datasheet")
R(cm5, "4.7k", "HDMI_5V", "HDMI_SCL", "DDC pull-up. CHECK level against CM5 datasheet")
CONN(cm5, ["HDMI_D2_P", "GND", "HDMI_D2_N", "HDMI_D1_P", "GND", "HDMI_D1_N", "HDMI_D0_P", "GND", "HDMI_D0_N",
           "HDMI_CK_P", "GND", "HDMI_CK_N", "HDMI_CEC", None, "HDMI_SCL", "HDMI_SDA", "GND", "HDMI_5V", "HDMI_HPD", "GND"],
     "HDMI to screen (20-pin FPC, HDMI-A order)", "Connector_FFC-FPC:Hirose_FH12-20S-0.5SH_1x20-1MP_P0.50mm_Horizontal",
     "Flat HDMI cable to the screen's HDMI socket. 100 ohm differential pairs. CHECK pinout against the cable kit")
CONN(cm5, ["+5V", "USB_DN", "USB_DP", "GND"], "Screen USB (touch + screen power)",
     "Connector_JST:JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal", "Cable to the screen's micro-USB port. 90 ohm pair")
CONN(cm5, ["+5V", "GND", "FAN_TACH", "FAN_PWM"], "Fan (5 V blower, 4-pin)",
     "Connector_JST:JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal", "Same pin order as the CM5 IO board fan header")
R(cm5, "10k", "+3V3", "FAN_TACH")
for n in ("UART_TX", "UART_RX", "nRPIBOOT", "USB_DP", "USB_DN"):
    TP(cm5, n)

# ------------------------------------------------------------ sheet: power
pwr = Sheet("power", "power.kicad_sch", "Power - charger, 5 V boost, fuel gauge, soft switch")
pwr.add(Part(ref("U"), "Battery_Management", "BQ25895RTW", "BQ25895RTWR", {
    1: "VBUS", 2: None, 3: None, 4: "CHG_STAT", 5: "I2C_SCL", 6: "I2C_SDA", 7: "CHG_INT",
    8: "GND", 9: "GND", 10: "CHG_ILIM", 11: "CHG_TS", 12: None, 13: "BAT", 14: "BAT",
    15: "SYS", 16: "SYS", 17: "GND", 18: "GND", 19: "CHG_SW", 20: "CHG_SW", 21: "CHG_BTST",
    22: "REGN", 23: "PMID", 24: None, 25: "GND"},
    note="Charger + power path. OTG and /CE tied low; D+/D- unused (input limit from ILIM/I2C)"))
C(pwr, "1u", "VBUS", fp=FP_C6); C(pwr, "10u", "PMID"); C(pwr, "10u", "PMID")
C(pwr, "47n", "CHG_BTST", "CHG_SW")
C(pwr, "4.7u", "REGN")
L(pwr, "1u", "CHG_SW", "SYS", FP_LPWR, "Isat >= 6 A")
for _ in range(2):
    C(pwr, "10u", "SYS")
C(pwr, "10u", "BAT")
R(pwr, "120", "CHG_ILIM", "GND", "Input limit ~3 A (KILIM 355 / 120 R). CHECK")
R(pwr, "5.23k", "REGN", "CHG_TS", "TS divider, battery has no NTC: fixed 25 C point. CHECK")
R(pwr, "30.1k", "CHG_TS", "GND", "TS divider")
R(pwr, "10k", "CHG_TS", "GND", "Stands in for the 10k NTC at 25 C")
R(pwr, "2.2k", "REGN", "CHG_LED_A", "Charge LED (on top board) current limit")
R(pwr, "10k", "+3V3", "CHG_INT")
R(pwr, "4.7k", "+3V3", "I2C_SCL"); R(pwr, "4.7k", "+3V3", "I2C_SDA")

pwr.add(Part(ref("U"), SYM_LIB, "MAX17048", "MAX17048G+T10", {
    1: "GND", 2: "BAT", 3: "BAT", 4: "GND", 5: "GAUGE_ALRT", 6: "GND", 7: "I2C_SCL", 8: "I2C_SDA", 9: "GND"},
    symbol=max17048_sym, note="Fuel gauge"))
C(pwr, "1u", "BAT", fp=FP_C6)
R(pwr, "10k", "+3V3", "GAUGE_ALRT")
pwr.add(Part(ref("J"), "Connector_Generic", "Conn_01x02", "2x 18650 in parallel (solder pads)",
             {1: "BAT", 2: "GND"}, "Connector_Wire:SolderWire-0.5sqmm_1x02_P4.6mm_D0.9mm_OD2.1mm",
             "Matched Samsung INR18650-35E pair with a 1S protection board. CHECK protection part"))
pwr.add(Part(ref("J"), "Connector_Generic", "Conn_01x02", "USB-C power wires from top board",
             {1: "VBUS", 2: "GND"}, "Connector_Wire:SolderWire-0.5sqmm_1x02_P4.6mm_D0.9mm_OD2.1mm"))

pwr.add(Part(ref("U"), "Regulator_Switching", "TPS61089", "TPS61089RNRR", {
    1: "BST_FSW", 2: "BST_VCC", 3: "BST_FB", 4: "BST_COMP", 5: "GND", 6: "+5V_BOOST",
    7: "PWR_EN", 8: "BST_ILIM", 9: "SYS", 10: "BST_BOOT", 11: "BST_SW"},
    note="5.1 V boost, 7 A switch"))
L(pwr, "1u", "SYS", "BST_SW", FP_LPWR, "Isat >= 7 A")
C(pwr, "100n", "BST_BOOT", "BST_SW")
C(pwr, "1u", "BST_VCC", fp=FP_C6)
R(pwr, "160k", "+5V_BOOST", "BST_FB", "5.1 V with 1.212 V ref. CHECK ref voltage")
R(pwr, "49.9k", "BST_FB", "GND")
R(pwr, "10k", "BST_COMP", "BST_COMP_RC", "Compensation. CHECK with TI calculator")
C(pwr, "10n", "BST_COMP_RC")
R(pwr, "301k", "BST_FSW", "GND", "Switching frequency ~500 kHz. CHECK connection and value")
R(pwr, "100k", "BST_ILIM", "GND", "Switch current limit. CHECK for <= 3 A battery current")
for _ in range(2):
    C(pwr, "10u", "SYS")
for _ in range(3):
    C(pwr, "22u", "+5V_BOOST")

# load switch: the boost passes SYS through when disabled, so cut the 5 V rail
pwr.add(Part(ref("Q"), "Transistor_FET", "Q_PMOS_GSD", "Si2333DDS", {1: "LSW_G", 2: "+5V_BOOST", 3: "+5V"},
             FP_SOT23, "5 V load switch, <= 40 mOhm"))
R(pwr, "100k", "+5V_BOOST", "LSW_G")
pwr.add(Part(ref("Q"), "Transistor_FET", "Q_NMOS_GSD", "2N7002", {1: "PWR_EN", 2: "GND", 3: "LSW_G"}, FP_SOT23))
for _ in range(2):
    C(pwr, "22u", "+5V")

# soft power switch: button OR GPIO4 hold -> PWR_EN ; button also -> CM5 PWR_BUT
BTN(pwr, "PWR_KEY", "Power (side)", FP_SIDE).nets.update({"1": "PWR_KEY", "2": "SYS"})
D(pwr, "BAT54", "PWR_KEY", "PWR_EN", "Button wakes the boost")
D(pwr, "BAT54", "PWR_HOLD", "PWR_EN", "GPIO4 keeps it on")
R(pwr, "100k", "PWR_EN", "GND")
R(pwr, "100k", "PWR_KEY", "GND")
pwr.add(Part(ref("Q"), "Transistor_FET", "Q_NMOS_GSD", "2N7002", {1: "PWR_KEY", 2: "GND", 3: "PWR_BUT"}, FP_SOT23,
             "Pulls CM5 PWR_BUT low while the power button is held"))
for n in ("VBUS", "SYS", "BAT", "+5V", "+3V3", "GND", "PWR_EN"):
    TP(pwr, n)

# ------------------------------------------------------------ sheet: audio
aud = Sheet("audio", "audio.kicad_sch", "Audio - speaker amp and headphone DAC")
aud.add(Part(ref("U"), "Audio", "MAX98357A", "MAX98357AETE+T", {
    1: "I2S_DOUT", 2: None, 3: "GND", 4: "AMP_SDMODE", 5: None, 6: None, 7: "+5V", 8: "+5V",
    9: "SPK_P", 10: "SPK_N", 11: "GND", 12: None, 13: None, 14: "I2S_LRCLK", 15: "GND", 16: "I2S_BCLK", 17: "GND"},
    note="GAIN_SLOT open = 9 dB"))
R(aud, "220k", "AMP_SD", "AMP_SDMODE", "GPIO9 high -> (L+R)/2 mono, low -> shutdown. CHECK thresholds")
C(aud, "10u", "+5V"); C(aud, "100n", "+5V")
CONN(aud, ["SPK_P", "SPK_N"], "Micro speaker ~20x15 mm (front, between sticks)",
     "Connector_Wire:SolderWire-0.1sqmm_1x02_P3.6mm_D0.4mm_OD1mm", "Speaker part still to pick; set amp gain low")
aud.add(Part(ref("U"), "Audio", "PCM5102A", "PCM5102APWR", {
    1: "+3V3", 2: "DAC_CAPP", 3: "GND", 4: "DAC_CAPM", 5: "DAC_VNEG", 6: "DAC_OUTL", 7: "DAC_OUTR",
    8: "+3V3", 9: "GND", 10: "GND", 11: "GND", 12: "GND", 13: "I2S_BCLK", 14: "I2S_DOUT", 15: "I2S_LRCLK",
    16: "GND", 17: "DAC_XSMT", 18: "DAC_LDOO", 19: "GND", 20: "+3V3"},
    note="Headphone DAC; SCK grounded (internal PLL from BCK)"))
C(aud, "2.2u", "DAC_CAPP", "DAC_CAPM", fp=FP_C6)
C(aud, "2.2u", "DAC_VNEG", fp=FP_C6)
C(aud, "1u", "DAC_LDOO", fp=FP_C6)
C(aud, "10u", "+3V3"); C(aud, "100n", "+3V3"); C(aud, "100n", "+3V3"); C(aud, "100n", "+3V3")
R(aud, "470", "DAC_OUTL", "HP_L"); C(aud, "2.2n", "HP_L")
R(aud, "470", "DAC_OUTR", "HP_R"); C(aud, "2.2n", "HP_R")
R(aud, "10k", "DAC_XSMT", "GND", "DAC muted until GPIO23 goes high")

# ------------------------------------------------------------ sheet: controls
ctl = Sheet("controls", "controls.kicad_sch", "Controls - buttons, sticks, ADC, expander")
for net, label in (("BTN_UP", "Up"), ("BTN_DOWN", "Down"), ("BTN_LEFT", "Left"), ("BTN_RIGHT", "Right"),
                   ("BTN_A", "A"), ("BTN_B", "B"), ("BTN_X", "X"), ("BTN_Y", "Y"),
                   ("BTN_START", "Start"), ("BTN_SELECT", "Select"), ("BTN_HOME", "Home"),
                   ("BTN_MENU", "Menu (on expander P7)")):
    BTN(ctl, net, label)
BTN(ctl, "BTN_VOLUP", "Volume +", FP_SIDE); BTN(ctl, "BTN_VOLDN", "Volume -", FP_SIDE)
for side, ax, ay, click in (("L", "STICK_LX", "STICK_LY", "BTN_L3"), ("R", "STICK_RX", "STICK_RY", "BTN_R3")):
    ctl.add(Part(ref("JS"), SYM_LIB, "Thumbstick", f"{side} stick",
                 {1: "+3V3", 2: ax, 3: ay, 4: "GND", 5: click, 6: "GND"}, symbol=stick_sym))
    C(ctl, "100n", ax); C(ctl, "100n", ay)
ctl.add(Part(ref("U"), "Analog_ADC", "ADS1015IDGS", "ADS1015IDGSR", {
    1: "GND", 2: None, 3: "GND", 4: "STICK_LX", 5: "STICK_LY", 6: "STICK_RX", 7: "STICK_RY",
    8: "+3V3", 9: "I2C_SDA", 10: "I2C_SCL"}, note="Stick ADC, I2C 0x48"))
C(ctl, "100n", "+3V3")
ctl.add(Part(ref("U"), "Interface_Expansion", "PCAL6408AHK", "PCAL6408AHKX", {
    1: "EXP_nRST", 2: "BTN_L1", 3: "BTN_L2", 4: "BTN_R1", 5: "BTN_R2", 6: "GND", 7: "BTN_L3", 8: "BTN_R3",
    9: "HP_DET", 10: "BTN_MENU", 11: "EXP_INT", 12: "I2C_SCL", 13: "I2C_SDA", 14: "+3V3", 15: "+3V3", 16: "GND"},
    note="Button expander, I2C 0x20, internal pull-ups enabled in software"))
C(ctl, "100n", "+3V3")
R(ctl, "10k", "+3V3", "EXP_nRST"); R(ctl, "10k", "+3V3", "EXP_INT")
CONN(ctl, ["BTN_L2", "GND"], "Left rear trigger (L2)", "Connector_JST:JST_SH_SM02B-SRSS-TB_1x02-1MP_P1.00mm_Horizontal")
CONN(ctl, ["BTN_R2", "GND"], "Right rear trigger (R2)", "Connector_JST:JST_SH_SM02B-SRSS-TB_1x02-1MP_P1.00mm_Horizontal")

# top board link (USB-C power comes on its own wires, see power sheet)
CONN(aud, ["GND", "BTN_L1", "BTN_R1", "GND", "HP_L", "HP_R", "GND", "HP_DET",
           "CHG_STAT", "CHG_LED_A", "ACT_LED_K", "+3V3", "GND", None, None, "GND"],
     "Top board FPC (L1/R1 bumpers, jack, charge and activity LEDs)",
     "Connector_FFC-FPC:Hirose_FH12-16S-0.5SH_1x16-1MP_P0.50mm_Horizontal",
     "L1/R1 corner-bumper switches sit at the ends of the top board")

# ------------------------------------------------------------ root: power flags
root_parts = []
for net in ("GND", "VBUS", "SYS", "BAT", "+5V"):  # +3V3 is driven by the CM5 itself
    root_parts.append(Part(f"#FLG{len(root_parts) + 1:02d}", "power", "PWR_FLAG", "PWR_FLAG", {1: net}))

# ------------------------------------------------------------ write
sheets = [cm5, pwr, aud, ctl]
pages = write_root(PROJECT, sheets, root_parts, OUT, "Cartridge Pocket main board")

# connectivity sanity check: nets with a single connection
count = defaultdict(list)
for s in sheets + [type("x", (), {"parts": root_parts})]:
    for p in s.parts:
        for num, net in p.nets.items():
            if net:
                count[net].append(f"{p.ref}.{num}")
single = {n: v for n, v in count.items() if len(v) == 1}
print("papers:", pages)
print("parts:", sum(len(s.parts) for s in sheets), "nets:", len(count))
if single:
    print("SINGLE-CONNECTION NETS:", single)

# project files: libraries
with open(os.path.join(OUT, "sym-lib-table"), "w", newline="\n") as f:
    f.write('(sym_lib_table\n  (version 7)\n  (lib (name "Cartridge")(type "KiCad")(uri "${KIPRJMOD}/Cartridge.kicad_sym")(options "")(descr "Cartridge Pocket symbols"))\n)\n')
pro = os.path.join(OUT, PROJECT + ".kicad_pro")
if not os.path.exists(pro):
    with open(pro, "w", newline="\n") as f:
        f.write('{\n  "meta": {\n    "filename": "%s.kicad_pro",\n    "version": 3\n  }\n}\n' % PROJECT)
with open(os.path.join(OUT, "fp-lib-table"), "w", newline="\n") as f:
    f.write('(fp_lib_table\n  (version 7)\n  (lib (name "CM5IO")(type "KiCad")(uri "${KIPRJMOD}/CM5IO.pretty")(options "")(descr "From Raspberry Pi CM5 IO board design files"))\n)\n')
dst = os.path.join(OUT, "CM5IO.pretty")
os.makedirs(dst, exist_ok=True)
for fp in ("Raspberry-Pi-5-Compute-Module.kicad_mod", "SDCARD_MOLEX_503398-1892.kicad_mod"):
    shutil.copy(os.path.join(CM5IO, "CM5IO.pretty", fp), os.path.join(dst, fp))
