"""Animated lighting presets for the AULA NOVA75, streamed with real-time lighting (no flash writes).

Usage: nova75-anim aurora            (Ctrl-C to stop; the built-in effect is restored on exit)
"""
import argparse
import colorsys
import math
import random
import time

from .layout import KEYS
from .cli import entry
from .light import MODES
from .live import Live

KEYLIST = list(KEYS.values())


def hsv(h, s=1.0, v=1.0):
    r, g, b = colorsys.hsv_to_rgb(h % 1.0, max(0.0, min(1.0, s)), max(0.0, min(1.0, v)))
    return int(r * 255), int(g * 255), int(b * 255)


def mix(c1, c2, t):
    t = max(0.0, min(1.0, t))
    return tuple(int(a + (b - a) * t) for a, b in zip(c1, c2))


class Preset:
    def __init__(self, color, speed):
        self.color, self.speed = color, speed

    def frame(self, t):
        return {k["light_index"]: self.key(k, t * self.speed) for k in KEYLIST}


class Wave(Preset):
    """Rainbow flowing left to right."""
    def key(self, k, t):
        return hsv(k["x"] * 0.8 - t * 0.25)


class Aurora(Preset):
    """Slow green, teal and violet curtains."""
    def key(self, k, t):
        x, y = k["x"], k["y"]
        n = (math.sin(x * 5 + t * 0.7) + math.sin(x * 9 - t * 0.45 + y * 2) + math.sin(y * 4 + t * 0.3)) / 3
        h = 0.35 + 0.22 * (n + 1) / 2            # green -> violet
        v = 0.25 + 0.75 * ((math.sin(x * 3 - t * 0.5 + y * 3) + 1) / 2) ** 1.5
        return hsv(h, 0.9, v)


class Fire(Preset):
    """Flames rising from the bottom row."""
    def __init__(self, color, speed):
        super().__init__(color, speed)
        self.heat = {k["light_index"]: 0.0 for k in KEYLIST}

    def frame(self, t):
        out = {}
        for k in KEYLIST:
            base = (k["y"] ** 1.6) * 1.1                      # hotter near the bottom
            flick = random.random() * 0.45
            h = self.heat[k["light_index"]] = self.heat[k["light_index"]] * 0.55 + (base * (0.6 + flick)) * 0.45
            out[k["light_index"]] = (mix((0, 0, 0), (180, 20, 0), h * 1.8) if h < 0.55
                                     else mix((180, 20, 0), (255, 170, 20), (h - 0.55) * 2.5))
        return out


class Matrix(Preset):
    """Green code rain falling down the columns."""
    def __init__(self, color, speed):
        super().__init__(color, speed)
        self.drops = {}

    def frame(self, t):
        cols = sorted({round(k["x"] * 14) for k in KEYLIST})
        for c in cols:
            if c not in self.drops or self.drops[c] > 1.6:
                self.drops[c] = -random.random() * 1.5
            self.drops[c] += 0.06 * self.speed
        out = {}
        for k in KEYLIST:
            d = self.drops[round(k["x"] * 14)] - k["y"]
            if 0 <= d < 0.05:
                out[k["light_index"]] = (180, 255, 180)                 # bright head
            elif 0 <= d < 0.7:
                out[k["light_index"]] = mix((0, 200, 40), (0, 10, 0), d / 0.7)
            else:
                out[k["light_index"]] = (0, 6, 0)
        return out


class Breathe(Preset):
    """Your colour fading in and out."""
    def key(self, k, t):
        v = (math.sin(t * 1.6) + 1) / 2
        return mix((0, 0, 0), self.color, 0.08 + 0.92 * v * v)


class Twinkle(Preset):
    """Stars twinkling on a deep blue night sky."""
    def __init__(self, color, speed):
        super().__init__(color, speed)
        self.stars = {}

    def frame(self, t):
        out = {}
        if random.random() < 0.35 * self.speed:
            self.stars[random.choice(KEYLIST)["light_index"]] = 1.0
        for k in KEYLIST:
            i = k["light_index"]
            s = self.stars.get(i, 0.0)
            out[i] = mix((2, 4, 22), self.color, s)
            if s:
                self.stars[i] = s - 0.08 * self.speed if s > 0.08 else 0.0
        return out


class Ocean(Preset):
    """Blue and cyan swells."""
    def key(self, k, t):
        x, y = k["x"], k["y"]
        n = (math.sin(x * 6 - t * 1.1 + y * 2.5) + math.sin(x * 2.5 + t * 0.6 - y * 4)) / 2
        return hsv(0.53 + 0.07 * n, 0.85 - 0.25 * max(0, n), 0.35 + 0.6 * (n + 1) / 2)


PRESETS = {"wave": Wave, "aurora": Aurora, "fire": Fire, "matrix": Matrix,
           "breathe": Breathe, "twinkle": Twinkle, "ocean": Ocean}


def scale(colors, brightness):
    return {i: tuple(int(c * brightness) for c in rgb) for i, rgb in colors.items()}


def run(names, seconds, color, speed, brightness, live=None):
    live = live or Live()
    for name in names:
        p = PRESETS[name](color, speed)
        t0 = time.monotonic()
        while seconds is None or time.monotonic() - t0 < seconds:
            live.frame(scale(p.frame(time.monotonic() - t0), brightness))


@entry
def main():
    ap = argparse.ArgumentParser(description="Animated lighting presets (streamed live; Ctrl-C to stop).")
    ap.add_argument("preset", choices=list(PRESETS) + ["showcase"], help="'showcase' cycles through all")
    ap.add_argument("-c", "--color", default="ffffff", help="RRGGBB for breathe/twinkle (default ffffff)")
    ap.add_argument("-s", "--speed", type=float, default=1.0, help="speed multiplier (default 1)")
    ap.add_argument("-b", "--brightness", type=float, default=1.0, help="0.0-1.0 (default 1)")
    ap.add_argument("-t", "--seconds", type=float, help="stop after this long (showcase: per preset, default 6)")
    ap.add_argument("--keep", action="store_true", help="on exit, keep the last frame instead of restoring an effect")
    ap.add_argument("--restore", default="rolling", choices=list(MODES),
                    help="built-in effect to restore on exit (default: rolling, rainbow)")
    a = ap.parse_args()
    color = tuple(bytes.fromhex(a.color.lstrip("#")))
    names = list(PRESETS) if a.preset == "showcase" else [a.preset]
    seconds = a.seconds or (6 if a.preset == "showcase" else None)
    from .api import Nova75
    with Nova75() as kb:
        try:
            run(names, seconds, color, a.speed, max(0.0, min(1.0, a.brightness)), live=Live(kb.dev))
        except KeyboardInterrupt:
            pass
        finally:
            if not a.keep:
                kb.set_effect(a.restore, rainbow=True)


if __name__ == "__main__":
    main()
