"""Remap keys on the AULA NOVA75 (normal layer or Fn layer).

Sequence: 04 18 -> 04 11 (normal) / 04 27 (Fn), byte[8]=09 -> 576-byte table in
9 packets (readback after the last) -> 04 02 -> 04 F0 (readback).

The table holds 144 four-byte slots at key_index * 4; the last two bytes are AA 55.
Each send REPLACES the whole layer: keys not listed go back to their default.

Slot formats:
  00 00 00 00        default (no remap)
  02 <mods> <hid> 00 key, optionally with modifiers (mods: HID bitmask, LCtrl=01 ... RWin=80)
  03 <usage> 00 00   consumer/media key
  06 <macro> <loops> 00  run a stored macro (see macro.py)
"""
import argparse

from .device import CONFIG_PAGE, apply, begin, feature, open_iface
from .layout import KEYS

TABLE = 0x240
MODS = {"lctrl": 0x01, "ctrl": 0x01, "lshift": 0x02, "shift": 0x02, "lalt": 0x04, "alt": 0x04, "opt": 0x04,
        "lwin": 0x08, "win": 0x08, "cmd": 0x08, "rctrl": 0x10, "rshift": 0x20, "ralt": 0x40, "rwin": 0x80, "rcmd": 0x80}
MEDIA = {"play": 0xCD, "stop": 0xB7, "prev": 0xB6, "next": 0xB5, "volup": 0xE9, "voldown": 0xEA, "mute": 0xE2}
# Extra target keys that aren't on the board.
EXTRA_HID = {"insert": 0x49, "home": 0x4A, "printscreen": 0x46, "scrolllock": 0x47, "pause": 0x48,
             "menu": 0x65, "ralt": 0xE6, "rwin": 0xE7,
             **{f"f{n}": 0x68 + n - 13 for n in range(13, 25)}}


def target_hid(name):
    if name in KEYS:
        return KEYS[name]["hid"]
    if name in EXTRA_HID:
        return EXTRA_HID[name]
    raise ValueError(f"unknown target key {name!r}")


def parse_action(spec):
    """'a', 'lctrl', 'cmd+c', 'ctrl+shift+t', 'mute', 'default' -> 4-byte slot."""
    spec = spec.lower()
    if spec in ("default", "none"):
        return bytes(4)
    if spec in MEDIA:
        return bytes([0x03, MEDIA[spec], 0, 0])
    if spec.startswith("macro:"):  # macro:N or macro:N:LOOPS
        _, n, *loops = spec.split(":")
        return bytes([0x06, int(n), int(loops[0]) if loops else 1, 0])
    *mod_parts, last = spec.split("+")
    mods = 0
    for m in mod_parts:
        if m not in MODS:
            raise ValueError(f"{m!r} is not a modifier")
        mods |= MODS[m]
    if last in MODS:  # bare or trailing modifier, e.g. 'lctrl' or 'ctrl+shift'
        return bytes([0x02, mods | MODS[last], 0, 0])
    return bytes([0x02, mods, target_hid(last), 0])


def build_table(remaps):
    """remaps: {key_index: 4-byte slot}"""
    buf = bytearray(TABLE)
    for idx, slot in remaps.items():
        buf[idx * 4: idx * 4 + 4] = slot
    buf[-2:] = b"\xaa\x55"
    return bytes(buf)


def send(remaps, fn_layer=False):
    cfg = open_iface(CONFIG_PAGE)
    begin(cfg)
    feature(cfg, bytes([0x04, 0x27 if fn_layer else 0x11, 0, 0, 0, 0, 0, 0, 0x09]))
    table = build_table(remaps)
    for i in range(0, TABLE, 64):
        feature(cfg, table[i:i + 64], readback=(i + 64 == TABLE), check_ack=False)
    apply(cfg)
    feature(cfg, [0x04, 0xF0], check_ack=False)


def main():
    ap = argparse.ArgumentParser(
        description="Remap NOVA75 keys. Each call replaces the whole layer; unlisted keys revert to default.",
        epilog="Examples: capslock=lctrl   end=cmd+c   f1=mute   end=macro:0   --reset")
    ap.add_argument("assign", nargs="*", help="KEY=ACTION (KEY from --list; ACTION is a key, mod+key, or media)")
    ap.add_argument("--fn", action="store_true", help="edit the Fn layer instead of the normal layer")
    ap.add_argument("--reset", action="store_true", help="clear all remaps on the layer")
    ap.add_argument("--list", action="store_true", help="list key names, modifiers and media actions")
    ap.add_argument("--dry-run", action="store_true", help="print non-empty slots without sending")
    a = ap.parse_args()

    if a.list:
        print("keys: ", " ".join(KEYS))
        print("extra targets:", " ".join(EXTRA_HID))
        print("modifiers:", " ".join(MODS))
        print("media:", " ".join(MEDIA))
        print("macros: macro:N or macro:N:LOOPS (upload with nova75-macro)")
        return
    if not a.assign and not a.reset:
        ap.error("give KEY=ACTION pairs or --reset")
    remaps = {}
    for item in a.assign:
        src, _, act = item.partition("=")
        if src.lower() not in KEYS:
            ap.error(f"unknown key {src!r}; see --list")
        try:
            remaps[KEYS[src.lower()]["key_index"]] = parse_action(act)
        except ValueError as e:
            ap.error(str(e))
    if a.dry_run:
        for idx, slot in sorted(remaps.items()):
            print(f"key_index {idx:3d} @0x{idx * 4:03x}: {slot.hex(' ')}")
        return
    send(remaps, a.fn)
    layer = "Fn" if a.fn else "normal"
    print(f"{layer} layer: {len(remaps)} remap(s) set, all other keys default")


if __name__ == "__main__":
    main()
