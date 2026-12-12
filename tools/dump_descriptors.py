"""Dump the NOVA75's HID interfaces and report descriptors (macOS, read-only).

Usage: python tools/dump_descriptors.py [outdir]
Report descriptors come from the IORegistry, because macOS doesn't let libusb read them.
"""
import os
import plistlib
import subprocess
import sys

import hid

VID, PID = 0x0C45, 0x800A
out = sys.argv[1] if len(sys.argv) > 1 else "."

for d in sorted(hid.enumerate(VID, PID), key=lambda d: (d["interface_number"], d["usage_page"])):
    print(f"if{d['interface_number']}  usage_page={d['usage_page']:#06x} usage={d['usage']:#04x}  "
          f"release={d['release_number']:#06x}  {d['manufacturer_string']} / {d['product_string']}")

tree = plistlib.loads(subprocess.check_output(["ioreg", "-r", "-c", "IOHIDInterface", "-a", "-l"]))
seen = set()


def walk(n):
    if isinstance(n, dict):
        if n.get("VendorID") == VID and n.get("ProductID") == PID and "ReportDescriptor" in n:
            rd = bytes(n["ReportDescriptor"])
            if rd not in seen:
                seen.add(rd)
                path = os.path.join(out, f"report_desc_{n.get('PrimaryUsagePage', 0):04x}.bin")
                open(path, "wb").write(rd)
                print(f"wrote {path} ({len(rd)} bytes)")
        for v in n.values():
            walk(v)
    elif isinstance(n, list):
        for v in n:
            walk(v)


walk(tree)
