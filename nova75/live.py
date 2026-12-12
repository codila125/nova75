"""Real-time per-key lighting (the driver's "Real-time Lighting").

Decoded from DeviceDriver.exe 1.0.0.4 (sender at 0x427f60, fast send at 0x44efa0):
  04 20, byte[8] = 08 (RGB)            command, with readback (ACK)
  512 bytes = 8 x 64-byte packets      entries [light_index, R, G, B]; no readback, ~5 ms apart
  04 02                                apply, with readback
No 04 18 begin, no 04 F0, no trailer. Entries are packed in order (not at light_index*4);
byte 0 of each entry says which key it is. Nothing is written to flash, so frames can be
sent continuously.
"""
import argparse
import colorsys
import math
import time

from .cli import entry
from .device import Device, command
from .layout import KEYS

FRAME = 512
PACKET_GAP = 0.005


def build_frame(colors):
    """{light_index: (r, g, b)} -> 512-byte frame of packed [index, R, G, B] entries."""
    if len(colors) > FRAME // 4:
        raise ValueError(f"at most {FRAME // 4} keys per frame")
    buf = bytearray(FRAME)
    for i, (idx, (r, g, b)) in enumerate(sorted(colors.items())):
        buf[i * 4: i * 4 + 4] = bytes([idx, r, g, b])
    return bytes(buf)


class Live:
    """Stream frames: Live(dev).frame({light_index: (r, g, b)}). Nothing is written to flash."""

    def __init__(self, dev=None):
        self.dev = dev or Device()

    def frame(self, colors):
        """colors: {light_index: (r, g, b)}; keys not listed are off."""
        buf = build_frame(colors)
        self.dev.feature(command(0x04, 0x20, byte8=0x08), check_ack=False, delay=PACKET_GAP)
        self.dev.send_chunks(buf, readback_last=False, delay=PACKET_GAP)
        self.dev.feature(command(0x04, 0x02), check_ack=False, delay=PACKET_GAP)


def rainbow_wave(t, speed=0.25):
    out = {}
    for k in KEYS.values():
        h = (k["col"] / 15 - t * speed) % 1.0
        r, g, b = colorsys.hsv_to_rgb(h, 1, 1)
        out[k["light_index"]] = (int(r * 255), int(g * 255), int(b * 255))
    return out


@entry
def main():
    ap = argparse.ArgumentParser(description="Real-time lighting demo (rainbow wave).")
    ap.add_argument("--seconds", type=float, default=10)
    a = ap.parse_args()
    live = Live()
    n, t0 = 0, time.monotonic()
    while (t := time.monotonic() - t0) < a.seconds:
        live.frame(rainbow_wave(t))
        n += 1
    print(f"{n} frames in {t:.1f}s = {n / t:.1f} fps")


if __name__ == "__main__":
    main()
