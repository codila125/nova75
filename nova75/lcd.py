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
import warnings

from PIL import Image, ImageOps, ImageSequence

from .cli import entry
from .device import TransferError, command

W, H = 240, 135
PAGE = 4096
HDR = 256
MAX_FRAMES = 107  # gif_maxframes from the official NOVA75 driver; firmware does not enforce it.


def load_frames(image, fit="fill"):
    """Path or PIL image (GIFs keep their frames) -> (frames, delays_ms), resized to 240x135.

    fit: 'fill' crops to fill the screen, 'pad' letterboxes. Truncates to MAX_FRAMES with a warning.
    """
    if fit not in ("fill", "pad"):
        raise ValueError("fit must be 'fill' or 'pad'")
    im = image if isinstance(image, Image.Image) else Image.open(image)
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
            if getattr(im, "n_frames", 1) > MAX_FRAMES:
                warnings.warn(f"truncated to {MAX_FRAMES} frames (the keyboard's limit)")
            break
    return frames, delays


def build_buffer(frames, delays):
    """Frames (240x135 RGB) and delays (ms) -> (buffer, page_count)."""
    if not 1 <= len(frames) <= MAX_FRAMES:
        raise ValueError(f"need 1-{MAX_FRAMES} frames")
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


def send(dev, buf, pages, slot=1, progress=None):
    """Upload a buffer from build_buffer(). progress(sent, total) is called after each page."""
    dev.begin()
    hdr = bytearray(command(0x04, 0x72, slot))
    hdr[8], hdr[9] = pages & 0xFF, pages >> 8
    dev.feature(hdr)
    lcd = dev.lcd
    missed = 0
    for i in range(pages):
        if lcd.write(b"\x00" + buf[i * PAGE:(i + 1) * PAGE]) < 0:
            raise TransferError(f"LCD page {i + 1}/{pages} write failed: {lcd.error()}")
        if not lcd.read(64, 300):
            missed += 1
        if progress:
            progress(i + 1, pages)
    dev.apply()
    if missed:
        warnings.warn(f"{missed} of {pages} pages weren't acknowledged")


@entry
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
        from .device import Device
        with Device() as dev:
            print(dev.read_raw().hex(" "))
        return
    if not a.image:
        ap.error("image is required")

    frames, delays = load_frames(a.image, a.fit)
    if a.preview:
        frames[0].save(a.preview)
        print(f"{len(frames)} frame(s); preview written to {a.preview}")
        return

    print(f"{len(frames)} frame(s) -> slot {a.slot}")
    from .api import Nova75
    with Nova75() as kb:
        kb.upload_image(a.image, fit=a.fit, slot=a.slot,
                        progress=lambda i, n: print(f"\rpage {i}/{n}", end="", flush=True))
    print("\ndone")


if __name__ == "__main__":
    main()
