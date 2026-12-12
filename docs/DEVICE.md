# AULA NOVA75: device reference

Everything here was read from a real NOVA75 over USB (wired mode), unless marked otherwise.
Raw descriptors are in [`descriptors/`](descriptors/); decoded versions in [`descriptors/decoded.txt`](descriptors/decoded.txt).

## Identity

| Field | Value |
|---|---|
| VID / PID | `0x0C45` / `0x800A` (Sonix / Microdia) |
| Manufacturer string | `SONiX` |
| Product string | `AULA-NOVA75` |
| Serial number | none (`iSerialNumber = 0`) |
| `bcdDevice` | `0x0100` (firmware-reported device version 1.00) |
| `bcdUSB` | 2.00, full speed (12 Mbit/s) |
| `bMaxPacketSize0` | 64 |
| Power | bus powered, remote wakeup, 100 mA |
| Configurations | 1, 4 interfaces, all HID |

The **AULA F108 Pro uses the exact same VID/PID and interface layout**, which is why the
[parsiya/f108-pro](https://github.com/parsiya/f108-pro) protocol work applies. PID `0x800A` appears to be
shared across a whole family of Sonix-based AULA boards, so the product string is the only reliable
way to tell models apart.

MCU: a Sonix SN32F2xx-family chip (inferred from the VID and the F108 Pro's vendor tool, which supports
SN32F22x–SN32F29x). The exact part number is only visible on the PCB. Wireless (2.4 GHz / Bluetooth)
runs on a separate radio module.

Not yet observed: the 2.4 GHz dongle's IDs. The F108 Pro's dongle enumerates as `05AC:024F`
(it spoofs an Apple keyboard); the NOVA75's is probably similar.

## Interfaces and endpoints

| If | Class/Sub/Proto | Endpoints | Usage page / usage | Role |
|---|---|---|---|---|
| 0 | HID / boot / keyboard | `0x81` IN, 64 B, 1 ms | `0x01` / `0x06` | Boot keyboard (6KRO) |
| 1 | HID / boot / mouse | `0x82` IN, 64 B, 1 ms | several, report IDs | NKRO keyboard, media, system, mouse, vendor |
| 2 | HID / none | `0x84` IN 64 B, `0x03` OUT 64 B, 1 ms | `0xFF68` / `0x61` | LCD image data |
| 3 | HID / none | `0x86` IN, 64 B, 1 ms | `0xFF13` / `0x01` | Configuration |

### Interface 0: boot keyboard
Standard 8-byte boot report: modifiers (8 bits), reserved byte, 6 key slots (usages 0x00–0x65).
Output: 5 LED bits (Num/Caps/Scroll/Compose/Kana).

### Interface 1: composite
| Report ID | Usage | Layout |
|---|---|---|
| `0x01` | Keyboard (NKRO) | 120-bit bitmap, usages 0x00–0x77 |
| `0x02` | System Control | 3 bits: power down / sleep / wake |
| `0x03` | Consumer Control | one 16-bit usage, 0x000–0x33C (knob and media keys) |
| `0x05` | Vendor `0xFFFF` | 3 bytes, input only, purpose unknown |
| `0x06` | Mouse | 5 buttons, X/Y/wheel as signed 8-bit relative |

On the F108 Pro the knob is firmware-only: rotate sends Volume Up/Down (`0xE9`/`0xEA`); press sends
Mute (`0xE2`) or Play/Pause (`0xCD`), toggled with FN + knob press. Not yet confirmed on the NOVA75.

### Interface 2: LCD data (`0xFF68`)
- Input report: 64 bytes (usage `0x62`), no report ID. Upload page ACKs arrive here.
- Output report: 4096 bytes (usage `0x63`), no report ID. Sent over interrupt OUT `0x03`, i.e. 64 USB packets per report.

### Interface 3: configuration (`0xFF13`)
- Feature report: 64 bytes (usage `0xFF00`), no report ID. All commands go here.
- Input report: 64 bytes (usage `0x02`) on `0x86`. Not used by the known protocol; may carry events.
- Output report: 64 bytes (usage `0x03`). There's no OUT endpoint, so it would go via SET_REPORT. Unused so far.

## Screen

| Property | Value | Status |
|---|---|---|
| Resolution | 240 × 135 | Verified (an image at this size displayed correctly) |
| Pixel format | RGB565, little-endian | Verified |
| Image slot 1 | user image | Verified |
| Max GIF frames | unknown | F108 Pro limit is 141; exceeding it overwrote menu graphics. This repo caps at 30 |

## Platform notes (macOS)
- hidapi can open interfaces 2 and 3 without root, entitlements or detaching the kernel driver.
- `hid_write` on interface 2 goes out over the interrupt OUT endpoint, which is required: sending
  LCD pages as SET_REPORT control transfers crashes the firmware.
- libusb can read the device and configuration descriptors, but not HID report descriptors (the
  kernel owns the interfaces). Read those from the IORegistry `ReportDescriptor` property instead:
  `ioreg -r -c IOHIDInterface -a -l`.

## Open questions
- `gif_maxframes`, the key/LED index layout and the lighting mode list for the NOVA75. These
  live in the official driver's config files (`AULA NOVA75 EN Driver-1.0.0.4.exe` on aulastar.com,
  an Inno Setup installer) and haven't been extracted yet.
- Firmware version as reported by the vendor tool (the F108 Pro's config says `120`).
- What interface 3's input report and interface 1's vendor report `0x05` carry.
