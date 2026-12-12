"""Function settings: sleep time, key response time, key blocking, Fn switch.

Decoded from the official driver (DeviceDriver.exe 1.0.0.4, sender at 0x4141a0):
  04 18 (rb) -> 04 17, byte[2]=01, byte[8]=01 (rb) -> data (no rb) -> 04 02 (rb)

Data packet:
  0-1  00 01
  2    block Alt+Tab        (checkbox at dialog +0x678, label 162)
  3    block Alt+F4         (+0x67c, label 161)
  4    block Win/Cmd key    (+0x680, label 160)
  5    fn_switch            (0/1)
  6    sleep_time           0 never, 1 = 1 min, 2 = 5 min, 3 = 30 min
  8    key_respondtime      level 1-5 (wired ~2-3 / 5-6 / 8-9 / 13-14 / 17-18 ms)
  62   AA 55 trailer

The keyboard can't report these, so every send sets ALL of them.
"""
import argparse

from .cli import entry
from .device import command

SLEEP = {"never": 0, "1m": 1, "5m": 2, "30m": 3}


def build_packet(sleep, response, fn_switch=False, block_win=False, block_alt_f4=False, block_alt_tab=False):
    if sleep not in SLEEP:
        raise ValueError(f"sleep must be one of {', '.join(SLEEP)}")
    if not 1 <= response <= 5:
        raise ValueError("response must be 1-5")
    p = bytearray(64)
    p[0:2] = b"\x00\x01"
    p[2] = int(block_alt_tab)
    p[3] = int(block_alt_f4)
    p[4] = int(block_win)
    p[5] = int(fn_switch)
    p[6] = SLEEP[sleep]
    p[8] = response
    p[62:64] = b"\xaa\x55"
    return bytes(p)


def send(dev, packet):
    dev.begin()
    dev.feature(command(0x04, 0x17, 0x01, byte8=0x01))
    dev.feature(packet, readback=False)
    dev.apply()


@entry
def main():
    ap = argparse.ArgumentParser(
        description="Set NOVA75 function settings. All values are sent every time, so give the ones you want.")
    ap.add_argument("--sleep", choices=list(SLEEP), required=True, help="auto-sleep: never, 1m, 5m, 30m")
    ap.add_argument("--response", type=int, choices=range(1, 6), required=True, metavar="1-5",
                    help="key response (debounce) level; 1 = fastest, raise it if keys chatter")
    ap.add_argument("--fn-switch", action="store_true", help="enable the Fn switch function")
    ap.add_argument("--block-win", action="store_true", help="disable the Win/Cmd key")
    ap.add_argument("--block-alt-f4", action="store_true")
    ap.add_argument("--block-alt-tab", action="store_true")
    ap.add_argument("--dry-run", action="store_true", help="print the packet without sending it")
    a = ap.parse_args()
    opts = dict(sleep=a.sleep, response=a.response, fn_switch=a.fn_switch, block_win=a.block_win,
                block_alt_f4=a.block_alt_f4, block_alt_tab=a.block_alt_tab)
    if a.dry_run:
        pkt = build_packet(**opts)
        print(pkt[:9].hex(" "), "...", pkt[62:].hex(" "))
        return
    from .api import Nova75
    with Nova75() as kb:
        kb.set_settings(**opts)
    print(f"sleep={a.sleep} response=level {a.response} fn_switch={int(a.fn_switch)} "
          f"block win/alt+f4/alt+tab={int(a.block_win)}/{int(a.block_alt_f4)}/{int(a.block_alt_tab)}")


if __name__ == "__main__":
    main()
