"""NOVA75 key layout (from the official driver's rgb-keyboard.xml, via layout.json)."""
import json
import re
from pathlib import Path

LAYOUT = json.loads((Path(__file__).parent / "layout.json").read_text(encoding="utf-8"))["keys"]

_SPECIAL = {
    "~`": "grave", "_-": "minus", "+=": "equal", "{[": "lbracket", "}}": "rbracket", "|\\": "backslash",
    ":;": "semicolon", "\"'": "quote", ",<": "comma", ".>": "dot", "/?": "slash",
    "shift_l": "lshift", "shift_r": "rshift", "ctrl_l": "lctrl", "ctrl_r": "rctrl",
    "win_l": "lwin", "alt_l": "lalt", "↑": "up", "↓": "down", "←": "left", "→": "right",
    "del": "delete", "page up": "pageup", "page down": "pagedown",
}


def key_name(raw):
    n = raw.lower()
    if n in _SPECIAL:
        return _SPECIAL[n]
    if re.fullmatch(r"[^a-z0-9]\d", n):  # "!1" -> "1" (but not "f1")
        return n[1]
    return n.replace(" ", "")


KEYS = {key_name(k["name"]): k for k in LAYOUT}  # name -> {hid, key_index, light_index, row, col}
