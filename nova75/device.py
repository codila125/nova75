"""Shared HID access for the AULA NOVA75 (wired, 0C45:800A). See docs/PROTOCOL.md."""
import sys
import time

import hid

VID, PID = 0x0C45, 0x800A
CONFIG_PAGE = 0xFF13  # interface 3: 64-byte feature reports
LCD_PAGE = 0xFF68     # interface 2: 4096-byte output reports
DELAY = 0.035         # cmd_delaytime from the vendor config


def open_iface(usage_page):
    for d in hid.enumerate(VID, PID):
        if d["usage_page"] == usage_page:
            dev = hid.device()
            dev.open_path(d["path"])
            return dev
    sys.exit(f"interface {hex(usage_page)} not found; is the keyboard plugged in by cable?")


def feature(cfg, payload, readback=True, check_ack=True):
    """Send a 64-byte feature report on interface 3, then optionally read the reply.

    The reply echoes the command with byte[3] = 0x01 as ACK. hidapi prepends the
    report ID, so in the returned buffer the ACK is at index 4.
    """
    rep = bytearray(64)
    rep[: len(payload)] = payload
    cfg.send_feature_report(b"\x00" + bytes(rep))
    time.sleep(DELAY)
    if not readback:
        return None
    r = bytes(cfg.get_feature_report(0, 65))
    time.sleep(DELAY)
    if check_ack and (len(r) < 5 or r[4] != 0x01):
        sys.exit(f"no ACK for {bytes(payload[:2]).hex(' ')}: {r[:8].hex(' ')}")
    return r


def begin(cfg):
    feature(cfg, [0x04, 0x18])


def apply(cfg):
    feature(cfg, [0x04, 0x02])
