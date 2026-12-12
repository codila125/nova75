"""Set per-key backlight colours on the AULA NOVA75.

1. Switch to "user light" mode (lighting packet with mode 0x80, byte[9] = brightness):
   04 18 -> 04 13 (byte[8]=01) -> data -> 04 02 -> 04 F0
2. Send the colour table:
   04 18 -> 04 23 (byte[8]=09, RGB) -> 576 bytes in 9 packets (readback after the last)
   -> 04 02 -> 04 F0 (readback)

Table: 144 four-byte slots at light_index * 4: [light_index, R, G, B]; last 2 bytes are the trailer.
light_index values come from layout.json (extracted from the official driver).
"""
import argparse

from .device import CONFIG_PAGE, apply, begin, feature, open_iface
from .layout import KEYS as ALL_KEYS

TABLE = 0x240
KEYS = {name: k["light_index"] for name, k in ALL_KEYS.items()}


def parse_color(s):
    s = s.lstrip("#")
    if len(s) != 6:
        raise argparse.ArgumentTypeError(f"bad colour {s!r}; use RRGGBB")
    return tuple(bytes.fromhex(s))


def build_table(colors, trailer=b"\xaa\x55"):
    """colors: {light_index: (r, g, b)}"""
    buf = bytearray(TABLE)
    for idx, (r, g, b) in colors.items():
        buf[idx * 4: idx * 4 + 4] = bytes([idx, r, g, b])
    buf[-2:] = trailer
    return bytes(buf)


def set_keys(colors, brightness=5, trailer=b"\xaa\x55"):
    cfg = open_iface(CONFIG_PAGE)

    begin(cfg)
    feature(cfg, bytes([0x04, 0x13, 0, 0, 0, 0, 0, 0, 0x01]))
    mode = bytearray(64)
    mode[0] = 0x80
    mode[9] = brightness
    mode[14:16] = trailer
    feature(cfg, mode, readback=False)
    apply(cfg)
    feature(cfg, [0x04, 0xF0], readback=False)

    begin(cfg)
    feature(cfg, bytes([0x04, 0x23, 0, 0, 0, 0, 0, 0, 0x09]))
    table = build_table(colors, trailer)
    for i in range(0, TABLE, 64):
        feature(cfg, table[i:i + 64], readback=(i + 64 == TABLE), check_ack=False)
    apply(cfg)
    feature(cfg, [0x04, 0xF0], check_ack=False)


def main():
    ap = argparse.ArgumentParser(
        description="Set per-key colours. Example: nova75-perkey --all 000030 w=ff0000 a=ff0000 s=ff0000 d=ff0000")
    ap.add_argument("assign", nargs="*", help="KEY=RRGGBB (see --list for names)")
    ap.add_argument("--all", type=parse_color, help="colour for every key not assigned explicitly")
    ap.add_argument("-b", "--brightness", type=int, default=5, choices=range(6), metavar="0-5", help="default 5 (max)")
    ap.add_argument("--list", action="store_true", help="list key names")
    a = ap.parse_args()

    if a.list:
        print(" ".join(KEYS))
        return
    colors = {idx: a.all for idx in KEYS.values()} if a.all else {}
    for item in a.assign:
        name, _, col = item.partition("=")
        if name.lower() not in KEYS:
            ap.error(f"unknown key {name!r}; see --list")
        colors[KEYS[name.lower()]] = parse_color(col)
    if not colors:
        ap.error("nothing to set; give --all and/or KEY=RRGGBB")
    set_keys(colors, a.brightness)
    print(f"set {len(colors)} keys")


if __name__ == "__main__":
    main()
