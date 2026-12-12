# nova75

Open-source tools for the **AULA NOVA75** keyboard on macOS (and anything else hidapi supports), without the vendor driver.

Currently:
- upload a custom image or GIF to the keyboard's 240×135 screen
- sync the screen's clock to your computer's time
- set the backlight effect, colour, brightness and speed
- set per-key colours
- remap keys (normal and Fn layers)
- store macros and bind them to keys
- set sleep time, key response (debounce) and key blocking
- stream real-time per-key lighting (~12 fps) from the Mac, with animated presets

## Install

```bash
uv venv && uv pip install -e .
```

## Usage

Plug the keyboard in **by cable**, then:

```bash
# upload an image (cropped to fill the screen)
.venv/bin/nova75-lcd photo.png

# letterbox instead of crop
.venv/bin/nova75-lcd photo.png --fit pad

# check the resized result without touching the keyboard
.venv/bin/nova75-lcd photo.png --preview out.png

# GIFs work too (capped at 107 frames, see Safety)
.venv/bin/nova75-lcd anim.gif
```

```bash
# set the keyboard clock to local time
.venv/bin/nova75-clock

# backlight: static white, ripples in light blue, rainbow wave
.venv/bin/nova75-light static -c ffffff
.venv/bin/nova75-light ripples -c 00aaff -b 5 -s 3
.venv/bin/nova75-light rolling --rainbow
.venv/bin/nova75-light off

# per-key: dim blue everywhere, WASD red, Esc green (names: nova75-perkey --list)
.venv/bin/nova75-perkey --all 000030 w=ff0000 a=ff0000 s=ff0000 d=ff0000 esc=00ff00

# remap: each call replaces the whole layer; unlisted keys go back to default
.venv/bin/nova75-remap capslock=lctrl end=cmd+c f1=mute
.venv/bin/nova75-remap --fn up=volup down=voldown     # Fn layer
.venv/bin/nova75-remap --reset                         # back to stock (add --fn for the Fn layer)
.venv/bin/nova75-remap --list                          # key names, modifiers, media actions

# macros: upload (replaces all stored macros), then bind
.venv/bin/nova75-macro --macro "text:hello" --macro "key:cmd+c" "delay:50" "key:cmd+v"
.venv/bin/nova75-remap f1=macro:0 f2=macro:1
.venv/bin/nova75-macro --clear
```

Effects: off, static, singleon, singleoff, glittering, fluttering, colourful, breath, spectrum, outward,
scrolling, rolling, rotating, explode, launch, ripples, flowing, pulsating, tilt, shuttle.

If the image doesn't appear, switch the screen to its custom image/GIF mode with the knob or the screen's menu.

## Device

| | |
|---|---|
| USB ID | `0C45:800A` (Sonix) |
| Interface 0 | keyboard |
| Interface 1 | media / mouse |
| Interface 2 | vendor `0xFF68`: LCD data, 4096-byte output, 64-byte input |
| Interface 3 | vendor `0xFF13`: config, 64-byte feature reports |

## Docs

- [docs/DEVICE.md](docs/DEVICE.md): USB IDs, interfaces, endpoints, report layouts, screen specs, open questions
- [docs/KEYMAP.md](docs/KEYMAP.md): all 80 keys with `key_index` / `light_index` / HID codes (also [`nova75/layout.json`](nova75/layout.json))
- [docs/PROTOCOL.md](docs/PROTOCOL.md): command reference (LCD, clock, lighting, remap) with verification status
- [docs/descriptors/](docs/descriptors/): raw and decoded HID report descriptors; regenerate with `tools/dump_descriptors.py`

## Protocol

1. `04 18` begin: feature report on interface 3, then GET_REPORT readback (`byte[3] = 01` is ACK)
2. `04 72 <slot>` header, page count as uint16 LE in bytes 8–9
3. Data: 4096-byte pages as **interrupt OUT** on interface 2, 64-byte ack after each. Sending pages as SET_REPORT control transfers crashes the firmware.
4. `04 02` apply

Image buffer: 256-byte header (`byte0` = frame count, `byte1..N` = per-frame delay in centiseconds ÷ 2, rest `0xFF`), then 240×135 RGB565 little-endian frames, padded to a multiple of 4096.

## Safety

The firmware does not bounds-check uploads. On the F108 Pro, uploads over 141 frames overwrote the built-in menu graphics. The NOVA75's official driver caps uploads at 107 frames, and so does this tool. If the keyboard freezes, unplug and replug it.

## Credits

The protocol was reverse-engineered by [parsiya/f108-pro](https://github.com/parsiya/f108-pro) (MIT) for the AULA F108 Pro, which shares the NOVA75's USB ID and interface layout. Verified working on a NOVA75 over USB.

## Roadmap

```bash
# animated presets, streamed live (no flash writes); Ctrl-C restores the built-in effect
.venv/bin/nova75-anim ocean                  # wave, aurora, fire, matrix, breathe, twinkle, ocean, showcase
.venv/bin/nova75-anim breathe -c ff3366 -s 0.5 -b 0.6
```

```bash
# function settings: all values are sent every time
.venv/bin/nova75-settings --sleep 5m --response 2            # add --block-win / --block-alt-f4 / --block-alt-tab
```

Next: live lighting and screen from the Mac. These likely work on the NOVA75 too.
