# AULA NOVA75: wired configuration protocol

Most of this was reverse-engineered for the AULA F108 Pro by
[parsiya/f108-pro](https://github.com/parsiya/f108-pro) (MIT), which shares the NOVA75's VID/PID
(`0C45:800A`) and interface layout. Its [`ai-docs/`](https://github.com/parsiya/f108-pro/tree/main/ai-docs)
folder has the full detail; this file is the working summary for the NOVA75.

**Status column:** **NOVA75 ✓** = tested on a NOVA75. **F108 ✓** = verified on the F108 Pro only.
**unverified** = only seen in the vendor software's decompiled code.

## Transport

All commands are 64-byte **feature reports on interface 3** (usage page `0xFF13`, no report ID).

| | hidapi | raw USB control transfer |
|---|---|---|
| send | `send_feature_report(b"\x00" + payload64)` | `bmRequestType 0x21, bRequest 0x09 (SET_REPORT), wValue 0x0300, wIndex 3` |
| read | `get_feature_report(0, 65)` (result byte 0 is the report ID) | `bmRequestType 0xA1, bRequest 0x01 (GET_REPORT), wValue 0x0300, wIndex 3` |

- Wait **35 ms** after every send and every read (`cmd_delaytime` in the vendor config).
- **Readback is mandatory** after commands marked "Readback: Yes". Without it the keyboard ignores
  the rest of the sequence. The reply echoes the command and sets `byte[3] = 0x01` as ACK:
  `04 18 00 00 …` → `04 18 00 01 …`. NOVA75 ✓
- Many data packets end in a trailer `uint16 0x55AA` stored little-endian, so the bytes on the
  wire are **`AA 55`**. With the bytes reversed, the keyboard still ACKs but silently drops the data.
- The vendor driver never reads settings back, but the firmware has read-back commands (`04 05`, `04 10`,
  `04 12`, `04 14`, `04 16`, `04 22`), found by static analysis and all verified. See [FIRMWARE.md](FIRMWARE.md#configuration-commands).

## Transactions

| Bytes | Meaning | Readback | Status |
|---|---|---|---|
| `04 18` | begin | Yes | NOVA75 ✓ |
| `04 02` | apply / commit (reply bytes 4–5 may carry the current mode) | Yes | NOVA75 ✓ |
| `04 F0` | finalize (sent last by some sequences) | No | F108 ✓ |

General shape: `04 18` → *init command* → *data packets* → `04 02` → (`04 F0`).

## Command reference

| Init | Purpose | Data | Status |
|---|---|---|---|
| `04 72 <slot>`, page count in bytes 8–9 (u16 LE) | LCD image upload | 4096-byte pages on interface 2 | **NOVA75 ✓** |
| `04 28`, `byte[8]=01` | LCD clock sync | 1 packet, below | **NOVA75 ✓** |
| `04 13`, `byte[8]=01` | Lighting effect | 1 packet, below | **NOVA75 ✓** |
| `04 23`, `byte[8]=09` RGB | Per-key RGB | 576 B in 9 packets, below | **NOVA75 ✓** |
| `04 11`, `byte[8]=09` | Key remap, normal layer | 576 B (9 packets) | **NOVA75 ✓** |
| `04 27`, `byte[8]=09` | Key remap, FN layer | 576 B (9 packets) | **NOVA75 ✓** |
| `04 19` / `04 15` | Macros | below | **NOVA75 ✓** |
| `04 17` + `00 01` | Function settings (sleep, key response, key blocking, Fn switch) | below | **NOVA75 ✓** (accepted; typing normal) |
| `00 80` | Sidelight brightness | | unverified |
| `04 20`, `byte[8]=08` | Real-time per-key lighting | 512 B, below | **NOVA75 ✓** |
| `04 F5` | Key colour readback (KB → host) | | unverified |
| `04 05`, `byte[8]=packets` | Read device info (VID, PID, version) | Yes | **NOVA75 ✓** |
| `04 12` / `04 16`, `byte[8]=1` | Read back lighting effect / function settings | Yes | **NOVA75 ✓** |
| `04 10` / `14` / `22`, `byte[8]=9/48/9` | Read back normal-layer remaps / macros / per-key colours | Yes | **NOVA75 ✓** |

Reads must be framed `04 18` → read → data GET_REPORTs → `04 02`, the ACK before the data is optional,
and the closing `04 02` is required even on failure; see [FIRMWARE.md](FIRMWARE.md#configuration-commands).
| `04 38`, `04 AB` | Undocumented (bulk-upload mode? / internal state switch) | | **do not send** |
| `05 10` | Lighting over the 2.4 GHz dongle (single packet) | | unverified |
| `7F 03` | LCD upload header over the 2.4 GHz dongle | | unverified |

Bluetooth: the vendor software doesn't support configuration over Bluetooth.

## LCD image upload (NOVA75 ✓)

1. `04 18` begin (readback)
2. `04 72 <slot> 00 00 00 00 00 <pages lo> <pages hi>` (readback)
3. For each page: write 4096 bytes as an **output report on interface 2** (interrupt OUT `0x03`),
   then read the 64-byte ACK from interface 2 (300 ms timeout). The ACK looks like `01 5a 02 00 …`.
4. `04 02` apply (readback)

Buffer:
```
[0]       frame count
[1..N]    per-frame delay = duration_centiseconds / 2 (min 1)
[..255]   0xFF
[256..]   frames: 240*135 pixels, RGB565 little-endian, 64,800 bytes each
pad       0xFF up to a multiple of 4096
```
One frame is 16 pages. **Never** send pages as SET_REPORT control transfers: that crashes the
firmware (recover by replugging). The firmware doesn't bounds-check the image size, and on the F108 Pro
more than 141 frames overwrote the built-in menu graphics. **The NOVA75's limit is 107 frames**
(`gif_maxframes` in its driver config), i.e. at most 256 + 107 × 64,800 bytes = 1,693 pages.

## Clock sync (NOVA75 ✓)

Sequence: `04 18` → `04 28` (`byte[8]=01`) → data → `04 02`, readback on every step, no `04 F0`.
The readback after the data packet echoes the packet rather than ACKing it (`00 01 5a <yy> <mm> …`).

```
0   0x00
1   profile (1)
2   0x5A
3   year - 2000
4   month 1-12
5   day 1-31
6   hour 0-23
7   minute
8   second
9   0x00
10  day of week, 0 = Sunday
62  0xAA
63  0x55
```

## Lighting effect (NOVA75 ✓)

Sequence: `04 18` → `04 13` (`byte[8]=01`) → data (no readback) → `04 02` → `04 F0`.

```
0     mode (0 = off; IDs below)
1-3   R, G, B
8     colorful (0 = single colour, 1 = rainbow)
9     brightness 0-5
10    speed 0-5
11    direction 0-1
14-15 AA 55
```

Mode IDs: 0 Off, 1 Static, 2 SingleOn, 3 SingleOff, 4 Glittering, 5 Falling (NOVA75 driver calls it
"Fluttering"), 6 Colourful, 7 Breath, 8 Spectrum, 9 Outward, 10 Scrolling, 11 Rolling, 12 Rotating,
13 Explode, 14 Launch, 15 Ripples, 16 Flowing, 17 Pulsating, 18 Tilt, 19 Shuttle.
Verified on the NOVA75: mode 1 (Static, white) and mode 15 (Ripples, `00aaff`) displayed correctly,
so the IDs match the F108 Pro's (the NOVA75 driver also lists the same 19 names in the same order).
The driver config says `brightness_max=6` / `speed_max=6`, but that's the number of levels: on the NOVA75, brightness 6 looks the same as 5, so the range is 0–5.

## Per-key RGB (NOVA75 ✓)

1. Switch to user-light mode with the lighting sequence (`04 18` → `04 13`/`byte[8]=01` → data → `04 02` → `04 F0`),
   where the data packet is `byte[0]=0x80` (mode), `byte[9]=brightness`, `bytes[14-15]=AA 55`.
2. `04 18` → `04 23` (`byte[8]=09`) → colour table as 9 × 64-byte feature reports (readback only after
   the last) → `04 02` → `04 F0` (readback).

Colour table: 576 bytes = 144 slots of `[light_index, R, G, B]` at offset `light_index * 4`; slot 0 unused;
last two bytes `AA 55`. Unlisted keys are off. Verified on the NOVA75 with all 80 indices from
[KEYMAP.md](KEYMAP.md): WASD red, Esc green, the rest dim blue, all on the right keys.
(The f108-pro Go code writes this trailer as `55 AA`; `AA 55` works on the NOVA75.)

## Key remap (NOVA75 ✓)

Sequence: `04 18` → `04 11` (normal) or `04 27` (Fn), `byte[8]=09` → 576-byte table as 9 × 64-byte
feature reports (readback only after the last) → `04 02` → `04 F0` (readback).

576-byte table of 4-byte slots, where the slot position is `key_index * 4`, ending in a trailer `AA 55`
at `0x23E`. **Each send replaces the whole layer**: slots left at zero revert to default, so an all-zero
table is a reset. Verified on the NOVA75 by mapping End (`key_index` 120) to `x` (`02 00 1B 00`), Fn+K to `z` on the Fn layer, and resetting both.
Slot formats:

| Type | Bytes | Meaning |
|---|---|---|
| `00` | `00 00 00 00` | no remap |
| `01` | `01 p1 p2 00` | special: `01 01` Num Lock, `01 02` Caps Lock, `01 04` Scroll Lock, `03 01` Calculator, `03 FF` Lock PC |
| `02` | `02 <mods> <hid usage> 00` | key with modifiers (bitmask: `01` LCtrl, `02` LShift, `04` LAlt, `08` LWin/Cmd, `10`/`20`/`40`/`80` right-hand). A bare modifier is `02 <bit> 00 00` |
| `03` | `03 <usage> 00 00` | consumer key: `CD` play/pause, `B7` stop, `B6` prev, `B5` next, `E9` vol+, `EA` vol−, `E2` mute |
| `05` | `05 02 <v> 00` | profile switch (unverified) |
| `06` | `06 <macro#> <loops> 00` | run stored macro (NOVA75 ✓ with loops = 1) |
| `07` | `07 p1 p2 p3` | mouse function (unverified) |

`key_index` values are **model-specific**. The NOVA75's 80 keys are listed in [KEYMAP.md](KEYMAP.md)
(extracted from its official driver). Per-key RGB uses `light_index`, which equals `key_index` on this board.

## Real-time lighting (NOVA75 ✓)

The driver's "Real-time Lighting" (`DeviceDriver.exe` 0x427f60). Unlike the other commands it uses a fast
sender (0x44efa0): command packets get a readback, data packets are sent back to back about 5 ms apart with no readback.

1. `04 20`, `byte[8]=08` (RGB; `03` = mono) with readback → `04 20 00 01`
2. 512 bytes as 8 × 64-byte feature reports: entries `[light_index, R, G, B]` **packed in order** (not at
   `light_index * 4`; byte 0 identifies the key). Unlisted keys are off. No trailer.
3. `04 02` with readback

No `04 18` and no `04 F0`. Nothing is written to flash, so frames can be streamed. Measured on macOS
with hidapi: about 12 frames/s for all 80 keys. A rainbow wave demo displayed correctly.

## Macros (NOVA75 ✓)

Upload (replaces every stored macro): `04 19` (readback) → `04 15` with `byte[8]` = packet count (readback)
→ buffer as N × 64-byte feature reports (readback after the last) → `04 02` (readback). No `04 18`.

Buffer (max 0xE00): 100 header slots × 4 bytes = u16 LE offset of the macro's block + `00 00`
(`FF FF FF FF` = empty). Each block: u16 LE event count, 6 zero bytes, then 4-byte events
`[delay_lo, delay_hi, code, flag]`: `B0` key down, `30` key up, `90` mouse down, `10` mouse up (codes
`01` left, `04` right, `02` middle), `50` delay. Padded to 64 bytes; last two bytes `AA 55`.
Limit: (macros + events) × 8 ≤ 2700.

**Every key/mouse event must be followed by a delay event (≥ 10 ms)**, and the count includes them. The
driver always does this (`DeviceDriver.exe` 0x42d909). Without it the NOVA75 presses the first key and
never releases it, so the OS auto-repeats it. Verified: macro "hi" bound to End via `06 00 01 00`.

## Function settings (NOVA75 ✓)

From `DeviceDriver.exe` 1.0.0.4 (sender at 0x4141a0): `04 18` → `04 17` (`byte[2]=01`, `byte[8]=01`, readback)
→ data (no readback) → `04 02`. Data: `[0-1] 00 01`, `[2]` block Alt+Tab, `[3]` block Alt+F4,
`[4]` block Win key, `[5]` fn_switch, `[6]` sleep (0 never, 1 = 1 min, 2 = 5 min, 3 = 30 min),
`[8]` key response level 1–5, `[62-63] AA 55`. The checkbox-to-byte mapping is inferred from the order
the dialog creates its controls.
Applied on the NOVA75 with sleep = 5 min, response = level 2, nothing blocked: the keyboard ACKed every step, and
typing and Cmd shortcuts work normally afterwards. Whether sleep and blocking actually take effect hasn't been observed yet.

## Firmware

The vendor app doesn't flash firmware itself. It bundles Sonix's "HFD ISP Tool" for the SN32F290.
It compares against `CurVersion=0x0100`, which matches `bcdDevice`. In ISP mode the device
re-enumerates as `0C45:7140` / `0C45:7141`. See [DEVICE.md](DEVICE.md#firmware-updater-sonix-hfd-isp-tool).
