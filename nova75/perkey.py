"""Per-key backlight colours.

1. Switch to "user light" mode (lighting packet with mode 0x80, byte[9] = brightness):
   04 18 -> 04 13 (byte[8]=01) -> data -> 04 02 -> 04 F0
2. Send the colour table:
   04 18 -> 04 23 (byte[8]=09, RGB) -> 576 bytes in 9 packets (readback after the last)
   -> 04 02 -> 04 F0 (readback)

Table: 144 four-byte slots at light_index * 4: [light_index, R, G, B]; last 2 bytes AA 55.
"""
import argparse

from . import light
from .cli import parse_color, entry
from .device import command
from .layout import resolve_light

TABLE = 0x240


def build_table(colors):
    """colors: {light_index: (r, g, b)} -> 576-byte table."""
    buf = bytearray(TABLE)
    for idx, (r, g, b) in colors.items():
        if not 0 < idx < TABLE // 4 - 1:
            raise ValueError(f"light_index {idx} out of range")
        buf[idx * 4: idx * 4 + 4] = bytes([idx, r, g, b])
    buf[-2:] = b"\xaa\x55"
    return bytes(buf)


def build_mode_packet(brightness):
    p = bytearray(64)
    p[0] = light.USER_LIGHT
    p[9] = brightness
    p[14:16] = b"\xaa\x55"
    return bytes(p)


def send(dev, colors, brightness=5):
    """colors: {light_index: (r, g, b)}; unlisted keys are off."""
    light.send(dev, build_mode_packet(brightness))
    dev.begin()
    dev.feature(command(0x04, 0x23, byte8=0x09))
    dev.send_chunks(build_table(colors))
    dev.apply()
    dev.finalize(readback=True)


@entry
def main():
    from .layout import KEYS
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
    colors = {name: a.all for name in KEYS} if a.all else {}
    for item in a.assign:
        name, _, col = item.partition("=")
        try:
            resolve_light(name)
            colors[name.lower()] = parse_color(col)
        except (ValueError, argparse.ArgumentTypeError) as e:
            ap.error(str(e))
    if not colors:
        ap.error("nothing to set; give --all and/or KEY=RRGGBB")
    from .api import Nova75
    with Nova75() as kb:
        kb.set_key_colors(colors, a.brightness)
    print(f"set {len(colors)} keys")


if __name__ == "__main__":
    main()
