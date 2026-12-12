"""Remembers what was last applied to the keyboard, since it can't report its own state.

Stored as JSON (default ~/.config/nova75/state.json, override with NOVA75_STATE). Sections:
lighting, remap, remap_fn, macros, settings, screen. Each records `updated_at`.
"""
import datetime as dt
import json
import os
from pathlib import Path

DEFAULT_PATH = Path(os.environ.get("NOVA75_STATE", Path.home() / ".config" / "nova75" / "state.json"))


class State:
    def __init__(self, path=DEFAULT_PATH):
        """path=None keeps state in memory only."""
        self.path = Path(path) if path else None
        self.data = {}
        if self.path and self.path.exists():
            try:
                self.data = json.loads(self.path.read_text())
            except (OSError, json.JSONDecodeError):
                self.data = {}

    def get(self, section, default=None):
        entry = self.data.get(section)
        return entry["value"] if entry else default

    def update(self, section, value):
        self.data[section] = {"value": value, "updated_at": dt.datetime.now().isoformat(timespec="seconds")}
        self.save()

    def save(self):
        if not self.path:
            return
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_suffix(".tmp")
        tmp.write_text(json.dumps(self.data, indent=1))
        tmp.replace(self.path)
