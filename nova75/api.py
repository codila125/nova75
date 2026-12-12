"""High-level API for the AULA NOVA75.

    from nova75 import Nova75

    with Nova75() as kb:
        kb.set_effect("ripples", color=(0, 170, 255))
        kb.set_key_colors({"w": (255, 0, 0), "a": (255, 0, 0)}, default=(0, 0, 40))
        kb.remap({"capslock": "lctrl"})
        kb.sync_clock()
        print(kb.state.data)        # what was last applied (the keyboard can't report it)

All methods raise ValueError for bad arguments and Nova75Error subclasses for device
problems (NotConnectedError, NoAckError, TransferError). Nothing prints or exits.
"""
import datetime as dt

from . import clock, lcd, light, macro, perkey, remap, settings
from .device import Device
from .layout import KEYS, resolve_light
from .state import State


class Nova75:
    def __init__(self, state=True, device=None):
        """state: True for the default store (~/.config/nova75/state.json), a State, a path, or False."""
        self.dev = device or Device()
        if state is True:
            self.state = State()
        elif state is False or state is None:
            self.state = State(path=None)
        elif isinstance(state, State):
            self.state = state
        else:
            self.state = State(path=state)

    def close(self):
        self.dev.close()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    # ---- lighting ----

    def set_effect(self, mode, color=(255, 255, 255), rainbow=False, brightness=5, speed=3, direction=0):
        """Built-in effect by name ('ripples') or id (15). brightness/speed 0-5."""
        pkt = light.build_packet(mode, color, rainbow, brightness, speed, direction)
        light.send(self.dev, pkt)
        self.state.update("lighting", {"type": "effect", "mode": mode, "color": list(color), "rainbow": rainbow,
                                       "brightness": brightness, "speed": speed, "direction": direction})

    def set_key_colors(self, colors, brightness=5, default=None):
        """{key name or light_index: (r, g, b)}; other keys get `default` or turn off."""
        table = {k["light_index"]: default for k in KEYS.values()} if default else {}
        for key, rgb in colors.items():
            table[resolve_light(key)] = tuple(rgb)
        perkey.send(self.dev, table, brightness)
        self.state.update("lighting", {"type": "perkey", "brightness": brightness,
                                       "colors": {str(i): list(c) for i, c in sorted(table.items())}})

    def live(self):
        """A Live streamer sharing this connection: kb.live().frame({light_index: (r, g, b)})."""
        from .live import Live
        return Live(self.dev)

    # ---- keys ----

    def remap(self, mapping, fn=False):
        """{'capslock': 'lctrl', 'end': 'cmd+c', 'f1': 'mute', 'f2': 'macro:0'}. Replaces the whole layer."""
        remap.send(self.dev, remap.build_remaps(mapping), fn_layer=fn)
        self.state.update("remap_fn" if fn else "remap", dict(mapping))

    def reset_remap(self, fn=False):
        self.remap({}, fn=fn)

    def set_macros(self, macros):
        """List of macros, each a list of steps: 'text:hello', 'key:cmd+c', 'delay:50'.
        Replaces every stored macro; bind with remap({...: 'macro:N'}). Returns packets sent."""
        macros = [list(m) for m in macros]
        n = macro.send(self.dev, macro.build_buffer([macro.parse_steps(m) for m in macros]))
        self.state.update("macros", macros)
        return n

    def clear_macros(self):
        self.set_macros([])

    # ---- settings / clock / screen ----

    def set_settings(self, sleep, response, fn_switch=False, block_win=False, block_alt_f4=False,
                     block_alt_tab=False):
        """sleep: 'never' | '1m' | '5m' | '30m'; response: 1-5. Sets all of them every time."""
        opts = dict(sleep=sleep, response=response, fn_switch=fn_switch, block_win=block_win,
                    block_alt_f4=block_alt_f4, block_alt_tab=block_alt_tab)
        settings.send(self.dev, settings.build_packet(**opts))
        self.state.update("settings", opts)

    def sync_clock(self, t=None):
        """Set the screen clock (default: now). Returns the keyboard's replies (init, data)."""
        return clock.send(self.dev, t or dt.datetime.now())

    def upload_image(self, image, fit="fill", slot=1, progress=None):
        """Path or PIL image (GIFs animate, max 107 frames) to the 240x135 screen.
        progress(sent_pages, total_pages) is called during the upload."""
        frames, delays = lcd.load_frames(image, fit)
        buf, pages = lcd.build_buffer(frames, delays)
        lcd.send(self.dev, buf, pages, slot, progress)
        self.state.update("screen", {"frames": len(frames),
                                     "source": image if isinstance(image, str) else "<image>"})
