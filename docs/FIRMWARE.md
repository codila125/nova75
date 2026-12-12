# AULA NOVA75: firmware notes

Findings from **static analysis** of the stock firmware V1.00 (2025-09-28), as shipped inside the
official updater. Nothing here has been flashed or executed; addresses refer to that exact build.
The firmware itself is AULA's copyrighted code and is **not** included in this repository.

To reproduce: extract `SN32F290.hex` from the updater (see [DEVICE.md](DEVICE.md#reproducing-the-extraction)),
convert it to a flat image, and disassemble it as Thumb (Cortex-M). Ghidra works well; a linear
capstone sweep was enough for everything below.

## Layout

| Item | Value |
|---|---|
| CPU | ARM **Cortex-M0** (vector table has no MemManage/BusFault/UsageFault handlers; no hardware divide) |
| Flash | 256 KB at `0x00000`; the application occupies `0x00000`–`0x16800` (~90 KB) |
| Reset / SP | reset handler `0x7EE5` (Thumb), initial SP `0x20002B18` |
| End marker | `55 55 AA AA` at `0x3FFFC`, alone in the last 256-byte block. A **constant**, not a checksum of the code |
| Bootloader | Not in flash (the application starts at `0x0`), so the ISP mode (`0C45:7140/7141`) is presumably the chip's boot ROM |
| Free flash | `0x16800`–`0x3FF00` is erased and not referenced by the code |

## Hardware the firmware talks to

| Device | Bus / address | Evidence |
|---|---|---|
| **LCD controller**, ST7789-style | SPI-like, command `0x62CC`, data `0x62E6` | Init sequence at `0x6440` (gamma tables `E0`/`E1`). The main MCU draws the screen itself |
| **Real-time clock**, PCF8563-compatible | I2C `0xA2`/`0xA3`, registers `0x02`–`0x08` | BCD write at `0x68D4`, read at `0x6902`, BCD↔binary at `0x6878`/`0x6812`. 24-hour only |
| **Battery fuel gauge**, CellWise-style (CW2015 family register layout) | I2C `0xC6`/`0xC7` (7-bit `0x63`) | Register read at `0x6D84`; SOC = reg `0x04` (%) + reg `0x05` (1/256 %), computed at `0x6CBE` |
| Wireless module | UART | Framed messages with type bytes `0x5A`/`0x5B`/`0x5C` parsed around `0x4040`–`0x4230` |

## Configuration commands

The handler at `0x3B44` dispatches on the command byte; `0x39A4` validates it. Every write command we
use has an **even-numbered read-back partner** that returns the stored settings from internal flash.
The vendor driver never sends them, which is why the keyboard looked write-only.

| Read | Write | Flash page | Content |
|---|---|---|---|
| `04 05` | – | `0x8F80`, 2 packets | device info: `45 0C` (VID `0x0C45`), `01 88`, `00 01` (version 1.00) |
| `04 16` | `04 17` | `0x9000`, 1 packet | function settings |
| `04 10` | `04 11` | `0x9400`, 9 packets | remaps, normal layer |
| `04 12` | `04 13` | `0x9800`, 1 packet | lighting effect |
| `04 22` | `04 23` | `0x9C00`, 9 packets | per-key colours |
| `04 14` | `04 15` | `0xA000`, 48 packets | macros |

**All six reads are verified on the NOVA75** and used by `nova75 read`. Frame them like writes:

1. `04 18` (begin), ACK
2. `04 <read op> 00 00 00 00 00 00 <packets>`
3. GET_REPORTs until `packets` × 64 bytes of data have arrived
4. `04 02` (apply), **always**, even if something failed; reply bytes 4–5 change with the data,
   probably a checksum

The reply to step 2 is **sometimes an ACK and sometimes already the first data packet**; it depends
on firmware timing (it shows up reliably right after a clock sync). Treat the reply as data unless
it is exactly the ACK (`04 <op> 00 01`, then the command's zero bytes). No data packet looks like
that. A transaction left open (no `04 02`) makes the keyboard refuse every later command, writes
included, until a lone `04 02`, `04 18`, `04 02` clears it. Nothing is written by a read.

Observed data: `04 05` → `40 30 00 00 45 0C 0A 80 00 01 FF FF` (VID `0x0C45`, PID `0x800A`, version
`0x0100`; the stock image holds `01 88` there, so the updater patches the PID in when flashing).
`04 12` and `04 16` return byte-for-byte the effect and settings packets last written with `04 13`
and `04 17`.

`04 10` returns the normal layer's 576-byte remap table and `04 22` the per-key colour table, both
in the format they are written in. `04 14` returns the whole 48-packet macro area in the upload
format; empty slots are `FF FF FF FF` and the rest of the area holds leftovers from earlier uploads. There is no read for the Fn layer. The read path is a plain memory read (`0x397A` points the USB
transfer at the flash address), so it should be low-risk, but the exact host sequence (header, packet
count, GET_REPORT pacing) still has to be tested.

Other accepted commands: `04 20` (live lighting), `04 72` (LCD upload), `04 F5` (key-colour readback),
and two undocumented ones. **`04 38`** disables an interrupt (NVIC bit 19) and re-initialises
peripherals exactly like `04 72` does, so it is probably a second bulk-upload mode. **`04 AB`** only
switches the handler into an internal state 4. Treat both as dangerous until understood.

The read/write direction above is inferred from the flag the handler passes with the flash address
(`1` for the even command, `2` for the odd one we already use as a write).

## Screen

The clock screen is drawn at `0xE0C0`–`0xE23A` with generic font routines (number `0x10FD4`, string
`0x10F90`, character `0x10E80`):

| Field | Source (time struct at `0x200001CC`) | Position, font |
|---|---|---|
| `YYYY/MM/DD` | bytes 0 (+2000), 1, 3 | x=3, y=3, 12 px, cyan `0x07FF` |
| `HH:MM:SS` | bytes 4, 5, 6 | x=32, y=22, 24 px, white |
| battery `%` | `0x200000E0` | top right; 1–3 digits |

The hour is read in exactly one place, `ldrb r2, [r0, #4]` at **`0xE14C`**.

### 12-hour clock (design, not applied)

Replace the 4 bytes at `0xE14C` (`ldrb r2,[r0,#4]; movs r3,#2`) with a `bl` to a stub in free flash:

```asm
hook:  ldrb r2, [r0, #4]   @ hour 0–23
       cmp  r2, #12
       blo  1f
       subs r2, #12        @ 13–23 → 1–11
1:     cmp  r2, #0
       bne  2f
       movs r2, #12        @ 0 → 12
2:     movs r3, #2         @ replaced instruction
       bx   lr
```

The enclosing function returns with `pop {…, pc}`, so clobbering `lr` is safe. The result has no
AM/PM indicator. Flashing it requires the vendor's Windows updater and a confirmed recovery path
(boot ROM entry or SWD); neither has been checked.

## Battery percentage

Every ~50 main-loop ticks the firmware reads the fuel gauge (`0x6D5E`), stores voltage, SOC and a
third value at `0x20001F50`+4/+8/+12, and passes SOC to `0x42B8`, which updates the screen value
only when it changes and picks an icon level (>95 → 5 bars, >75 → 4, …). Readings above 100 % are
clamped, and five in a row trigger a gauge restart (`0x6CA0`). Because a dedicated fuel gauge does
the estimate, the shown percentage should be reasonably accurate.
