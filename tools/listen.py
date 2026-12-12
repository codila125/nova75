"""Passively log input reports from the NOVA75's non-keystroke channels (read-only).

Usage: python tools/listen.py SECONDS
Interface 1 needs macOS Input Monitoring permission for the terminal. While it runs, macOS
doesn't get input from that interface (hidapi opens it exclusively), so media keys pause.
NKRO keystroke reports (interface 1, report ID 1) are deliberately never logged.
"""
import sys, time, hid
VID, PID = 0x0C45, 0x800A
WANT = {0xFF13: "cfg-in", 0xFFFF: "vendor5", 0xFF68: "lcd-in", 0x000C: "consumer"}
devs = []; seen = set()
for d in hid.enumerate(VID, PID):
    name = WANT.get(d["usage_page"])
    if not name: continue
    if d["path"] in seen: continue
    seen.add(d["path"])
    if d["interface_number"] == 1: name = "if1"
    h = hid.device()
    try:
        h.open_path(d["path"]); h.set_nonblocking(True); devs.append((name, h)); print("listening", name, flush=True)
    except Exception as e:
        print("cannot open", name, e, flush=True)
dur = float(sys.argv[1]); t0 = time.monotonic(); last = {}
while time.monotonic() - t0 < dur:
    for name, h in devs:
        try:
            r = h.read(64)
        except Exception as e:
            print(name, "error", e, flush=True); continue
        if r and name == "if1" and r[0] == 1:
            continue  # NKRO keystroke report: deliberately not logged
        if r:
            print(f"{time.monotonic()-t0:6.2f}s {name:8s} {bytes(r).hex(' ')}", flush=True)
    time.sleep(0.003)
print("done", flush=True)
