"""Set the AULA NOVA75 backlight effect.

Sequence: 04 18 begin (rb) -> 04 13 init, byte[8]=01 (rb) -> data (no rb)
-> 04 02 apply (rb) -> 04 F0 finalize (no rb). Data packet:

  0 mode | 1-3 R G B | 8 colorful | 9 brightness | 10 speed | 11 direction | 14-15 AA 55
"""
import argparse

from .device import CONFIG_PAGE, apply, begin, feature, open_iface

MODES = {
    "off": 0, "static": 1, "singleon": 2, "singleoff": 3, "glittering": 4,
    "fluttering": 5, "colourful": 6, "breath": 7, "spectrum": 8, "outward": 9,
    "scrolling": 10, "rolling": 11, "rotating": 12, "explode": 13, "launch": 14,
    "ripples": 15, "flowing": 16, "pulsating": 17, "tilt": 18, "shuttle": 19,
}


def parse_color(s):
    s = s.lstrip("#")
    if len(s) != 6:
        raise argparse.ArgumentTypeError("colour must be RRGGBB hex, e.g. ffffff")
    return tuple(bytes.fromhex(s))


def build_packet(mode, rgb=(255, 255, 255), rainbow=False, brightness=5, speed=3, direction=0):
    p = bytearray(64)
    p[0] = mode
    if mode:
        p[1:4] = bytes(rgb)
        p[8] = 1 if rainbow else 0
        p[9] = brightness
        p[10] = speed
        p[11] = direction
    p[14], p[15] = 0xAA, 0x55  # uint16 0x55AA, little-endian
    return bytes(p)


def set_effect(packet):
    cfg = open_iface(CONFIG_PAGE)
    begin(cfg)
    init = bytearray(64)
    init[0:2] = b"\x04\x13"
    init[8] = 0x01
    feature(cfg, init)
    feature(cfg, packet, readback=False)
    apply(cfg)
    feature(cfg, [0x04, 0xF0], readback=False)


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
    pkt = build_packet(MODES[a.mode], a.color, a.rainbow, a.brightness, a.speed, a.direction)
    if a.dry_run:
        print(pkt.hex(" "))
        return
    set_effect(pkt)
    print(f"set {a.mode}")


if __name__ == "__main__":
    main()
