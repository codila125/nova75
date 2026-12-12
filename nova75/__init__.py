"""Open-source control library for the AULA NOVA75 keyboard (USB 0C45:800A).

    from nova75 import Nova75
    with Nova75() as kb:
        kb.set_effect("ripples", color=(0, 170, 255))

See nova75.api.Nova75 for the full API and docs/PROTOCOL.md for the wire protocol.
"""
from .api import Nova75
from .device import (Device, NoAckError, NotConnectedError, Nova75Error, TransferError,
                     is_connected)
from .layout import KEYS
from .light import MODES
from .state import State

__all__ = ["Nova75", "Device", "Live", "State", "KEYS", "MODES", "is_connected",
           "Nova75Error", "NotConnectedError", "NoAckError", "TransferError"]
__version__ = "0.2.0"


def __getattr__(name):  # lazy, so `python -m nova75.live` doesn't import it twice
    if name == "Live":
        from .live import Live
        return Live
    raise AttributeError(name)
