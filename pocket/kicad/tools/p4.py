"""ESP32-P4NRW32X: symbol pins, power wiring and GPIO map for the Pocket mini.

Pin table: esp32p4_pins.csv, taken from the ESP32-P4 datasheet (pre-release v0.7) and Espressif's
ESP32-P4 schematic checklist. Chip revision v3.x (the "X" part): pin 54 is VDD_HP_1.

GPIO budget (55 GPIOs, GPIO0-54):
  reserved  GPIO24/25 USB serial/JTAG (flashing over USB-C), GPIO35 boot strap, GPIO37/38 UART0 (log),
            GPIO39-44 microSD (SDMMC slot pins, 4-bit)
  cartridge GPIO16-23 + GPIO26-33 = AD0-15, GPIO0-7 = A16-23 (GB: D0-7), GPIO8-13 = PHI, /WR, /RD, /CS, /CS2, /IRQ,
            GPIO45-48 = /OE and the three direction lines
  other     GPIO14 Menu (LP pin, wakes from deep sleep), GPIO15 expander interrupt (LP pin, wakes too),
            GPIO49-51 I2S, GPIO52/53 I2C, GPIO54 backlight PWM, GPIO34 panel reset, GPIO36 panel TE
  Everything slow (D-pad, A/B, Start/Select, L/R, slot power, amp, card detect, charge state) is on the
  I2C button expander.
"""
import csv, os

HERE = os.path.dirname(os.path.abspath(__file__))
ROWS = list(csv.DictReader(open(os.path.join(HERE, "esp32p4_pins.csv"), encoding="utf-8")))

GPIO_NET = {
    **{16 + i: f"CA_AD{i}" for i in range(8)},          # GPIO16-23 -> AD0-7
    **{26 + i: f"CA_AD{8 + i}" for i in range(8)},      # GPIO26-33 -> AD8-15
    **{i: f"CA_A{16 + i}" for i in range(8)},           # GPIO0-7   -> A16-23
    8: "CA_PHI", 9: "CA_nWR", 10: "CA_nRD", 11: "CA_nCS", 12: "CA_nCS2", 13: "CA_nIRQ",
    45: "CART_nOE", 46: "CART_DIR_LO", 47: "CART_DIR_HI", 48: "CART_DIR_D",
    14: "BTN_MENU", 15: "EXP_nINT",
    24: "P4_USB_DN", 25: "P4_USB_DP", 35: "BOOT", 37: "UART_TX", 38: "UART_RX",
    39: "SD_D0", 40: "SD_D1", 41: "SD_D2", 42: "SD_D3", 43: "SD_CLK", 44: "SD_CMD",
    49: "I2S_BCLK", 50: "I2S_LRCLK", 51: "I2S_DOUT", 52: "I2C_SCL", 53: "I2C_SDA", 54: "BL_PWM",
    34: "LCD_nRST", 36: "LCD_TE",
}

POWER_NET = {
    "VDD_LP": "+3V3", "VDD_ANA": "+3V3", "VDD_LDO": "+3V3", "VDD_DCDCC": "+3V3", "VDD_BAT": "+3V3",
    "VDD_USBPHY": "+3V3", "VDD_IO_0": "+3V3", "VDD_IO_4": "+3V3", "VDD_IO_5": "+3V3", "VDD_IO_6": "+3V3",
    "VDD_HP_0": "VDD_HP", "VDD_HP_1": "VDD_HP", "VDD_HP_2": "VDD_HP", "VDD_HP_3": "VDD_HP",
    "VDDO_FLASH": "VDD_FLASH", "VDD_FLASHIO": "VDD_FLASH",
    "VDDO_PSRAM": "VDD_PSRAM", "VDD_PSRAM_0": "VDD_PSRAM", "VDD_PSRAM_1": "VDD_PSRAM",
    "VDDO_3": "VDD_MIPI", "VDD_MIPI_DPHY": "VDD_MIPI", "VDDO_4": "VDDO_4",
    "GND": "GND",
    "FLASH_CS": "FLASH_CS", "FLASH_Q": "FLASH_D1", "FLASH_WP": "FLASH_D2", "FLASH_HOLD": "FLASH_D3",
    "FLASH_CK": "FLASH_CLK", "FLASH_D": "FLASH_D0",
    "DSI_REXT": "DSI_REXT", "CSI_REXT": "CSI_REXT",
    "DSI_DATAP0": "DSI_D0_P", "DSI_DATAN0": "DSI_D0_N", "DSI_DATAP1": "DSI_D1_P", "DSI_DATAN1": "DSI_D1_N",
    "DSI_CLKP": "DSI_CLK_P", "DSI_CLKN": "DSI_CLK_N",
    "XTAL_P": "XTAL_P", "XTAL_N": "XTAL_N", "CHIP_PU": "CHIP_PU",
    "EN_DCDC": "EN_DCDC", "FB_DCDC": "FB_DCDC",
    # unused: camera (CSI lanes) and USB 2.0 high-speed
    "CSI_DATAP0": None, "CSI_DATAN0": None, "CSI_DATAP1": None, "CSI_DATAN1": None, "CSI_CLKP": None,
    "CSI_CLKN": None, "USB_DP": None, "USB_DM": None,
}

def _etype(row):
    n, t = row["pin_name"], row["type"].lower()
    if n.startswith("VDDO_"):
        return "power_out"
    if t == "power":
        return "power_in"
    if n.startswith("GPIO"):
        return "bidirectional"
    if n in ("FLASH_CS", "FLASH_CK", "EN_DCDC"):
        return "output"
    if n == "CHIP_PU":
        return "input"
    return "passive" if t == "analog" or "REXT" in n or "XTAL" in n else "bidirectional"

left, right = [], []
for row in ROWS:
    pin = (row["pin_number"], row["pin_name"], _etype(row))
    (right if row["pin_name"].startswith("GPIO") else left).append(pin)
right.sort(key=lambda p: int(p[1][4:]))
P4_SYMBOL_PINS = {"left": left, "right": right}

def p4_power_nets():
    nets = {}
    for row in ROWS:
        name = row["pin_name"]
        if name.startswith("GPIO"):
            continue
        if name not in POWER_NET:
            raise KeyError(f"ESP32-P4 pin {row['pin_number']} {name} has no connection decided")
        nets[row["pin_number"]] = POWER_NET[name]
    return nets

GPIO_MAP = {}
for row in ROWS:
    if row["pin_name"].startswith("GPIO"):
        GPIO_MAP[row["pin_number"]] = GPIO_NET.get(int(row["pin_name"][4:]))

# (kind, args...) added to the MCU sheet: decoupling per Espressif's reference schematic
P4_EXTRA_PARTS = [
    ("C", "10u", "+3V3"), ("C", "100n", "+3V3"), ("C", "100n", "+3V3"), ("C", "100n", "+3V3"),   # VDD_LP, VDD_ANA
    ("C", "10u", "+3V3"), ("C", "100n", "+3V3"),                                                # VDD_LDO
    ("C", "10u", "+3V3"), ("C", "100n", "+3V3"),                                                # VDD_DCDCC
    ("C", "10u", "+3V3"), ("C", "100n", "+3V3"),                                                # VDD_BAT
    ("C", "4.7u", "+3V3"), ("C", "100n", "+3V3"), ("C", "10n", "+3V3"),                         # VDD_USBPHY
    ("C", "100n", "+3V3"), ("C", "100n", "+3V3"), ("C", "100n", "+3V3"), ("C", "100n", "+3V3"),  # VDD_IO_0/4/5/6
    ("C", "10u", "VDD_HP"), ("C", "100n", "VDD_HP"), ("C", "100n", "VDD_HP"), ("C", "100n", "VDD_HP"),
    ("C", "100n", "VDD_HP"),
    ("C", "1u", "VDD_FLASH"), ("C", "100n", "VDD_FLASH"),
    ("C", "1u", "VDD_PSRAM"), ("C", "100n", "VDD_PSRAM"), ("C", "100n", "VDD_PSRAM"),
    ("C", "1u", "VDD_MIPI"), ("C", "100n", "VDD_MIPI"), ("C", "10n", "VDD_MIPI"),
    ("C", "1u", "VDDO_4", "GND", None, "Unused LDO output (spare 1.8 V for a panel that needs it)"),
    ("R", "4.02k", "DSI_REXT", "GND", "MIPI DSI bias, 1%"),
    ("R", "4.02k", "CSI_REXT", "GND", "MIPI CSI bias, 1% (camera unused)"),
]
