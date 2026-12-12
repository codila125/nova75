"""Low-level HID access for the AULA NOVA75 (wired, 0C45:800A). See docs/PROTOCOL.md.

    with Device() as dev:
        dev.begin(); dev.feature(b"\\x04\\x13" + ...); dev.apply()

Errors are raised as Nova75Error subclasses; nothing here prints or exits.
"""
import time

import hid

VID, PID = 0x0C45, 0x800A
CONFIG_PAGE = 0xFF13  # interface 3: 64-byte feature reports
LCD_PAGE = 0xFF68     # interface 2: 4096-byte output reports, 64-byte input (ACKs)
DELAY = 0.035         # cmd_delaytime from the vendor config


class Nova75Error(Exception):
    """Base class for all nova75 errors."""


class NotConnectedError(Nova75Error):
    """The keyboard (or the needed interface) isn't available, e.g. not plugged in by cable."""


class NoAckError(Nova75Error):
    """The keyboard didn't acknowledge a command."""

    def __init__(self, command, reply):
        self.command, self.reply = bytes(command), bytes(reply)
        super().__init__(f"no ACK for {self.command[:2].hex(' ')}: reply {self.reply[:8].hex(' ')}")


class TransferError(Nova75Error):
    """A USB write failed."""


def is_connected():
    """True if the keyboard is plugged in by cable (config interface present)."""
    return any(d["usage_page"] == CONFIG_PAGE for d in hid.enumerate(VID, PID))


def _open(usage_page):
    for d in hid.enumerate(VID, PID):
        if d["usage_page"] == usage_page:
            dev = hid.device()
            try:
                dev.open_path(d["path"])
            except OSError as e:
                raise NotConnectedError(f"can't open interface {usage_page:#06x}: {e} "
                                        "(is another program using the keyboard?)") from e
            return dev
    raise NotConnectedError("AULA NOVA75 not found; plug it in by USB cable "
                            "(configuration doesn't work over Bluetooth)")


def pad64(payload):
    rep = bytearray(64)
    rep[: len(payload)] = payload
    return bytes(rep)


def command(*head, byte8=None):
    """Build a 64-byte command packet: command(0x04, 0x13, byte8=0x01)."""
    p = bytearray(64)
    p[: len(head)] = bytes(head)
    if byte8 is not None:
        p[8] = byte8
    return bytes(p)


class Device:
    """An open connection to the keyboard. Interfaces are opened lazily; call close() or use `with`."""

    def __init__(self, delay=DELAY):
        self.delay = delay
        self._cfg = None
        self._lcd = None
        self.cfg  # open the config interface now so a missing keyboard fails early

    @property
    def cfg(self):
        if self._cfg is None:
            self._cfg = _open(CONFIG_PAGE)
        return self._cfg

    @property
    def lcd(self):
        if self._lcd is None:
            self._lcd = _open(LCD_PAGE)
        return self._lcd

    def close(self):
        for h in (self._cfg, self._lcd):
            if h is not None:
                h.close()
        self._cfg = self._lcd = None

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    # ---- feature reports on interface 3 ----

    def feature(self, payload, readback=True, check_ack=True, delay=None):
        """Send a 64-byte feature report, then optionally read the reply.

        Returns the 64-byte reply (without the report ID) or None. The reply echoes the
        command with byte[3] = 0x01 as ACK; a missing ACK raises NoAckError when check_ack is set.
        """
        delay = self.delay if delay is None else delay
        rep = pad64(payload)
        try:
            self.cfg.send_feature_report(b"\x00" + rep)
        except OSError as e:
            raise TransferError(f"feature report failed: {e}") from e
        time.sleep(delay)
        if not readback:
            return None
        r = bytes(self.cfg.get_feature_report(0, 65))[1:]
        time.sleep(delay)
        if check_ack and (len(r) < 4 or r[3] != 0x01):
            raise NoAckError(rep, r)
        return r

    def send_chunks(self, data, readback_last=True, delay=None):
        """Send data as consecutive 64-byte feature reports (readback after the last only)."""
        n = len(data) // 64
        for i in range(n):
            self.feature(data[i * 64:(i + 1) * 64], readback=readback_last and i == n - 1,
                         check_ack=False, delay=delay)

    def begin(self):
        self.feature(command(0x04, 0x18))

    def apply(self):
        self.feature(command(0x04, 0x02))

    def finalize(self, readback=False):
        self.feature(command(0x04, 0xF0), readback=readback, check_ack=False)

    def read_raw(self):
        """Read one feature report without sending anything (diagnostics)."""
        return bytes(self.cfg.get_feature_report(0, 65))[1:]
