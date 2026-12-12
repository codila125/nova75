"""Screen clock sync.

Sequence (all steps with readback): 04 18 begin -> 04 28 init (byte[8]=01)
-> date/time packet -> 04 02 apply. Packet layout:

  0 0x00 | 1 profile (1) | 2 0x5A | 3 year-2000 | 4 month | 5 day
  6 hour | 7 minute | 8 second | 9 0x00 | 10 weekday (0=Sun) | 62-63 AA 55
"""
import argparse
import datetime as dt

from .cli import entry
from .device import command


def build_packet(t):
    p = bytearray(64)
    p[1] = 1
    p[2] = 0x5A
    p[3] = t.year - 2000
    p[4] = t.month
    p[5] = t.day
    p[6] = t.hour
    p[7] = t.minute
    p[8] = t.second
    p[10] = t.isoweekday() % 7  # Mon=1..Sat=6, Sun=0
    p[62], p[63] = 0xAA, 0x55   # uint16 0x55AA, little-endian
    return bytes(p)


def send(dev, t):
    """Returns the keyboard's replies to (init, data) for diagnostics."""
    dev.begin()
    r1 = dev.feature(command(0x04, 0x28, byte8=0x01))
    r2 = dev.feature(build_packet(t), check_ack=False)
    dev.apply()
    return r1, r2


@entry
def main():
    ap = argparse.ArgumentParser(description="Set the AULA NOVA75 screen clock to the local time.")
    ap.add_argument("-v", "--verbose", action="store_true", help="print the keyboard's replies")
    ap.add_argument("--dry-run", action="store_true", help="print the packet without sending it")
    a = ap.parse_args()
    t = dt.datetime.now()
    if a.dry_run:
        print(build_packet(t).hex(" "))
        return
    from .api import Nova75
    with Nova75() as kb:
        r1, r2 = kb.sync_clock(t)
    if a.verbose:
        print("init  ->", r1[:11].hex(" "))
        print("data  ->", r2[:11].hex(" "))
    print(f"clock set to {t:%Y-%m-%d %H:%M:%S %a}")


if __name__ == "__main__":
    main()
