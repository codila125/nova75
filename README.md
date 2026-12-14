# nova75

[![CI](https://github.com/codila125/nova75/actions/workflows/ci.yml/badge.svg)](https://github.com/codila125/nova75/actions/workflows/ci.yml) [![CodeQL](https://github.com/codila125/nova75/actions/workflows/github-code-scanning/codeql/badge.svg)](https://github.com/codila125/nova75/actions/workflows/github-code-scanning/codeql) [![License: MIT](https://img.shields.io/github/license/codila125/nova75.svg)](LICENSE)

Open-source control for the **AULA NOVA75** keyboard, without the vendor driver. Written in Rust;
works on macOS and anything else hidapi supports.

- upload a custom image or GIF to the keyboard's 240×135 screen
- sync the screen's clock to your computer's time
- set the backlight effect, colour, brightness and speed
- set per-key colours
- remap keys (normal and Fn layers)
- store macros and bind them to keys
- set sleep time, key response (debounce) and key blocking
- stream real-time per-key lighting (~12 fps), with animated presets

Configuration works over the USB cable only (not Bluetooth or the 2.4 GHz dongle).

## Install

```bash
cargo install --path crates/nova75-cli     # installs the `nova75` binary
```

Or run it from the repo with `cargo run --release -- <command>`.

## Usage

```bash
# screen (PNG/JPEG/GIF, up to 107 frames); --fit pad letterboxes, --preview writes a PNG instead
nova75 image photo.png
nova75 image anim.gif --fit pad

# clock
nova75 clock

# built-in effects: off static singleon singleoff glittering fluttering colourful breath spectrum
# outward scrolling rolling rotating explode launch ripples flowing pulsating tilt shuttle
nova75 light ripples -c 00aaff -b 5 -s 3
nova75 light rolling --rainbow                  # factory default

# per-key colours (unlisted keys are off unless --all is given)
nova75 perkey --all 000030 w=ff0000 a=ff0000 s=ff0000 d=ff0000

# remap: each call replaces the whole layer
nova75 remap capslock=ctrl end=cmd+c f1=mute
nova75 remap --fn up=volup down=voldown
nova75 remap --reset                            # back to stock (add --fn for the Fn layer)

# macros, then bind them
nova75 macro --macro text:hello --macro key:cmd+c delay:50 key:cmd+v
nova75 remap f1=macro:0 f2=macro:1

# function settings (all are sent every time)
nova75 settings --sleep 5m --response 2          # add --block-win / --block-alt-f4 / --block-alt-tab

# animated presets streamed live (no flash writes); Ctrl-C restores the built-in effect
nova75 anim ocean                               # wave aurora fire matrix breathe twinkle ocean showcase
nova75 anim breathe -c ff3366 -s 0.5 -b 0.6

nova75 keys                                     # key names, remap targets, effects, presets
nova75 state                                    # what was last applied
nova75 read                                     # what the keyboard has stored
```

Every command that sends something has `--dry-run` (or `--preview` for images) to show the bytes
without touching the keyboard. If an image doesn't appear, switch the screen to its custom image
mode with the knob or the screen's menu.

## Library

The `nova75` crate is a library first; the CLI is a thin layer over it.

```rust,no_run
use nova75::{Action, Effect, EffectConfig, Layer, Level, Nova75, Rgb, Settings, Step};

let mut kb = Nova75::open()?;
kb.set_effect(&EffectConfig { effect: Effect::Ripples, color: Rgb::new(0, 170, 255), ..Default::default() })?;
kb.set_key_colors([("w", Rgb::new(255, 0, 0))], Some(Rgb::new(0, 0, 40)), Level::MAX)?;
kb.remap(Layer::Normal, [("capslock", "ctrl".parse::<Action>()?)])?;
kb.set_macros(&[vec!["text:hello".parse::<Step>()?]])?;
kb.set_settings(Settings::default())?;
kb.sync_clock_now()?;
# Ok::<(), nova75::Error>(())
```

- **Errors:** everything returns `nova75::Result`. Nothing panics, prints or exits.
  `Error::NotConnected` means the cable isn't plugged in.
- **State:** `Nova75` records what it applied in `~/.config/nova75/state.json` (override with
  `NOVA75_STATE`). The `read_*` methods ask the keyboard instead: identity, settings, lighting,
  per-key colours, normal-layer remaps and macros. Only the Fn layer can't be read.
- **Testing and other backends:** `Transport` is the USB boundary. `HidTransport` is the real one
  (feature `hid`, on by default); implement the trait to use a fake or another backend.
- **Bytes:** each module has pure builders (`EffectConfig::packet`, `remap::table`,
  `macros::buffer`, `Frames::to_buffer`, `live::encode`, …) that return the exact wire bytes.

Run `cargo doc --open` for the full API documentation.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings     # pedantic lints are on (see Cargo.toml)
cargo test --workspace                                    # no keyboard needed
cargo doc --workspace --no-deps
cargo deny check                                          # licences and advisories (cargo install cargo-deny)
```

The tests check every packet against bytes verified on a real NOVA75 and run each command sequence
against a fake keyboard. CI runs all of the above on Linux, macOS and Windows.

The Python scripts in [`tools/`](tools/) are one-off investigation helpers (HID descriptor dumps and
a passive listener); they need `pip install hidapi`.

## Device

| | |
|---|---|
| USB ID | `0C45:800A` (Sonix SN32F290) |
| Interface 0 | keyboard |
| Interface 1 | media / mouse |
| Interface 2 | vendor `0xFF68`: LCD data, 4096-byte output, 64-byte input |
| Interface 3 | vendor `0xFF13`: config, 64-byte feature reports |

## Docs

- [docs/DEVICE.md](docs/DEVICE.md): USB IDs, interfaces, endpoints, report layouts, screen specs, open questions
- [docs/KEYMAP.md](docs/KEYMAP.md): all 80 keys with `key_index` / `light_index` / HID codes (also [`layout.json`](crates/nova75/data/layout.json))
- [docs/PROTOCOL.md](docs/PROTOCOL.md): command reference with verification status
- [docs/FIRMWARE.md](docs/FIRMWARE.md): static analysis of the stock firmware (hardware, read-back commands, clock screen)
- [docs/descriptors/](docs/descriptors/): raw and decoded HID report descriptors; regenerate with `tools/dump_descriptors.py`

## Safety

The firmware does not bounds-check uploads. On the F108 Pro, uploads over 141 frames overwrote the
built-in menu graphics. The NOVA75's official driver caps uploads at 107 frames, and so does this
tool. If the keyboard freezes, unplug and replug it.

## Credits

The protocol was first reverse-engineered by [parsiya/f108-pro](https://github.com/parsiya/f108-pro)
(MIT) for the AULA F108 Pro, which shares the NOVA75's USB ID and interface layout. Verified working
on a NOVA75 over USB.
