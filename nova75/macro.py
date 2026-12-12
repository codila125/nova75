"""Stored macros (bind them to keys with a remap action "macro:N").

Upload (replaces all macros): 04 19 (rb) -> 04 15, byte[8] = packet count (rb)
-> N x 64-byte packets (rb after last) -> 04 02 (rb). No 04 18 begin.

Buffer: 100 header slots x 4 bytes (u16 LE offset of the macro's block, 00 00;
FF FF FF FF = empty), then per macro: u16 LE event count + 6 zero bytes, then
4-byte events [delay_lo, delay_hi, code, flag]:
  B0 key down | 30 key up | 90 mouse down | 10 mouse up | 50 delay (ms in bytes 0-1, min 10)
Every key/mouse event must be followed by a delay event (the driver always does this;
without it the firmware stalls). The event count includes the delay events.
Padded to a multiple of 64 with the trailer in the last two bytes.
Size limit: (macros + events) * 8 <= 2700.

Bind with a remap slot: 06 <macro index> <loops> 00.
"""
import argparse

from .cli import entry
from .device import command
from .layout import KEYS
from .remap import EXTRA_HID, MODS

HEADER_SLOTS = 100
DOWN, UP, DELAY = 0xB0, 0x30, 0x50
MIN_DELAY = 10
MOD_HID = {"ctrl": 0xE0, "lctrl": 0xE0, "shift": 0xE1, "lshift": 0xE1, "alt": 0xE2, "opt": 0xE2, "lalt": 0xE2,
           "cmd": 0xE3, "win": 0xE3, "lwin": 0xE3, "rctrl": 0xE4, "rshift": 0xE5, "ralt": 0xE6, "rcmd": 0xE7, "rwin": 0xE7}
CHARS = {**{c: (0x04 + i, False) for i, c in enumerate("abcdefghijklmnopqrstuvwxyz")},
         **{c.upper(): (0x04 + i, True) for i, c in enumerate("abcdefghijklmnopqrstuvwxyz")},
         **{c: (0x1E + i, False) for i, c in enumerate("1234567890")},
         **{c: (0x1E + i, True) for i, c in enumerate("!@#$%^&*()")},
         " ": (0x2C, False), "\n": (0x28, False), "\t": (0x2B, False),
         "-": (0x2D, False), "_": (0x2D, True), "=": (0x2E, False), "+": (0x2E, True),
         "[": (0x2F, False), "{": (0x2F, True), "]": (0x30, False), "}": (0x30, True),
         "\\": (0x31, False), "|": (0x31, True), ";": (0x33, False), ":": (0x33, True),
         "'": (0x34, False), '"': (0x34, True), "`": (0x35, False), "~": (0x35, True),
         ",": (0x36, False), "<": (0x36, True), ".": (0x37, False), ">": (0x37, True),
         "/": (0x38, False), "?": (0x38, True)}


def ev(code, flag, delay=0):
    return bytes([delay & 0xFF, delay >> 8, code, flag])


def text_events(text):
    out = []
    for ch in text:
        if ch not in CHARS:
            raise ValueError(f"can't type {ch!r}")
        code, shift = CHARS[ch]
        if shift:
            out.append(ev(0xE1, DOWN))
        out += [ev(code, DOWN), ev(code, UP)]
        if shift:
            out.append(ev(0xE1, UP))
    return out


def combo_events(spec):
    """'cmd+shift+4' -> press all in order, release in reverse."""
    codes = []
    for p in spec.lower().split("+"):
        if p in MOD_HID:
            codes.append(MOD_HID[p])
        elif p in KEYS:
            codes.append(KEYS[p]["hid"])
        elif p in EXTRA_HID:
            codes.append(EXTRA_HID[p])
        else:
            raise ValueError(f"unknown key {p!r}")
    return [ev(c, DOWN) for c in codes] + [ev(c, UP) for c in reversed(codes)]


def parse_steps(steps):
    """Steps: 'text:hello', 'key:cmd+c', 'delay:100'.

    Like the vendor driver, every key event is followed by a delay event (min 10 ms);
    an explicit delay: step sets the delay after the preceding key event. Without
    these delay events the firmware stalls after the first key-down.
    """
    keys = []  # list of [event, delay_ms]
    for s in steps:
        kind, _, val = s.partition(":")
        if kind == "text":
            keys += [[e, MIN_DELAY] for e in text_events(val)]
        elif kind == "key":
            keys += [[e, MIN_DELAY] for e in combo_events(val)]
        elif kind == "delay":
            if not keys:
                raise ValueError("a macro can't start with a delay")
            keys[-1][1] = max(MIN_DELAY, min(0xFFFF, int(val)))
        else:
            raise ValueError(f"bad step {s!r}; use text:..., key:..., delay:MS")
    events = []
    for e, d in keys:
        events += [e, ev(0, DELAY, d)]
    return events


def build_buffer(macros, trailer=b"\xaa\x55"):
    """macros: list of event lists (index = macro number)."""
    if len(macros) > HEADER_SLOTS:
        raise ValueError(f"at most {HEADER_SLOTS} macros")
    if (len(macros) + sum(map(len, macros))) * 8 > 2700:
        raise ValueError("macros too large (limit: (macros + events) * 8 <= 2700)")
    head = bytearray(b"\xff" * (HEADER_SLOTS * 4))
    data = bytearray()
    for i, events in enumerate(macros):
        if not events:
            continue
        off = len(head) + len(data)
        head[i * 4: i * 4 + 4] = bytes([off & 0xFF, off >> 8, 0, 0])
        data += len(events).to_bytes(2, "little") + bytes(6) + b"".join(events)
    buf = head + data
    buf += bytes((-(len(buf) + 2)) % 64) + trailer
    return bytes(buf)


def send(dev, buf):
    """Upload a buffer from build_buffer(). Replaces every stored macro."""
    n = len(buf) // 64
    dev.feature(command(0x04, 0x19))
    dev.feature(command(0x04, 0x15, byte8=n))
    dev.send_chunks(buf)
    dev.apply()
    return n


@entry
def main():
    ap = argparse.ArgumentParser(
        description="Upload macros to the NOVA75 (replaces all stored macros). Bind with: nova75-remap KEY=macro:N",
        epilog='Example: nova75-macro --macro "text:hello world" --macro "key:cmd+c" "delay:50" "key:cmd+v"')
    ap.add_argument("--macro", nargs="+", action="append", metavar="STEP", default=[],
                    help="one macro (index 0, 1, ...): steps text:..., key:mod+key, delay:MS")
    ap.add_argument("--clear", action="store_true", help="delete all stored macros")
    ap.add_argument("--dry-run", action="store_true", help="print the buffer without sending")
    a = ap.parse_args()
    if not a.macro and not a.clear:
        ap.error("give --macro ... or --clear")
    try:
        macros = [parse_steps(m) for m in a.macro]
    except ValueError as e:
        ap.error(str(e))
    if a.dry_run:
        buf = build_buffer(macros)
        for i in range(0, len(buf), 16):
            if buf[i:i + 16] != b"\xff" * 16:
                print(f"{i:04x}: {buf[i:i + 16].hex(' ')}")
        return
    from .api import Nova75
    with Nova75() as kb:
        n = kb.set_macros(a.macro)
    print(f"uploaded {len(macros)} macro(s) in {n} packets")


if __name__ == "__main__":
    main()
