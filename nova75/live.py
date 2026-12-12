"""Real-time per-key lighting for the AULA NOVA75 (the driver's "Real-time Lighting").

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

from .device import CONFIG_PAGE, open_iface
from .layout import KEYS

FRAME = 512
PACKET_GAP = 0.005


class Live:
    def __init__(self):
        self.cfg = open_iface(CONFIG_PAGE)

    def _cmd(self, payload):
        rep = bytearray(64)
        rep[: len(payload)] = payload
        self.cfg.send_feature_report(b"\x00" + bytes(rep))
        time.sleep(PACKET_GAP)
        return bytes(self.cfg.get_feature_report(0, 65))

    def frame(self, colors):
        """colors: {light_index: (r, g, b)}; keys not listed are off."""
        buf = bytearray(FRAME)
        for i, (idx, (r, g, b)) in enumerate(sorted(colors.items())):
            buf[i * 4: i * 4 + 4] = bytes([idx, r, g, b])
        self._cmd(bytes([0x04, 0x20, 0, 0, 0, 0, 0, 0, 0x08]))
        for i in range(0, FRAME, 64):
            self.cfg.send_feature_report(b"\x00" + bytes(buf[i:i + 64]))
            time.sleep(PACKET_GAP)
        self._cmd(bytes([0x04, 0x02]))


def rainbow_wave(t, speed=0.25):
    out = {}
    for k in KEYS.values():
        h = (k["col"] / 15 - t * speed) % 1.0
        r, g, b = colorsys.hsv_to_rgb(h, 1, 1)
        out[k["light_index"]] = (int(r * 255), int(g * 255), int(b * 255))
    return out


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
