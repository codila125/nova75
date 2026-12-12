"""Packet-level tests. Expected bytes are the ones verified on a real NOVA75 (see docs/PROTOCOL.md)."""
import datetime as dt

import pytest
from PIL import Image

from nova75 import Nova75, State
from nova75 import clock, lcd, light, live, macro, perkey, remap, settings
from nova75.device import NoAckError, Device, command
from nova75.layout import KEYS, LAYOUT, resolve_light


def h(s):
    return bytes.fromhex(s.replace(" ", ""))


def pad(b, n=64):
    return b + bytes(n - len(b))


# ---------------- builders ----------------

def test_light_static_white():  # verified: static white
    assert light.build_packet("static") == pad(h("01 ff ff ff 00 00 00 00 00 05 03 00 00 00 aa 55"))


def test_light_off_leaves_params_zero():
    assert light.build_packet("off") == pad(h("00" * 14 + "aa 55"))


def test_light_rejects_out_of_range():
    with pytest.raises(ValueError):
        light.build_packet("static", brightness=6)
    with pytest.raises(ValueError):
        light.build_packet("nope")


def test_clock_packet():  # verified: 2026-12-13 00:57:59 Sunday
    p = clock.build_packet(dt.datetime(2026, 12, 13, 0, 57, 59))
    assert p[:11] == h("00 01 5a 1a 0c 0d 00 39 3b 00 00")
    assert p[62:] == h("aa 55") and p[11:62] == bytes(51)


def test_settings_5m_level2():  # verified
    p = settings.build_packet("5m", 2)
    assert p[:9] == h("00 01 00 00 00 00 02 00 02") and p[62:] == h("aa 55")


def test_settings_flags():
    p = settings.build_packet("never", 1, fn_switch=True, block_win=True, block_alt_f4=True, block_alt_tab=True)
    assert p[2:7] == h("01 01 01 01 00")


def test_remap_end_to_x():  # verified: End -> x
    t = remap.build_table(remap.build_remaps({"end": "x"}))
    assert len(t) == 576 and t[120 * 4:121 * 4] == h("02 00 1b 00") and t[-2:] == h("aa 55")
    assert sum(1 for b in t if b) == 4  # only 02, 1b and the aa 55 trailer are non-zero


@pytest.mark.parametrize("spec,slot", [
    ("a", "02 00 04 00"), ("lctrl", "02 01 00 00"), ("rshift", "02 20 00 00"), ("ctrl+c", "02 01 06 00"),
    ("cmd+shift+4", "02 0a 21 00"), ("f13", "02 00 68 00"), ("mute", "03 e2 00 00"),
    ("macro:0", "06 00 01 00"), ("macro:2:5", "06 02 05 00"), ("default", "00 00 00 00"),
])
def test_remap_actions(spec, slot):
    assert remap.parse_action(spec) == h(slot)


def test_remap_unknown():
    with pytest.raises(ValueError):
        remap.build_remaps({"nokey": "a"})
    with pytest.raises(ValueError):
        remap.parse_action("hyper+a")


def test_macro_hi():  # verified: "hi" bound to End typed "hi"
    buf = macro.build_buffer([macro.parse_steps(["text:hi"])])
    assert len(buf) == 448 and buf[:8] == h("90 01 00 00 ff ff ff ff")
    assert buf[0x190:0x1b8] == h("08 00 00 00 00 00 00 00"
                                 "00 00 0b b0 0a 00 00 50 00 00 0b 30 0a 00 00 50"
                                 "00 00 0c b0 0a 00 00 50 00 00 0c 30 0a 00 00 50")
    assert buf[-2:] == h("aa 55")


def test_macro_explicit_delay_and_shift():
    ev = macro.parse_steps(["text:A", "delay:100"])
    assert ev == [h("00 00 e1 b0"), h("0a 00 00 50"), h("00 00 04 b0"), h("0a 00 00 50"),
                  h("00 00 04 30"), h("0a 00 00 50"), h("00 00 e1 30"), h("64 00 00 50")]


def test_macro_limits():
    with pytest.raises(ValueError):
        macro.build_buffer([macro.parse_steps(["text:" + "a" * 400])])
    with pytest.raises(ValueError):
        macro.parse_steps(["delay:10"])


def test_perkey_table_and_mode():  # verified: WASD red, Esc green
    t = perkey.build_table({resolve_light("w"): (255, 0, 0), resolve_light("esc"): (0, 255, 0)})
    assert t[39 * 4:40 * 4] == h("27 ff 00 00") and t[4:8] == h("01 00 ff 00") and t[-2:] == h("aa 55")
    assert perkey.build_mode_packet(5) == pad(h("80 00 00 00 00 00 00 00 00 05 00 00 00 00 aa 55"))


def test_live_frame_packs_in_order():
    f = live.build_frame({102: (1, 2, 3), 1: (4, 5, 6)})
    assert len(f) == 512 and f[:8] == h("01 04 05 06 66 01 02 03") and f[8:] == bytes(504)


def test_lcd_buffer_single_frame():
    frames, delays = lcd.load_frames(Image.new("RGB", (480, 270), (255, 0, 0)))
    buf, pages = lcd.build_buffer(frames, delays)
    assert pages == 16 and len(buf) == 16 * 4096
    assert buf[0] == 1 and buf[1] == 5 and buf[2:256] == b"\xff" * 254
    assert buf[256:258] == h("00 f8")  # pure red in RGB565 little-endian


def test_layout():
    assert len(LAYOUT) == 80 and len(KEYS) == 80
    assert len({k["light_index"] for k in LAYOUT}) == 80
    assert all(k["key_index"] == k["light_index"] for k in LAYOUT)


# ---------------- sequences (fake device) ----------------

class FakeDevice(Device):
    """Records packets instead of talking to USB; ACKs everything unless told otherwise."""

    def __init__(self, ack=True):
        self.delay, self.sent, self.ack = 0, [], ack
        self._lcd = None

    @property
    def lcd(self):
        return self._lcd

    def feature(self, payload, readback=True, check_ack=True, delay=None):
        p = bytes(payload).ljust(64, b"\0")
        self.sent.append(p)
        if not readback:
            return None
        reply = p[:3] + (b"\x01" if self.ack else b"\x00") + p[4:]
        if check_ack and not self.ack:
            raise NoAckError(p, reply)
        return reply

    def close(self):
        pass


def heads(dev):
    return [p[:2].hex() for p in dev.sent]


def test_effect_sequence():
    dev = FakeDevice()
    Nova75(device=dev, state=False).set_effect("ripples", color=(0, 170, 255))
    assert heads(dev) == ["0418", "0413", "0f00", "0402", "04f0"]
    assert dev.sent[1][8] == 1


def test_remap_sequence():
    dev = FakeDevice()
    Nova75(device=dev, state=False).remap({"k": "z"}, fn=True)
    assert heads(dev)[:2] == ["0418", "0427"] and len(dev.sent) == 2 + 9 + 2
    assert heads(dev)[-2:] == ["0402", "04f0"]


def test_macro_sequence_has_no_begin():
    dev = FakeDevice()
    Nova75(device=dev, state=False).set_macros([["text:hi"]])
    assert heads(dev)[:2] == ["0419", "0415"] and dev.sent[1][8] == 7 and heads(dev)[-1] == "0402"


def test_no_ack_raises():
    with pytest.raises(NoAckError):
        Nova75(device=FakeDevice(ack=False), state=False).set_effect("static")


def test_state_records(tmp_path):
    st = State(tmp_path / "s.json")
    kb = Nova75(device=FakeDevice(), state=st)
    kb.remap({"capslock": "lctrl"})
    kb.set_settings("5m", 2)
    again = State(tmp_path / "s.json")
    assert again.get("remap") == {"capslock": "lctrl"}
    assert again.get("settings")["sleep"] == "5m"


class FakeLCD:
    def __init__(self):
        self.pages = []

    def write(self, data):
        self.pages.append(bytes(data))
        return len(data)

    def read(self, n, timeout):
        return [0] * n


def test_upload_sequence():
    dev = FakeDevice()
    dev._lcd = FakeLCD()
    seen = []
    Nova75(device=dev, state=False).upload_image(Image.new("RGB", (240, 135)), progress=lambda i, n: seen.append(i))
    assert heads(dev) == ["0418", "0472", "0402"] and dev.sent[1][2] == 1 and dev.sent[1][8:10] == h("10 00")
    assert len(dev._lcd.pages) == 16 and all(len(p) == 4097 and p[0] == 0 for p in dev._lcd.pages)
    assert seen == list(range(1, 17))


def test_full_api_smoke(tmp_path):
    from nova75 import KEYS
    dev = FakeDevice()
    kb = Nova75(device=dev, state=State(tmp_path / "s.json"))
    kb.set_effect("ripples", color=(0, 170, 255))
    kb.set_key_colors({"w": (255, 0, 0)}, default=(0, 0, 40))
    kb.set_macros([["text:hello"], ["key:cmd+c", "delay:50", "key:cmd+v"]])
    kb.remap({"f2": "macro:0", "f3": "macro:1"})
    kb.set_settings(sleep="5m", response=2)
    kb.sync_clock()
    kb.live().frame({k["light_index"]: (0, 80, 255) for k in KEYS.values()})
    assert set(kb.state.data) == {"lighting", "macros", "remap", "settings"}
    assert len(kb.state.get("lighting")["colors"]) == 80
