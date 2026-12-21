"""Generate the Pocket prototype CORE BOARD schematic (KiCad 10).

The hand-wired prototype (P1) has one ordered board: this one. It carries the Waveshare ESP32-P4-Module and
everything that cannot be hand-wired (screen connector and its supplies, small QFN chips, level translators),
plus solder pads for the parts you wire yourself: buttons, cartridge slot ribbon, battery plug, USB-C breakout,
power switch, speaker.

Circuits are the ones checked against datasheets for the final Pocket (../../kicad/tools/gen_schematic.py),
with the bare ESP32-P4 replaced by the module. Run with KiCad's Python from this folder:
  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" gen_core.py
"""
import json, os, sys
from collections import defaultdict
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "pi", "handheld", "kicad", "tools"))
from kicad_writer import Part, Sheet, box_symbol, write_root, write_symbol_lib  # noqa: E402

OUT = os.path.dirname(HERE)
PROJECT = "pocket_coreboard"
SYM_LIB = "Core"

FP_R = "Resistor_SMD:R_0402_1005Metric"
FP_C = "Capacitor_SMD:C_0402_1005Metric"
FP_C6 = "Capacitor_SMD:C_0603_1608Metric"
FP_C8 = "Capacitor_SMD:C_0805_2012Metric"
FP_L = "Inductor_SMD:L_Taiyo-Yuden_NR-30xx"
FP_D = "Diode_SMD:D_SOD-323"
FP_LED = "LED_SMD:LED_0603_1608Metric"
FP_SOT23 = "Package_TO_SOT_SMD:SOT-23"
FP_TP = "TestPoint:TestPoint_Pad_D1.0mm"
FP_WIRE = "Connector_PinHeader_2.54mm:PinHeader_1x{n:02d}_P2.54mm_Vertical"   # plain solder pads for wires

# ------------------------------------------------------------ module (pin table from Waveshare's schematic V1.1)
MOD = {int(k): v for k, v in json.load(open(os.path.join(HERE, "module_pins.json"))).items()}
GPIO_PIN = {int(v[4:]): k for k, v in MOD.items() if v.startswith("GPIO")}

GPIO_NET = {
    **{i: f"CA_A{16 + i}" for i in range(8)},                    # GPIO0-7   -> A16-23 (GB: D0-7)
    8: "CA_PHI", 9: "CA_nWR", 10: "CA_nRD", 11: "CA_nCS", 12: "CA_nCS2", 13: "CA_nIRQ",
    **{26 + i: f"CA_AD{i}" for i in range(8)},                   # GPIO26-33 -> AD0-7
    **{20 + i: f"CA_AD{8 + i}" for i in range(4)},               # GPIO20-23 -> AD8-11
    **{45 + i: f"CA_AD{12 + i}" for i in range(4)},              # GPIO45-48 -> AD12-15
    34: "CART_DIR_AD", 37: "CART_DIR_D", 38: "EXP_nINT", 35: "BOOT", 36: "BL_PWM",
    39: "SD_D0", 40: "SD_D1", 41: "SD_D2", 42: "SD_D3", 43: "SD_CLK", 44: "SD_CMD",
    24: "P4_USB_DN", 25: "P4_USB_DP",
    49: "I2S_BCLK", 50: "I2S_LRCLK", 51: "I2S_DOUT", 52: "I2C_SCL", 53: "I2C_SDA",
    # 54 drives the module's own Wi-Fi chip reset: left alone
}
OTHER = {"GND": "GND", "ESP_3V3": "+3V3", "VBAT": "+3V3", "CHIP_PU": "CHIP_PU", "VFB_VO4": "VDD_SDIO",
         "DSI_DATAP0": "DSI_D0_P", "DSI_DATAN0": "DSI_D0_N", "DSI_DATAP1": "DSI_D1_P", "DSI_DATAN1": "DSI_D1_N",
         "DSI_CLKP": "DSI_CLK_P", "DSI_CLKN": "DSI_CLK_N"}
mod_nets = {}
for pin, name in MOD.items():
    if name.startswith("GPIO"):
        mod_nets[pin] = GPIO_NET.get(int(name[4:]))
    else:
        mod_nets[pin] = OTHER.get(name)          # camera, USB HS, Wi-Fi chip pins, antenna: unused
def etype(n):
    return "power_in" if n in ("GND", "ESP_3V3", "VBAT") else "power_out" if n == "VFB_VO4" else "bidirectional"
pins_sorted = sorted(MOD.items())
mod_sym = box_symbol("Waveshare_ESP32-P4-Module", "U",
                     left=[(str(p), n, etype(n)) for p, n in pins_sorted[:44]],
                     right=[(str(p), n, etype(n)) for p, n in pins_sorted[44:]],
                     footprint="Core:Waveshare_ESP32-P4-Module",
                     description="Waveshare ESP32-P4-Module (ESP32-P4NRW32X + ESP32-C6), 25 x 25 mm, 88 castellated pads "
                                 "1.0 mm. Pin table from Waveshare schematic V1.1. Hand-soldered. CHECK pin 1 corner on the real part")
max17048_sym = box_symbol(
    "MAX17048", "U",
    left=[("3", "VDD", "power_in"), ("2", "CELL", "input"), ("1", "CTG", "passive"), ("6", "QSTRT", "input")],
    right=[("8", "SDA", "bidirectional"), ("7", "SCL", "input"), ("5", "~{ALRT}", "open_collector"),
           ("4", "GND", "power_in"), ("9", "EP", "passive")],
    footprint="Package_DFN_QFN:TDFN-8-1EP_2x2mm_P0.5mm_EP0.8x1.2mm", description="1-cell fuel gauge (datasheet rev 7)")
lvc1t45_sym = box_symbol(
    "SN74LVC1T45DBV", "U",
    left=[("1", "VCCA", "power_in"), ("3", "A", "bidirectional"), ("5", "DIR", "input")],
    right=[("6", "VCCB", "power_in"), ("4", "B", "bidirectional"), ("2", "GND", "power_in")],
    footprint="Package_TO_SOT_SMD:SOT-23-6", description="1-bit dual-supply translator (TI datasheet)")
SYMS = [mod_sym, max17048_sym, lvc1t45_sym]

counters = defaultdict(int)
def ref(prefix):
    counters[prefix] += 1
    return f"{prefix}{counters[prefix]}"
def R(sh, value, a, b, note="", fp=FP_R):
    return sh.add(Part(ref("R"), "Device", "R_Small", value, {1: a, 2: b}, fp, note))
def C(sh, value, a, b="GND", fp=None, note=""):
    if fp is None:
        fp = FP_C8 if any(v in value for v in ("22u", "47u")) else FP_C6 if any(v in value for v in ("10u", "4.7u", "2.2u", "1u")) else FP_C
    return sh.add(Part(ref("C"), "Device", "C_Small", value, {1: a, 2: b}, fp, note))
def L(sh, value, a, b, note=""):
    return sh.add(Part(ref("L"), "Device", "L_Small", value, {1: a, 2: b}, FP_L, note))
def D(sh, value, anode, cathode, note=""):
    return sh.add(Part(ref("D"), "Device", "D_Schottky_Small", value, {1: cathode, 2: anode}, FP_D, note))
def LED(sh, value, anode, cathode, note=""):
    return sh.add(Part(ref("D"), "Device", "LED_Small", value, {1: cathode, 2: anode}, FP_LED, note))
def TP(sh, net):
    return sh.add(Part(ref("TP"), "Connector", "TestPoint", net, {1: net}, FP_TP))
def PADS(sh, nets, value, note=""):
    n = len(nets)
    return sh.add(Part(ref("J"), "Connector_Generic", f"Conn_01x{n:02d}", value, {i + 1: v for i, v in enumerate(nets)},
                       FP_WIRE.format(n=n), note or "Solder pads for hand-wired parts (2.54 mm)"))
def PMOS(sh, value, g, s, d, note=""):
    return sh.add(Part(ref("Q"), "Transistor_FET", "Q_PMOS_GSD", value, {1: g, 2: s, 3: d}, FP_SOT23, note))
def NMOS(sh, value, g, s, d, note=""):
    return sh.add(Part(ref("Q"), "Transistor_FET", "Q_NMOS_GSD", value, {1: g, 2: s, 3: d}, FP_SOT23, note))

# ------------------------------------------------------------ sheet: module, screen, microSD
mcu = Sheet("module", "module.kicad_sch", "Module - Waveshare ESP32-P4-Module, screen, microSD, boot")
mcu.add(Part(ref("U"), SYM_LIB, "Waveshare_ESP32-P4-Module", "Waveshare ESP32-P4-Module (16 MB)", mod_nets,
             "Core:Waveshare_ESP32-P4-Module", "Hand-soldered by you", symbol=mod_sym))
for v in ("22u", "10u", "100n", "100n"):
    C(mcu, v, "+3V3")
R(mcu, "10k", "+3V3", "CHIP_PU", "Module enable pull-up (the module has its own RC; CHECK, fit if needed)")
C(mcu, "1u", "CHIP_PU")
mcu.add(Part(ref("SW"), "Switch", "SW_Push", "Reset", {1: "CHIP_PU", 2: "GND"}, "Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A"))
mcu.add(Part(ref("SW"), "Switch", "SW_Push", "Boot", {1: "BOOT", 2: "GND"}, "Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A"))
R(mcu, "10k", "+3V3", "BOOT", "GPIO35 strap: high = boot from flash")
R(mcu, "22", "USB_DP", "P4_USB_DP", "USB serial/JTAG; 0 ohm also fine")
R(mcu, "22", "USB_DN", "P4_USB_DN")
C(mcu, "1u", "VDD_SDIO", note="Module's LDO VO4 (SD pin bank): set to 3.3 V in firmware")
# microSD, 4-bit on the SD pins (GPIO39-44); pull-ups to the SD bank supply
mcu.add(Part(ref("J"), "Connector", "Micro_SD_Card_Det1", "microSD", {
    1: "SD_D2", 2: "SD_D3", 3: "SD_CMD", 4: "+3V3", 5: "SD_CLK", 6: "GND", 7: "SD_D0", 8: "SD_D1",
    9: None, "SH": "GND"}, "Connector_Card:microSD_HC_Hirose_DM3AT-SF-PEJM5", "Push-push, at the board's left edge"))
for n in ("SD_CMD", "SD_D0", "SD_D1", "SD_D2", "SD_D3"):
    R(mcu, "10k", "VDD_SDIO", n)
C(mcu, "10u", "+3V3"); C(mcu, "100n", "+3V3")
# screen: Newhaven NHD-3.5-640480EF-MSXP, 40-pin FPC (same as the final Pocket, datasheet-checked)
PANEL = {1: "LEDK", 2: "LEDA", 3: None, 4: "GND", 5: "VDD_LCD", 6: None, 7: None, 8: None, 9: None, 10: None,
         11: None, 12: "GND", 13: "DSI_D0_P", 14: "DSI_D0_N", 15: "GND", 16: "DSI_D1_P", 17: "DSI_D1_N", 18: "GND",
         19: "DSI_CLK_P", 20: "DSI_CLK_N", 21: "GND", 22: "GND", 23: "GND", 24: "GND", 25: "GND", 26: "GND",
         27: "GND", 28: None, 29: "LCD_nRST", 30: None, 31: None, 32: "GND", 33: "VDD_LCD", 34: "GND",
         35: "GND", 36: None, 37: None, 38: None, 39: None, 40: None}
mcu.add(Part(ref("J"), "Connector_Generic", "Conn_01x40", "Newhaven NHD-3.5-640480EF-MSXP panel", PANEL,
             "Connector_FFC-FPC:Hirose_FH12-40S-0.5SH_1x40-1MP_P0.50mm_Horizontal",
             "2-lane DSI, lanes 2/3 grounded, T_IM=0, IM1=1, IM0=0, LANSEL=0. 100 ohm pairs, short. CHECK FPC contact side"))
mcu.add(Part(ref("U"), "Regulator_Linear", "TLV75530PDBV", "TLV75530PDBVR", {1: "+3V3", 2: "GND", 3: "+3V3", 4: None, 5: "VDD_LCD"},
             "Package_TO_SOT_SMD:SOT-23-5", "Panel 3.0 V (panel absolute maximum 3.3 V)"))
C(mcu, "1u", "VDD_LCD"); C(mcu, "100n", "VDD_LCD")
R(mcu, "10k", "VDD_LCD", "LCD_nRST", "Reset pulled to 3.0 V; the expander drives it open-drain")
mcu.add(Part(ref("U"), "Driver_LED", "TPS61165DBV", "TPS61165DBVR", {1: "SYS", 2: "BL_PWM", 3: "BL_SW", 4: "GND", 5: "BL_COMP", 6: "BL_FB"},
             note="Backlight 19.2 V / 40 mA, PWM dimming on CTRL (internal pull-down; GPIO36 is a boot strap, so no external resistor)"))
L(mcu, "10u", "SYS", "BL_SW", "Isat >= 1 A")
D(mcu, "B5819WS", "BL_SW", "LEDA", "40 V 1 A Schottky")
C(mcu, "1u", "LEDA", fp=FP_C6, note="50 V"); C(mcu, "220n", "BL_COMP"); C(mcu, "4.7u", "SYS")
R(mcu, "5.1", "BL_FB", "GND", "39 mA (0.2 V / 5.1); 0603 = no-fee part", fp="Resistor_SMD:R_0603_1608Metric"); R(mcu, "0", "LEDK", "BL_FB")

# ------------------------------------------------------------ sheet: power
pwr = Sheet("power", "power.kicad_sch", "Power - USB pads, charger, 3.3 V, gauge, battery plug, power switch pads")
PADS(pwr, ["VBUS", "USB_DP", "USB_DN", "GND"], "USB-C board pads: VBUS, D+, D-, GND")
pwr.add(Part(ref("U"), "Power_Protection", "USBLC6-2SC6", "SRV05-4", {1: "USB_DP", 2: "GND", 3: "USB_DN", 4: "USB_DN", 5: "VBUS", 6: "USB_DP"},
             note="SRV05-4 (no-fee): 1 I/O1, 2 GND, 3 I/O2, 4 I/O3, 5 VCC, 6 I/O4 -> same nets as a USBLC6"))
pwr.add(Part(ref("U"), "Battery_Management", "BQ24074RGT", "BQ24074RGTR", {
    1: "CHG_TS", 2: "BAT", 3: "BAT", 4: "GND", 5: "+3V3", 6: "GND", 7: "CHG_nPGOOD", 8: "GND",
    9: "CHG_nCHG", 10: "SYS", 11: "SYS", 12: "CHG_ILIM", 13: "VBUS", 14: "CHG_TMR", 15: "CHG_ITERM",
    16: "CHG_ISET", 17: "GND"}, note="Charger with power path, EN2=1/EN1=0 (ILIM sets input limit)"))
C(pwr, "1u", "VBUS"); C(pwr, "10u", "VBUS"); C(pwr, "4.7u", "SYS"); C(pwr, "22u", "SYS"); C(pwr, "4.7u", "BAT")
R(pwr, "1.8k", "CHG_ISET", "GND", "Fast charge 494 mA (890 / 1.8k) = 0.33 C for the 1500 mAh cell; 0603 = no-fee part", fp="Resistor_SMD:R_0603_1608Metric")
R(pwr, "1.2k", "CHG_ILIM", "GND", "Input limit 1.34 A (1610 / 1.2k)")
R(pwr, "10k", "CHG_TS", "GND", "Battery without NTC: fixed 10k (datasheet)")
R(pwr, "47k", "CHG_TMR", "GND", "Safety timers")
R(pwr, "4.7k", "CHG_ITERM", "GND", "Ends at ~10% (0.03 x 4.7k / 1.8k = 78 mA)")
R(pwr, "10k", "+3V3", "CHG_nPGOOD"); LED(pwr, "Charge (red)", "CHG_LED_A", "CHG_nCHG"); R(pwr, "1k", "SYS", "CHG_LED_A")
pwr.add(Part(ref("J"), "Connector", "Conn_01x02_Socket", "Battery plug (JST-PH 2-pin)", {1: "BAT", 2: "GND"},
             "Connector_JST:JST_PH_B2B-PH-K_1x02_P2.00mm_Vertical", "Through-hole, on the back, soldered by you. CHECK the battery's wire order before plugging in"))
pwr.add(Part(ref("U"), SYM_LIB, "MAX17048", "MAX17048G+T10", {
    1: "GND", 2: "BAT", 3: "BAT", 4: "GND", 5: "GAUGE_nALRT", 6: "GND", 7: "I2C_SCL", 8: "I2C_SDA", 9: "GND"}, symbol=max17048_sym))
C(pwr, "1u", "BAT"); R(pwr, "10k", "+3V3", "GAUGE_nALRT")
R(pwr, "4.7k", "+3V3", "I2C_SCL"); R(pwr, "4.7k", "+3V3", "I2C_SDA")
PADS(pwr, ["SYS", "REG_EN", "GND"], "Power slide switch (wired): SYS / centre / GND")
R(pwr, "100k", "REG_EN", "GND", "Off if the switch wire comes loose")
pwr.add(Part(ref("U"), "Regulator_Switching", "TPS63001", "TPS63001DRCR", {
    1: "+3V3", 2: "BB_L2", 3: "GND", 4: "BB_L1", 5: "SYS", 6: "REG_EN", 7: "SYS", 8: "BB_VINA", 9: "GND",
    10: "+3V3", 11: "GND"}, "Package_SON:Texas_DRC0010J", "3.3 V buck-boost, forced PWM (plain footprint: JLCPCB charges extra for its 0.2 mm heat vias)"))
L(pwr, "1.5u", "BB_L1", "BB_L2", "Isat >= 2 A")
R(pwr, "100", "SYS", "BB_VINA"); C(pwr, "100n", "BB_VINA")
C(pwr, "10u", "SYS"); C(pwr, "10u", "SYS"); C(pwr, "22u", "+3V3"); C(pwr, "22u", "+3V3")
for n in ("VBUS", "SYS", "BAT", "+3V3", "GND"):
    TP(pwr, n)

# ------------------------------------------------------------ sheet: cartridge (same circuit as the final Pocket)
crt = Sheet("cartridge", "cartridge.kicad_sch", "Cartridge - translators, slot power with interlock, ribbon pads to the slot")
slot_nets = {1: "CART_VCC", 32: "GND", 2: "CB_PHI", 3: "CB_nWR", 4: "CB_nRD", 5: "CB_nCS", 30: "CB_nCS2", 31: "CB_nIRQ"}
slot_nets.update({6 + i: f"CB_AD{i}" for i in range(16)}); slot_nets.update({22 + i: f"CB_A{16 + i}" for i in range(8)})
slot_sym = box_symbol("Cartridge_Slot_GB_GBA", "J",
    left=[(str(i), n, "bidirectional") for i, n in sorted(slot_nets.items())[:16]],
    right=[(str(i), n, "bidirectional") for i, n in sorted(slot_nets.items())[16:]],
    footprint="Core:Cartridge_Slot_32P_P1.5mm", description="Game Boy (DMG-01 style) cartridge slot, soldered onto this board by you")
crt.add(Part(ref("J"), SYM_LIB, "Cartridge_Slot_GB_GBA", "Cartridge slot (Silent Modding DMG-01 style)", slot_nets,
             "Core:Cartridge_Slot_32P_P1.5mm", "Through-hole, you solder it; footprint from Gekkio/gb-hardware (CC BY 4.0)", symbol=slot_sym))
C(crt, "10u", "CART_VCC"); C(crt, "100n", "CART_VCC")
groups = [("AD0-7 (GB: A0-7)", "CART_DIR_AD", [f"AD{i}" for i in range(8)]),
          ("AD8-15 (GB: A8-15)", "CART_DIR_AD", [f"AD{i}" for i in range(8, 16)]),
          ("A16-23 (GB: D0-7)", "CART_DIR_D", [f"A{i}" for i in range(16, 24)]),
          ("Control, P4 to cartridge", "+3V3", ["PHI", "nWR", "nRD", "nCS", "nCS2", None, None, None])]
for title, dirnet, sigs in groups:
    nets = {1: "+3V3", 2: dirnet, 11: "GND", 12: "GND", 13: "GND", 22: "CART_nOE", 23: "CART_VCC", 24: "CART_VCC"}
    for i, s in enumerate(sigs):
        nets[3 + i] = f"CA_{s}" if s else "GND"
        nets[21 - i] = f"CB_{s}" if s else None
    crt.add(Part(ref("U"), "Logic_LevelTranslator", "SN74LVC8T245", "SN74LVC8T245PWR", nets,
                 "Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm", f"Translator: {title}. DIR high = P4 to cartridge"))
    C(crt, "100n", "+3V3"); C(crt, "100n", "CART_VCC")
crt.add(Part(ref("U"), SYM_LIB, "SN74LVC1T45DBV", "SN74LVC1T45DBVR", {1: "+3V3", 2: "GND", 3: "CA_nIRQ", 4: "CB_nIRQ", 5: "GND", 6: "CART_VCC"},
             note="GBA IRQ, cartridge to P4", symbol=lvc1t45_sym))
C(crt, "100n", "CART_VCC")
R(crt, "10k", "+3V3", "CART_nOE", "Translators off until enabled")
R(crt, "10k", "CART_DIR_AD", "GND"); R(crt, "10k", "CART_DIR_D", "GND")
for n in ("CB_nRD", "CB_nWR", "CB_nCS", "CB_nCS2"):
    R(crt, "100k", n, "CART_VCC")
# cartridge type: a slide switch you set (GB/GBC = 5 V, GBA = 3.3 V); 5 V needs the switch AND the firmware
crt.add(Part(ref("SW"), "Switch", "SW_SPDT", "Cartridge type switch: GB / GBA", {1: "+3V3", 2: "CART_GB", 3: "GND"},
             "Button_Switch_THT:SW_Slide_SPDT_Straight_CK_OS102011MS2Q", "Up = Game Boy (5 V allowed), down = GBA (3.3 V only)"))
crt.add(Part(ref("U"), "Regulator_Switching", "MT3608", "MT3608", {1: "C5_SW", 2: "GND", 3: "C5_FB", 4: "CART_5V_ON", 5: "SYS", 6: None},
             "Package_TO_SOT_SMD:SOT-23-6", "5 V boost for Game Boy cartridges"))
L(crt, "4.7u", "SYS", "C5_SW"); D(crt, "B5819WS", "C5_SW", "CART_5V")
R(crt, "75k", "CART_5V", "C5_FB", "5.1 V (Game Boy range 4.5-5.5 V)"); R(crt, "10k", "C5_FB", "GND")
C(crt, "22u", "CART_5V"); C(crt, "10u", "SYS")
PMOS(crt, "Si2301", "C5_G", "CART_5V", "CART_VCC", "5 V to the slot"); R(crt, "100k", "CART_5V", "C5_G")
NMOS(crt, "2N7002", "CART_5V_ON", "C5_MID", "C5_G", "Firmware asks for 5 V ...")
NMOS(crt, "2N7002", "CART_GB", "GND", "C5_MID", "... and only if the switch says Game Boy (interlock)")
PMOS(crt, "Si2301", "C3_G", "C3_MID", "+3V3", "3.3 V to the slot (back-to-back: 5 V can't flow back)")
PMOS(crt, "Si2301", "C3_G", "C3_MID", "CART_VCC", "3.3 V to the slot"); R(crt, "100k", "C3_MID", "C3_G")
NMOS(crt, "2N7002", "CART_3V3_ON", "GND", "C3_G")
R(crt, "100k", "CART_5V_ON", "GND"); R(crt, "100k", "CART_3V3_ON", "GND")
R(crt, "10k", "CART_VCC", "GND", "Discharge")
for n in ("CART_VCC", "CART_GB"):
    TP(crt, n)

# ------------------------------------------------------------ sheet: controls and sound
ctl = Sheet("controls", "controls.kicad_sch", "Controls and sound - button expander, button pads, amp module pads")
ctl.add(Part(ref("U"), "Interface_Expansion", "PCAL6416APW", "PCAL6416APWR", {
    1: "EXP_nINT", 2: "+3V3", 3: "EXP_nRST", 4: "CART_5V_ON", 5: "CART_3V3_ON", 6: "CART_nOE", 7: "CART_GB",
    8: "BTN_UP", 9: "BTN_DOWN", 10: "BTN_LEFT", 11: "BTN_RIGHT", 12: "GND",
    13: "BTN_A", 14: "BTN_B", 15: "BTN_START", 16: "BTN_SELECT", 17: "BTN_L", 18: "BTN_R", 19: "BTN_MENU", 20: "LCD_nRST",
    21: "GND", 22: "I2C_SCL", 23: "I2C_SDA", 24: "+3V3"},
    note="I2C 0x20. Port 0 push-pull (slot power, translator enable) + inputs; port 1 open-drain (buttons, screen reset)"))
C(ctl, "100n", "+3V3"); R(ctl, "10k", "+3V3", "EXP_nINT"); R(ctl, "10k", "+3V3", "EXP_nRST")
BTN_NETS = ["BTN_UP", "BTN_DOWN", "BTN_LEFT", "BTN_RIGHT", "BTN_A", "BTN_B", "BTN_START", "BTN_SELECT",
            "BTN_L", "BTN_R", "BTN_MENU", "GND"]
ctl.add(Part(ref("J"), "Connector_Generic", "Conn_02x06_Odd_Even", "Button pads: 11 buttons + common ground",
             {i + 1: n for i, n in enumerate(BTN_NETS)}, "Connector_PinHeader_2.54mm:PinHeader_2x06_P2.54mm_Vertical",
             "Each push button between its pad and GND (pull-ups inside the expander)"))
ctl.add(Part(ref("J"), "Connector_Generic", "Conn_01x02", "Speaker pads: +, -", {1: "SPK_P", 2: "SPK_N"},
             "Core:SpeakerPads_SMD_1x02_P2.5mm", "Wire the 20 mm speaker straight here (bridge-tied output, no ground)"))
# speaker amp on the board (same chip and circuit as the final Pocket; refs added last so the others don't change)
ctl.add(Part(ref("U"), "Audio", "MAX98357A", "MAX98357AETE+T", {
    1: "I2S_DOUT", 2: None, 3: "GND", 4: "AMP_SDMODE", 5: None, 6: None, 7: "SYS", 8: "SYS",
    9: "SPK_P", 10: "SPK_N", 11: "GND", 12: None, 13: None, 14: "I2S_LRCLK", 15: "GND", 16: "I2S_BCLK", 17: "GND"},
    "Package_DFN_QFN:TQFN-16-1EP_3x3mm_P0.5mm_EP1.23x1.23mm",
    "Mono speaker amp straight from the battery, left channel. GAIN_SLOT open = 9 dB. Always enabled (mutes itself without BCLK)"))
C(ctl, "10u", "SYS"); C(ctl, "100n", "SYS")
R(ctl, "100k", "+3V3", "AMP_SDMODE", "With the 100k inside: 1.6 V on SD_MODE (> 1.4 V) = left channel. Firmware sends mono on both")

write_symbol_lib(os.path.join(OUT, SYM_LIB + ".kicad_sym"), SYMS + [slot_sym])
root_parts = []
for net in ("GND", "VBUS", "CART_VCC", "CART_5V", "BB_VINA"):
    root_parts.append(Part(f"#FLG{len(root_parts) + 1:02d}", "power", "PWR_FLAG", "PWR_FLAG", {1: net}))
sheets = [mcu, pwr, crt, ctl]
write_root(PROJECT, sheets, root_parts, OUT, "Cartridge Pocket prototype core board")

count = defaultdict(list)
for s in sheets + [type("x", (), {"parts": root_parts})]:
    for p in s.parts:
        for num, n in p.nets.items():
            if n:
                count[n].append(f"{p.ref}.{num}")
single = {n: v for n, v in count.items() if len(v) == 1}
print("parts:", sum(len(s.parts) for s in sheets), "nets:", len(count))
if single:
    print("SINGLE-CONNECTION NETS:", single)
with open(os.path.join(OUT, "sym-lib-table"), "w", newline="\n") as f:
    f.write('(sym_lib_table\n  (version 7)\n  (lib (name "Core")(type "KiCad")(uri "${KIPRJMOD}/Core.kicad_sym")(options "")(descr "Pocket core board symbols"))\n)\n')
with open(os.path.join(OUT, "fp-lib-table"), "w", newline="\n") as f:
    f.write('(fp_lib_table\n  (version 7)\n  (lib (name "Core")(type "KiCad")(uri "${KIPRJMOD}/Core.pretty")(options "")(descr "Pocket core board footprints"))\n)\n')
pro = os.path.join(OUT, PROJECT + ".kicad_pro")
if not os.path.exists(pro):
    with open(pro, "w", newline="\n") as f:
        f.write('{\n  "meta": {\n    "filename": "%s.kicad_pro",\n    "version": 3\n  }\n}\n' % PROJECT)
