"""Sync the AULA NOVA75 screen clock to this computer's local time.

Sequence (all steps with readback): 04 18 begin -> 04 28 init (byte[8]=01)
-> date/time packet -> 04 02 apply. Packet layout:

  0 0x00 | 1 profile (1) | 2 0x5A | 3 year-2000 | 4 month | 5 day
  6 hour | 7 minute | 8 second | 9 0x00 | 10 weekday (0=Sun) | 62-63 AA 55
"""
import argparse
import datetime as dt

from .device import CONFIG_PAGE, apply, begin, feature, open_iface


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


def sync(t=None, verbose=False):
    t = t or dt.datetime.now()
    cfg = open_iface(CONFIG_PAGE)
    begin(cfg)
    init = bytearray(64)
    init[0:2] = b"\x04\x28"
    init[8] = 0x01
    r1 = feature(cfg, init)
    r2 = feature(cfg, build_packet(t), check_ack=False)
    apply(cfg)
    if verbose:
        print("init  ->", r1[1:12].hex(" "))
        print("data  ->", r2[1:12].hex(" "))
    return t


def main():
    ap = argparse.ArgumentParser(description="Set the AULA NOVA75 screen clock to the local time.")
    ap.add_argument("-v", "--verbose", action="store_true", help="print the keyboard's replies")
    ap.add_argument("--dry-run", action="store_true", help="print the packet without sending it")
    a = ap.parse_args()
    if a.dry_run:
        print(build_packet(dt.datetime.now()).hex(" "))
        return
    t = sync(verbose=a.verbose)
    print(f"clock set to {t:%Y-%m-%d %H:%M:%S %a}")


if __name__ == "__main__":
    main()
