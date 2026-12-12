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

## Hardware and firmware (from the official driver)

Source: `AULA NOVA75 EN Driver-1.0.0.4.exe` from aulastar.com (Inno Setup; the vendor is Dongguan Suoai
Electronic Technology, the same as the F108 Pro's software). The bundled firmware updater is named
`SI-2886 三模RGB机械带1.14屏_V1.00_8000mAh_20250928_0x20F7默认英文.exe`.

| Field | Value |
|---|---|
| MCU | **Sonix SN32F290** (named in the firmware updater's config and firmware file name) |
| Flash | 256 KB (`0x00000`–`0x3FFFF`); stock image uses ~92 KB, ends with signature `55 55 AA AA` at `0x3FFFC` |
| Board | `SI-2886`, tri-mode RGB with a 1.14" screen |
| Battery | 8000 mAh |
| Firmware | V1.00, built 2025-09-28, checksum `0x20F7`, English default. Reported as `bcdDevice = 0x0100` (the updater's `CurVersion=0x0100`) |
| 2.4 GHz dongle | `05AC:024F` "2.4G Dongle", configured over interface 3 (spoofs an Apple keyboard ID, like the F108 Pro) |
| Radio | separate module; firmware strings include `Pairing` and `Linking` |

The F108 Pro's vendor tool lists SN32F22x–SN32F29x and SN8F parts; this one is specifically the SN32F290.

### Firmware updater (Sonix "HFD ISP Tool")
- Embedded zip holds `Settings\FWFiles\SN32F290.hex` (Intel HEX, start address `0xC1`, initial SP `0x20002B18`).
- ISP/bootloader mode enumerates as **`0C45:7140`** or **`0C45:7141`** (`[SpecialPID]` entries, chip SN32F290, `CodeSecurity=0`).
- `CheckDeviceCmd=AA42895AFF7162CC` and `CheckBootLoaderID=1` are probably the command that switches the
  keyboard into ISP mode or identifies its bootloader. **Untested; don't send it casually.**
- The stock firmware is a vendor binary and is **not** included in this repo. Keep a private copy before
  any firmware experiments: it's the only way back.

### Features enabled for this model (`rgb-keyboard.xml`)
| | Wired | 2.4 GHz |
|---|---|---|
| Macros, lighting modes, per-key "user light" | yes | yes |
| Custom/real-time light | yes | no |
| Music rhythm lighting | yes | yes |
| Screen upload | yes | **no** |
| Sidelight control | no | no |

Function settings: FN layer, sleep time, key response time. Lighting: `default_mode=11` (Rolling),
`default_brightness=5`, `default_speed=3`, `brightness_max=6`, `speed_max=6`. Command delay is 35 ms.

## Key layout
80 keys, 75% layout, 6×15 grid. See [KEYMAP.md](KEYMAP.md). `light_index == key_index` for every key.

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
| Max GIF frames | **107** | From the driver config (`gif_maxframes="107"`) and its UI string "The keyboard allows setting a maximum of 107 frames". The firmware doesn't enforce this; going over it overwrites flash past the image area |
| Header length | 256 bytes | `gif_headlength="256"` |
| GIF slots | 1 | `gif_count="1"` |
| Frame delay | UI allows 30–500 ms per frame | |
| Stock animation | 101 frames, 40 ms each, 240×135 | |
| Over wireless | not supported | `screen="0"` in `menu_wireless` |

On-screen firmware strings include `LOADING`, `USB Cable!`, `Success!`, `Fail!!!`, `Pairing` and `Linking`.

## Platform notes (macOS)
- hidapi can open interfaces 2 and 3 without root, entitlements or detaching the kernel driver.
- `hid_write` on interface 2 goes out over the interrupt OUT endpoint, which is required: sending
  LCD pages as SET_REPORT control transfers crashes the firmware.
- libusb can read the device and configuration descriptors, but not HID report descriptors (the
  kernel owns the interfaces). Read those from the IORegistry `ReportDescriptor` property instead:
  `ioreg -r -c IOHIDInterface -a -l`.

## Open questions
- Firmware internals (RTC, fuel gauge, LCD controller, read-back commands): see [FIRMWARE.md](FIRMWARE.md).
- The ISP entry sequence and whether SonixQMK supports the SN32F290.

## Input channels observed (tools/listen.py)
Listening on interface 1 (non-keystroke reports), interface 2 input and interface 3 input while
turning and pressing the knob, Fn + knob press, switching screen views, Caps Lock and Fn + F1–F3:

| Action | Report |
|---|---|
| Knob clockwise | if1 `03 E9 00` then `03 00 00` (Consumer Volume Up, one press/release per detent) |
| Knob counter-clockwise | if1 `03 EA 00` then `03 00 00` (Volume Down) |
| Knob press | if1 `03 E2 00` then `03 00 00` (Mute) |
| Everything else | nothing on these channels |

- Interface 1 vendor report `0x05` (page `0xFFFF`) stayed silent.
- Interface 3's 64-byte input (`0x86`) and interface 2's input carry no events. Interface 2 only returns LCD
  page ACKs, and interface 3 seems unused, with replies coming via GET_REPORT instead.
- Screen view, Fn-layer and mode changes are handled entirely inside the keyboard and aren't reported to the host.

## Reproducing the extraction
```bash
innoextract -d out "AULA NOVA75 EN Driver-1.0.0.4.exe"     # app/config.xml, app/layouts/rgb-keyboard.xml, app/language/*.lan (UTF-16)
# firmware: find the 'PK\x03\x04' zip inside app/firmware/*.exe and unzip it -> Settings/FWFiles/SN32F290.hex, Settings/UISettings.ini (UTF-16)
```
