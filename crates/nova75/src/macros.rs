//! Stored macros. Bind them to keys with the remap action `macro:N`.
//!
//! Upload (replaces every macro): `04 19` → `04 15` (byte 8 = packet count) → N × 64-byte
//! packets (readback after the last) → `04 02`. There is no `04 18` begin.
//! Read back: `04 14` returns the whole 48-packet area; see [`parse_buffer`] and [`decompile`].
//!
//! Buffer: 100 header slots × 4 bytes (`u16` LE offset of the macro's block, `00 00`; `FF FF FF FF`
//! = empty), then per macro a `u16` LE event count + 6 zero bytes, then 4-byte events
//! `[delay_lo, delay_hi, code, flag]` with flags `B0` key down, `30` key up, `50` delay.
//!
//! **Every key event must be followed by a delay event** (at least 10 ms). The vendor driver always
//! does this; without it the firmware holds the first key down forever.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::device::Device;
use crate::layout::{hid_code, hid_name};
use crate::packet::{TRAILER, command, op};
use crate::remap::Modifiers;
use crate::transport::Transport;
use crate::{Error, Result};

/// Number of macro slots.
pub const MAX_MACROS: u8 = 100;
/// Shortest delay the firmware accepts, in milliseconds.
pub const MIN_DELAY_MS: u16 = 10;
/// Firmware buffer limit: `(macros + events) * 8` may not exceed this.
const SIZE_LIMIT: usize = 2700;
/// Packets in the macro area returned by `04 14`.
const AREA_PACKETS: u8 = 48;
const HEADER_LEN: usize = MAX_MACROS as usize * 4;
const LSHIFT_HID: u8 = 0xE1;

/// One macro event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// Press a key (HID code).
    KeyDown(u8),
    /// Release a key (HID code).
    KeyUp(u8),
    /// Wait this many milliseconds.
    Delay(u16),
}

impl Event {
    /// The 4-byte wire encoding.
    #[must_use]
    pub fn to_bytes(self) -> [u8; 4] {
        match self {
            Self::KeyDown(code) => [0, 0, code, 0xB0],
            Self::KeyUp(code) => [0, 0, code, 0x30],
            Self::Delay(ms) => {
                let [lo, hi] = ms.to_le_bytes();
                [lo, hi, 0, 0x50]
            }
        }
    }

    /// Decode the 4-byte wire encoding; the inverse of [`to_bytes`](Self::to_bytes).
    ///
    /// # Errors
    /// An unknown event flag.
    pub fn from_bytes(bytes: [u8; 4]) -> Result<Self> {
        match bytes {
            [_, _, code, 0xB0] => Ok(Self::KeyDown(code)),
            [_, _, code, 0x30] => Ok(Self::KeyUp(code)),
            [lo, hi, _, 0x50] => Ok(Self::Delay(u16::from_le_bytes([lo, hi]))),
            _ => Err(Error::invalid(format!("unknown macro event {bytes:02x?}"))),
        }
    }
}

impl fmt::Display for Event {
    /// `down:0x0b`, `up:0x0b`, `wait:10`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyDown(code) => write!(f, "down:{code:#04x}"),
            Self::KeyUp(code) => write!(f, "up:{code:#04x}"),
            Self::Delay(ms) => write!(f, "wait:{ms}"),
        }
    }
}

/// One step of a macro, as written on the command line: `text:hello`, `key:cmd+c`, `delay:50`.
///
/// ```
/// use nova75::Step;
/// let s: Step = "key:cmd+v".parse()?;
/// assert_eq!(s, Step::Key("cmd+v".into()));
/// assert_eq!(s.to_string(), "key:cmd+v");
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// Type this text (ASCII letters, digits, punctuation, space, newline, tab).
    Text(String),
    /// Press a combination like `cmd+shift+4`: all down in order, then up in reverse.
    Key(String),
    /// Wait after the previous key event (milliseconds; at least 10).
    Delay(u16),
}

impl FromStr for Step {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::invalid(format!("bad step {s:?}; use text:..., key:... or delay:MS"));
        match s.split_once(':').ok_or_else(bad)? {
            ("text", v) => Ok(Self::Text(v.to_owned())),
            ("key", v) => Ok(Self::Key(v.to_owned())),
            ("delay", v) => v.parse().map(Self::Delay).map_err(|_| bad()),
            _ => Err(bad()),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(t) => write!(f, "text:{t}"),
            Self::Key(k) => write!(f, "key:{k}"),
            Self::Delay(ms) => write!(f, "delay:{ms}"),
        }
    }
}

/// Turn steps into events, adding the required delay after every key event.
///
/// # Errors
/// Untypeable text, unknown keys, or a macro that starts with a delay.
pub fn compile(steps: &[Step]) -> Result<Vec<Event>> {
    let mut keyed: Vec<(Event, u16)> = Vec::new();
    for step in steps {
        match step {
            Step::Text(text) => keyed.extend(text_events(text)?.into_iter().map(|e| (e, MIN_DELAY_MS))),
            Step::Key(combo) => keyed.extend(combo_events(combo)?.into_iter().map(|e| (e, MIN_DELAY_MS))),
            Step::Delay(ms) => {
                let last =
                    keyed.last_mut().ok_or_else(|| Error::invalid("a macro can't start with a delay"))?;
                last.1 = (*ms).max(MIN_DELAY_MS);
            }
        }
    }
    Ok(keyed.into_iter().flat_map(|(e, ms)| [e, Event::Delay(ms)]).collect())
}

/// Build the upload buffer for up to [`MAX_MACROS`] compiled macros (index = macro number).
///
/// # Errors
/// Too many macros, or more events than the firmware can store.
pub fn buffer(macros: &[Vec<Event>]) -> Result<Vec<u8>> {
    if macros.len() > usize::from(MAX_MACROS) {
        return Err(Error::invalid(format!("at most {MAX_MACROS} macros")));
    }
    let events: usize = macros.iter().map(Vec::len).sum();
    if (macros.len() + events) * 8 > SIZE_LIMIT {
        return Err(Error::invalid("macros too large for the keyboard (about 330 events in total)"));
    }
    let mut buf = vec![0xFF; HEADER_LEN];
    for (i, events) in macros.iter().enumerate().filter(|(_, e)| !e.is_empty()) {
        let offset = u16::try_from(buf.len()).map_err(|_| Error::invalid("macro buffer too large"))?;
        let [lo, hi] = offset.to_le_bytes();
        buf[i * 4..i * 4 + 4].copy_from_slice(&[lo, hi, 0, 0]);
        let count = u16::try_from(events.len()).map_err(|_| Error::invalid("macro too long"))?;
        buf.extend_from_slice(&count.to_le_bytes());
        buf.extend_from_slice(&[0; 6]);
        buf.extend(events.iter().flat_map(|e| e.to_bytes()));
    }
    let padding = (64 - (buf.len() + 2) % 64) % 64;
    buf.resize(buf.len() + padding, 0);
    buf.extend_from_slice(&TRAILER);
    Ok(buf)
}

/// Parse a macro area (as read back with `04 14`) into `{macro number: events}`. Empty slots are
/// left out.
///
/// # Errors
/// A header shorter than 400 bytes, a block outside the data, or an unknown event.
pub fn parse_buffer(data: &[u8]) -> Result<BTreeMap<u8, Vec<Event>>> {
    let header = data.get(..HEADER_LEN).ok_or_else(|| Error::invalid("macro area is too short"))?;
    let (slots, _) = header.as_chunks::<4>();
    let mut macros = BTreeMap::new();
    for (index, slot) in (0..MAX_MACROS).zip(slots) {
        if matches!(slot, [0xFF, 0xFF, 0xFF, 0xFF] | [0, 0, 0, 0]) {
            continue;
        }
        let bad = || Error::invalid(format!("macro {index} points outside the macro area"));
        let start = usize::from(u16::from_le_bytes([slot[0], slot[1]]));
        let count = data.get(start..start + 2).map(|c| usize::from(u16::from_le_bytes([c[0], c[1]])));
        let count = count.filter(|_| start >= HEADER_LEN).ok_or_else(bad)?;
        let events = data.get(start + 8..start + 8 + count * 4).ok_or_else(bad)?;
        let (events, _) = events.as_chunks::<4>();
        macros.insert(index, events.iter().map(|&e| Event::from_bytes(e)).collect::<Result<_>>()?);
    }
    Ok(macros)
}

/// Turn events back into steps (`text:hi`, `key:cmd+c`, `delay:50`) when that reproduces them
/// exactly, else `None`. Macros written by other tools may use timings steps can't express.
///
/// ```
/// use nova75::macros::{compile, decompile};
/// let steps = vec!["text:Hi!".parse()?, "key:cmd+v".parse()?, "delay:50".parse()?];
/// let events = compile(&steps)?;
/// let back = decompile(&events).unwrap();
/// assert_eq!(back.iter().map(ToString::to_string).collect::<Vec<_>>(), ["text:Hi!", "key:cmd+v", "delay:50"]);
/// # Ok::<(), nova75::Error>(())
/// ```
#[must_use]
pub fn decompile(events: &[Event]) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut text = String::new();
    let mut rest = events;
    while !rest.is_empty() {
        let (chord, delay, tail) = next_chord(rest)?;
        rest = tail;
        if let Some(ch) = chord_char(&chord) {
            text.push(ch);
        } else {
            flush_text(&mut text, &mut steps);
            steps.push(Step::Key(chord_name(&chord)?));
        }
        if delay != MIN_DELAY_MS {
            flush_text(&mut text, &mut steps);
            steps.push(Step::Delay(delay));
        }
    }
    flush_text(&mut text, &mut steps);
    (compile(&steps).ok()? == events).then_some(steps)
}

/// One chord: keys pressed in order, then released in reverse, each event followed by a delay.
/// Returns the codes, the delay after the last release, and the remaining events.
fn next_chord(events: &[Event]) -> Option<(Vec<u8>, u16, &[Event])> {
    let mut codes = Vec::new();
    let mut i = 0;
    while let Some(&Event::KeyDown(code)) = events.get(i) {
        codes.push(code);
        i += 2;
    }
    let mut delay = MIN_DELAY_MS;
    for &code in codes.iter().rev() {
        if events.get(i) != Some(&Event::KeyUp(code)) {
            return None;
        }
        let Some(&Event::Delay(ms)) = events.get(i + 1) else { return None };
        delay = ms;
        i += 2;
    }
    (!codes.is_empty()).then(|| (codes, delay, &events[i..]))
}

/// The character a chord types, if it is a plain or Shift+key character.
fn chord_char(codes: &[u8]) -> Option<char> {
    let (code, shift) = match *codes {
        [code] => (code, false),
        [LSHIFT_HID, code] => (code, true),
        _ => return None,
    };
    (0x20u8..0x7F).map(char::from).chain(['\n', '\t']).find(|&ch| char_code(ch) == Some((code, shift)))
}

/// A chord as `key:` syntax, e.g. `cmd+shift+4`.
fn chord_name(codes: &[u8]) -> Option<String> {
    let names = codes
        .iter()
        .map(|&code| match code {
            0xE0..=0xE7 => {
                Modifiers::from_bits(1 << (code - 0xE0))?.canonical_names().next().map(str::to_owned)
            }
            _ => hid_name(code).map(str::to_owned),
        })
        .collect::<Option<Vec<_>>>()?;
    Some(names.join("+"))
}

fn flush_text(text: &mut String, steps: &mut Vec<Step>) {
    if !text.is_empty() {
        steps.push(Step::Text(std::mem::take(text)));
    }
}

pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<BTreeMap<u8, Vec<Event>>> {
    parse_buffer(&dev.read(op::READ_MACRO, AREA_PACKETS)?)
}

pub(crate) fn send<T: Transport>(dev: &mut Device<T>, buffer: &[u8]) -> Result<u8> {
    let packets = u8::try_from(buffer.len() / 64).map_err(|_| Error::invalid("macro buffer too large"))?;
    dev.command(&command(op::MACRO_BEGIN, 0, 0))?;
    dev.command(&command(op::MACRO, 0, packets))?;
    dev.send_chunks(buffer, true, dev.delay())?;
    dev.apply()?;
    Ok(packets)
}

fn text_events(text: &str) -> Result<Vec<Event>> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        let (code, shift) = char_code(ch).ok_or_else(|| Error::invalid(format!("can't type {ch:?}")))?;
        if shift {
            out.push(Event::KeyDown(LSHIFT_HID));
        }
        out.extend([Event::KeyDown(code), Event::KeyUp(code)]);
        if shift {
            out.push(Event::KeyUp(LSHIFT_HID));
        }
    }
    Ok(out)
}

fn combo_events(spec: &str) -> Result<Vec<Event>> {
    let codes = spec
        .split('+')
        .map(|part| {
            Modifiers::from_alias(part)
                .map(modifier_hid)
                .or_else(|| hid_code(part))
                .ok_or_else(|| Error::invalid(format!("unknown key {part:?}")))
        })
        .collect::<Result<Vec<u8>>>()?;
    Ok(codes.iter().map(|&c| Event::KeyDown(c)).chain(codes.iter().rev().map(|&c| Event::KeyUp(c))).collect())
}

/// HID usage of a single modifier key (`LCTRL` = `0xE0` … `RGUI` = `0xE7`).
fn modifier_hid(m: Modifiers) -> u8 {
    // `from_alias` yields exactly one bit, so its position is 0..8.
    0xE0 + u8::try_from(m.bits().trailing_zeros()).unwrap_or(0)
}

/// HID code and whether Shift is needed, for a US-layout character.
fn char_code(ch: char) -> Option<(u8, bool)> {
    const SHIFTED_DIGITS: &str = "!@#$%^&*()";
    const PUNCT: &[(char, char, u8)] = &[
        ('-', '_', 0x2D),
        ('=', '+', 0x2E),
        ('[', '{', 0x2F),
        (']', '}', 0x30),
        ('\\', '|', 0x31),
        (';', ':', 0x33),
        ('\'', '"', 0x34),
        ('`', '~', 0x35),
        (',', '<', 0x36),
        ('.', '>', 0x37),
        ('/', '?', 0x38),
    ];
    let byte = u8::try_from(ch).ok()?;
    match ch {
        'a'..='z' => Some((0x04 + (byte - b'a'), false)),
        'A'..='Z' => Some((0x04 + (byte - b'A'), true)),
        '1'..='9' => Some((0x1E + (byte - b'1'), false)),
        '0' => Some((0x27, false)),
        ' ' => Some((0x2C, false)),
        '\n' => Some((0x28, false)),
        '\t' => Some((0x2B, false)),
        _ => SHIFTED_DIGITS
            .chars()
            .position(|c| c == ch)
            .and_then(|i| u8::try_from(i).ok())
            .map(|i| (0x1E + i, true))
            .or_else(|| {
                PUNCT.iter().find_map(|&(plain, shifted, code)| {
                    (ch == plain).then_some((code, false)).or((ch == shifted).then_some((code, true)))
                })
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(s: &[&str]) -> Vec<Step> {
        s.iter().map(|x| x.parse().unwrap()).collect()
    }

    #[test]
    fn hi_matches_verified_buffer() {
        let buf = buffer(&[compile(&steps(&["text:hi"])).unwrap()]).unwrap();
        assert_eq!(buf.len(), 448);
        assert_eq!(&buf[..8], &[0x90, 0x01, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        let block: Vec<u8> = [
            [8, 0, 0, 0, 0, 0, 0, 0].as_slice(),
            &[0, 0, 0x0b, 0xb0, 0x0a, 0, 0, 0x50, 0, 0, 0x0b, 0x30, 0x0a, 0, 0, 0x50],
            &[0, 0, 0x0c, 0xb0, 0x0a, 0, 0, 0x50, 0, 0, 0x0c, 0x30, 0x0a, 0, 0, 0x50],
        ]
        .concat();
        assert_eq!(&buf[0x190..0x1b8], block.as_slice());
        assert_eq!(&buf[buf.len() - 2..], &TRAILER);
    }

    #[test]
    fn shift_and_explicit_delay() {
        let ev = compile(&steps(&["text:A", "delay:100"])).unwrap();
        assert_eq!(
            ev,
            [
                Event::KeyDown(0xE1),
                Event::Delay(10),
                Event::KeyDown(0x04),
                Event::Delay(10),
                Event::KeyUp(0x04),
                Event::Delay(10),
                Event::KeyUp(0xE1),
                Event::Delay(100),
            ]
        );
    }

    #[test]
    fn combos_press_in_order_release_in_reverse() {
        let ev: Vec<_> = compile(&steps(&["key:cmd+shift+4"])).unwrap().into_iter().step_by(2).collect();
        assert_eq!(
            ev,
            [
                Event::KeyDown(0xE3),
                Event::KeyDown(0xE1),
                Event::KeyDown(0x21),
                Event::KeyUp(0x21),
                Event::KeyUp(0xE1),
                Event::KeyUp(0xE3)
            ]
        );
    }

    #[test]
    fn char_table_covers_ascii_printables() {
        for c in (0x20u8..0x7f).map(char::from) {
            assert!(char_code(c).is_some(), "{c:?}");
        }
        assert_eq!(char_code('!'), Some((0x1E, true)));
        assert_eq!(char_code('0'), Some((0x27, false)));
        assert_eq!(char_code('?'), Some((0x38, true)));
        assert_eq!(char_code('é'), None);
    }

    #[test]
    fn limits() {
        assert!(buffer(&[compile(&steps(&["text:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"])).unwrap()]).is_err());
        assert!(compile(&steps(&["delay:10"])).is_err());
        assert!("bogus".parse::<Step>().is_err());
    }

    #[test]
    fn buffer_round_trips() {
        let macros = [
            compile(&steps(&["text:hi"])).unwrap(),
            vec![],
            compile(&steps(&["key:cmd+c", "delay:50"])).unwrap(),
        ];
        let parsed = parse_buffer(&buffer(&macros).unwrap()).unwrap();
        assert_eq!(parsed, BTreeMap::from([(0, macros[0].clone()), (2, macros[2].clone())]));
    }

    #[test]
    fn cleared_area_read_from_keyboard_is_empty() {
        // 400 header bytes of FF, zero padding, the trailer, then leftover FF and zeros.
        let mut area = vec![0xFF; HEADER_LEN];
        area.resize(446, 0);
        area.extend_from_slice(&TRAILER);
        area.resize(1024, 0xFF);
        area.resize(48 * 64, 0);
        assert!(parse_buffer(&area).unwrap().is_empty());
    }

    #[test]
    fn bad_offsets_are_errors() {
        let mut area = vec![0xFF; HEADER_LEN];
        area[..4].copy_from_slice(&[0x10, 0, 0, 0]);
        assert!(parse_buffer(&area).is_err());
        area[..4].copy_from_slice(&[0x00, 0x10, 0, 0]);
        assert!(parse_buffer(&area).is_err());
    }

    #[test]
    fn decompile_round_trips_and_rejects_odd_timing() {
        for list in [
            vec!["text:Hello, World!\n"],
            vec!["key:ctrl+alt+delete", "text:x"],
            vec!["text:a", "delay:500", "text:b"],
        ] {
            let events = compile(&steps(&list)).unwrap();
            assert_eq!(compile(&decompile(&events).unwrap()).unwrap(), events, "{list:?}");
        }
        let odd = [Event::KeyDown(0x04), Event::Delay(3), Event::KeyUp(0x04), Event::Delay(10)];
        assert_eq!(decompile(&odd), None);
        assert_eq!(decompile(&[Event::KeyUp(0x04), Event::Delay(10)]), None);
    }
}
