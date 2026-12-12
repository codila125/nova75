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


def resolve(key):
    """Key name ('w', 'capslock') or light/key index (int) -> layout entry. Raises ValueError."""
    if isinstance(key, int):
        for k in LAYOUT:
            if k["light_index"] == key:
                return k
        raise ValueError(f"no key with index {key}")
    try:
        return KEYS[key.lower()]
    except KeyError:
        raise ValueError(f"unknown key {key!r}; names: {', '.join(KEYS)}") from None


def resolve_light(key):
    return resolve(key)["light_index"]


def resolve_key_index(key):
    return resolve(key)["key_index"]
