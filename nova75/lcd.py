"""Upload an image or GIF to the AULA NOVA75 LCD (Sonix 0C45:800A).

Protocol (from parsiya/f108-pro, MIT; the F108 Pro shares the VID/PID and
interface layout):

  iface 3, usage page 0xFF13, 64-byte feature reports:
      04 18            begin   (GET_REPORT readback, byte[3]=01 is ACK)
      04 72 <slot> .. header  (bytes 8-9 = page count, uint16 LE)
      04 02            apply
  iface 2, usage page 0xFF68, interrupt OUT:
      4096-byte data pages, 64-byte ack on interrupt IN after each page.
      Do NOT send pages as SET_REPORT control transfers: that crashes firmware.

Buffer layout: 256-byte header (byte0 = frame count, byte1..N = per-frame
delay in centiseconds / 2, min 1, rest 0xFF), then RGB565 little-endian
240x135 frames packed back to back, padded with 0xFF to a 4096 multiple.

The firmware does not bounds-check uploads; oversized uploads overwrite the
built-in menu graphics. Frames are capped at MAX_FRAMES (the vendor limit) for that reason.
"""
import argparse
import math
import sys
import time

import hid
from PIL import Image, ImageOps, ImageSequence

VID, PID = 0x0C45, 0x800A
W, H = 240, 135
PAGE = 4096
HDR = 256
MAX_FRAMES = 107  # gif_maxframes from the official NOVA75 driver; firmware does not enforce it.
DELAY = 0.035


def open_iface(usage_page):
    for d in hid.enumerate(VID, PID):
        if d["usage_page"] == usage_page:
            dev = hid.device()
            dev.open_path(d["path"])
            return dev
    sys.exit(f"interface {hex(usage_page)} not found; is the keyboard plugged in by cable?")


def load_frames(path, fit):
    im = Image.open(path)
    frames, delays = [], []
    for fr in ImageSequence.Iterator(im):
        rgb = fr.convert("RGB")
        if fit == "fill":
            rgb = ImageOps.fit(rgb, (W, H), method=Image.LANCZOS)
        else:
            rgb = ImageOps.pad(rgb, (W, H), method=Image.LANCZOS, color=(0, 0, 0))
        frames.append(rgb)
        delays.append(fr.info.get("duration", 100))
        if len(frames) == MAX_FRAMES:
            print(f"warning: truncated to {MAX_FRAMES} frames", file=sys.stderr)
            break
    return frames, delays


def build_buffer(frames, delays):
    data = bytearray(b"\xff" * HDR)
    data[0] = len(frames)
    for i, ms in enumerate(delays):
        data[1 + i] = max(1, min(255, ms // 20))
    for fr in frames:
        px = fr.tobytes()
        for r, g, b in zip(px[0::3], px[1::3], px[2::3]):
            v = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
            data += v.to_bytes(2, "little")
    pages = math.ceil(len(data) / PAGE)
    data += b"\xff" * (pages * PAGE - len(data))
    return bytes(data), pages


def feature(cfg, payload, readback=True):
    rep = bytearray(64)
    rep[: len(payload)] = payload
    cfg.send_feature_report(b"\x00" + bytes(rep))
    time.sleep(DELAY)
    if readback:
        r = bytes(cfg.get_feature_report(0, 65))
        time.sleep(DELAY)
        if len(r) < 5 or r[4] != 0x01:  # r[0] is the report ID
            sys.exit(f"no ACK for {bytes(payload[:2]).hex(' ')}: {r[:8].hex(' ')}")
        return r


def upload(buf, pages, slot):
    cfg, lcd = open_iface(0xFF13), open_iface(0xFF68)
    feature(cfg, [0x04, 0x18])
    hdr = bytearray(64)
    hdr[0:3] = bytes([0x04, 0x72, slot])
    hdr[8], hdr[9] = pages & 0xFF, pages >> 8
    feature(cfg, hdr)
    for i in range(pages):
        if lcd.write(b"\x00" + buf[i * PAGE:(i + 1) * PAGE]) < 0:
            sys.exit(f"write failed on page {i + 1}: {lcd.error()}")
        if not lcd.read(64, 300):
            print(f"\nwarning: no ack for page {i + 1}", file=sys.stderr)
        print(f"\rpage {i + 1}/{pages}", end="", flush=True)
    print()
    feature(cfg, [0x04, 0x02])


def main():
    ap = argparse.ArgumentParser(description="Upload an image or GIF to the AULA NOVA75 screen.")
    ap.add_argument("image", nargs="?", help="PNG/JPG/GIF; resized to 240x135")
    ap.add_argument("--fit", choices=["fill", "pad"], default="fill",
                    help="fill = crop to fill the screen, pad = letterbox (default: fill)")
    ap.add_argument("--preview", metavar="PNG", help="write the resized first frame here and exit")
    ap.add_argument("--slot", type=int, default=1, help="image slot (default: 1)")
    ap.add_argument("--probe", action="store_true", help="read one config report and exit")
    a = ap.parse_args()

    if a.probe:
        print(bytes(open_iface(0xFF13).get_feature_report(0, 65)).hex(" "))
        return
    if not a.image:
        ap.error("image is required")

    frames, delays = load_frames(a.image, a.fit)
    if a.preview:
        frames[0].save(a.preview)
        print(f"{len(frames)} frame(s); preview written to {a.preview}")
        return

    buf, pages = build_buffer(frames, delays)
    print(f"{len(frames)} frame(s), {pages} pages -> slot {a.slot}")
    upload(buf, pages, a.slot)
    print("done")


if __name__ == "__main__":
    main()
