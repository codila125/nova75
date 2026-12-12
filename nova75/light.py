"""Built-in backlight effects.

Sequence: 04 18 begin (rb) -> 04 13 init, byte[8]=01 (rb) -> data (no rb)
-> 04 02 apply (rb) -> 04 F0 finalize (no rb). Data packet:

  0 mode | 1-3 R G B | 8 colorful | 9 brightness | 10 speed | 11 direction | 14-15 AA 55
"""
import argparse

from .cli import parse_color, entry
from .device import Device, command

MODES = {
    "off": 0, "static": 1, "singleon": 2, "singleoff": 3, "glittering": 4,
    "fluttering": 5, "colourful": 6, "breath": 7, "spectrum": 8, "outward": 9,
    "scrolling": 10, "rolling": 11, "rotating": 12, "explode": 13, "launch": 14,
    "ripples": 15, "flowing": 16, "pulsating": 17, "tilt": 18, "shuttle": 19,
}
USER_LIGHT = 0x80  # per-key "user light" mode, see perkey.py
MAX_LEVEL = 5      # brightness and speed are 0-5 (6 looks the same as 5)


def mode_id(mode):
    """'ripples' or 15 -> 15."""
    if isinstance(mode, str):
        try:
            return MODES[mode.lower()]
        except KeyError:
            raise ValueError(f"unknown effect {mode!r}; one of {', '.join(MODES)}") from None
    return int(mode)


def build_packet(mode, rgb=(255, 255, 255), rainbow=False, brightness=5, speed=3, direction=0):
    for name, v in (("brightness", brightness), ("speed", speed)):
        if not 0 <= v <= MAX_LEVEL:
            raise ValueError(f"{name} must be 0-{MAX_LEVEL}")
    p = bytearray(64)
    p[0] = mode_id(mode)
    if p[0]:
        p[1:4] = bytes(rgb)
        p[8] = 1 if rainbow else 0
        p[9] = brightness
        p[10] = speed
        p[11] = direction
    p[14], p[15] = 0xAA, 0x55  # uint16 0x55AA, little-endian
    return bytes(p)


def send(dev, packet):
    dev.begin()
    dev.feature(command(0x04, 0x13, byte8=0x01))
    dev.feature(packet, readback=False)
    dev.apply()
    dev.finalize()


@entry
def main():
    ap = argparse.ArgumentParser(description="Set the AULA NOVA75 backlight effect.")
    ap.add_argument("mode", choices=list(MODES), help="effect name")
    ap.add_argument("-c", "--color", type=parse_color, default=(255, 255, 255), help="RRGGBB (default ffffff)")
    ap.add_argument("-r", "--rainbow", action="store_true", help="use multicolour instead of --color")
    ap.add_argument("-b", "--brightness", type=int, default=5, choices=range(6), metavar="0-5", help="default 5 (max)")
    ap.add_argument("-s", "--speed", type=int, default=3, choices=range(6), metavar="0-5", help="default 3")
    ap.add_argument("-d", "--direction", type=int, default=0, choices=[0, 1])
    ap.add_argument("--dry-run", action="store_true", help="print the data packet without sending it")
    a = ap.parse_args()
    pkt = build_packet(a.mode, a.color, a.rainbow, a.brightness, a.speed, a.direction)
    if a.dry_run:
        print(pkt.hex(" "))
        return
    from .api import Nova75
    with Nova75() as kb:
        kb.set_effect(a.mode, a.color, a.rainbow, a.brightness, a.speed, a.direction)
    print(f"set {a.mode}")


if __name__ == "__main__":
    main()
