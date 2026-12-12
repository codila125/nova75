//! Key remapping on the normal layer or the Fn layer.
//!
//! Sequence: `04 18` → `04 11` (normal) / `04 27` (Fn), byte 8 = `09` → 576-byte table in 9
//! packets (readback after the last) → `04 02` → `04 F0` (readback).
//!
//! The table holds 144 four-byte slots at `key_index * 4`; the last two bytes are `AA 55`.
//! **Each send replaces the whole layer**: keys not listed go back to their default.
//!
//! | Slot            | Meaning                                       |
//! |-----------------|-----------------------------------------------|
//! | `00 00 00 00`   | default                                       |
//! | `02 mods hid 00`| key, optionally with modifiers (HID bitmask)  |
//! | `03 usage 00 00`| consumer (media) key                          |
//! | `06 idx loops 00`| run stored macro `idx` `loops` times         |

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use bitflags::bitflags;

use crate::device::Device;
use crate::layout::{hid_code, hid_name};
use crate::packet::{TRAILER, command, op};
use crate::perkey::TABLE_LEN;
use crate::transport::Transport;
use crate::{Error, Result};

bitflags! {
    /// HID modifier bits, as used in remap slots.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Modifiers: u8 {
        /// Left Control.
        const LCTRL = 0x01;
        /// Left Shift.
        const LSHIFT = 0x02;
        /// Left Alt / Option.
        const LALT = 0x04;
        /// Left Win / Command.
        const LGUI = 0x08;
        /// Right Control.
        const RCTRL = 0x10;
        /// Right Shift.
        const RSHIFT = 0x20;
        /// Right Alt / Option.
        const RALT = 0x40;
        /// Right Win / Command.
        const RGUI = 0x80;
    }
}

/// Modifier names: canonical name first, then aliases.
const MODIFIER_NAMES: &[(Modifiers, &[&str])] = &[
    (Modifiers::LCTRL, &["ctrl", "lctrl"]),
    (Modifiers::LSHIFT, &["shift", "lshift"]),
    (Modifiers::LALT, &["alt", "lalt", "opt"]),
    (Modifiers::LGUI, &["cmd", "lwin", "win"]),
    (Modifiers::RCTRL, &["rctrl"]),
    (Modifiers::RSHIFT, &["rshift"]),
    (Modifiers::RALT, &["ralt"]),
    (Modifiers::RGUI, &["rcmd", "rwin"]),
];

impl Modifiers {
    /// Parse one modifier name (`ctrl`, `shift`, `alt`/`opt`, `cmd`/`win`, `rctrl`, …).
    #[must_use]
    pub fn from_alias(name: &str) -> Option<Self> {
        MODIFIER_NAMES
            .iter()
            .find(|(_, names)| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
            .map(|&(m, _)| m)
    }

    /// Every accepted modifier name, for help output.
    pub fn names() -> impl Iterator<Item = &'static str> {
        MODIFIER_NAMES.iter().flat_map(|(_, names)| names.iter().copied())
    }

    pub(crate) fn canonical_names(self) -> impl Iterator<Item = &'static str> {
        MODIFIER_NAMES.iter().filter(move |(m, _)| self.contains(*m)).map(|(_, names)| names[0])
    }
}

macro_rules! media {
    ($($variant:ident = $usage:literal, $name:literal;)*) => {
        /// A media (consumer-page) key.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Media {
            $(#[doc = concat!("`", $name, "`")] $variant,)*
        }

        impl Media {
            /// Every media key.
            pub const ALL: &[Self] = &[$(Self::$variant),*];

            /// Lowercase name, e.g. `"volup"`.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)* }
            }

            /// HID consumer usage code (low byte).
            #[must_use]
            pub const fn usage(self) -> u8 {
                match self { $(Self::$variant => $usage,)* }
            }

            /// The media key with consumer usage code `usage`.
            #[must_use]
            pub const fn from_usage(usage: u8) -> Option<Self> {
                match usage { $($usage => Some(Self::$variant),)* _ => None }
            }
        }
    };
}

media! {
    Play = 0xCD, "play";
    Stop = 0xB7, "stop";
    Prev = 0xB6, "prev";
    Next = 0xB5, "next";
    VolUp = 0xE9, "volup";
    VolDown = 0xEA, "voldown";
    Mute = 0xE2, "mute";
}

/// What a remapped key does. Parses from and displays as the CLI syntax:
/// `a`, `ctrl`, `cmd+shift+4`, `mute`, `macro:0`, `macro:2:5`, `default`.
///
/// ```
/// use nova75::Action;
/// let a: Action = "cmd+c".parse()?;
/// assert_eq!(a.slot(), [0x02, 0x08, 0x06, 0x00]);
/// assert_eq!(a.to_string(), "cmd+c");
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Action {
    /// The key's normal function.
    #[default]
    Default,
    /// A key press with modifiers held; `hid` is `None` for modifiers alone.
    Key {
        /// Modifiers held during the press.
        mods: Modifiers,
        /// HID usage code, or `None` for a bare modifier.
        hid: Option<u8>,
    },
    /// A media key.
    Media(Media),
    /// Run stored macro `index` (0–99), `loops` times (1–255).
    Macro {
        /// Macro number.
        index: u8,
        /// Repeat count.
        loops: u8,
    },
}

impl Action {
    /// The 4-byte table slot.
    #[must_use]
    pub fn slot(self) -> [u8; 4] {
        match self {
            Self::Default => [0; 4],
            Self::Key { mods, hid } => [0x02, mods.bits(), hid.unwrap_or(0), 0],
            Self::Media(m) => [0x03, m.usage(), 0, 0],
            Self::Macro { index, loops } => [0x06, index, loops, 0],
        }
    }

    /// Decode a 4-byte table slot; the inverse of [`slot`](Self::slot).
    ///
    /// # Errors
    /// An unknown slot type, media usage or modifier bit.
    pub fn from_slot(slot: [u8; 4]) -> Result<Self> {
        let bad = || Error::invalid(format!("unknown remap slot {slot:02x?}"));
        match slot {
            [0, ..] => Ok(Self::Default),
            [0x02, mods, hid, _] => Ok(Self::Key {
                mods: Modifiers::from_bits(mods).ok_or_else(bad)?,
                hid: (hid != 0).then_some(hid),
            }),
            [0x03, usage, ..] => Media::from_usage(usage).map(Self::Media).ok_or_else(bad),
            [0x06, index, loops, _] => Ok(Self::Macro { index, loops }),
            _ => Err(bad()),
        }
    }
}

impl FromStr for Action {
    type Err = Error;

    fn from_str(spec: &str) -> Result<Self> {
        let spec = spec.trim().to_ascii_lowercase();
        if matches!(spec.as_str(), "default" | "none") {
            return Ok(Self::Default);
        }
        if let Some(m) = Media::ALL.iter().find(|m| m.name() == spec) {
            return Ok(Self::Media(*m));
        }
        if let Some(rest) = spec.strip_prefix("macro:") {
            return parse_macro(rest);
        }
        let mut parts: Vec<&str> = spec.split('+').collect();
        let last = parts.pop().unwrap_or_default();
        let mut mods = Modifiers::empty();
        for p in parts {
            mods |=
                Modifiers::from_alias(p).ok_or_else(|| Error::invalid(format!("{p:?} is not a modifier")))?;
        }
        if let Some(m) = Modifiers::from_alias(last) {
            return Ok(Self::Key { mods: mods | m, hid: None });
        }
        let hid = parse_hid(last)?;
        Ok(Self::Key { mods, hid: Some(hid) })
    }
}

fn parse_macro(rest: &str) -> Result<Action> {
    let bad = || Error::invalid(format!("bad macro action \"macro:{rest}\"; use macro:N or macro:N:LOOPS"));
    let (index, loops) = match rest.split_once(':') {
        Some((i, l)) => (i.parse::<u8>().map_err(|_| bad())?, l.parse::<u8>().map_err(|_| bad())?),
        None => (rest.parse::<u8>().map_err(|_| bad())?, 1),
    };
    if index >= crate::macros::MAX_MACROS || loops == 0 {
        return Err(Error::invalid("macro index must be 0-99 and loops 1-255"));
    }
    Ok(Action::Macro { index, loops })
}

fn parse_hid(name: &str) -> Result<u8> {
    if let Some(hex) = name.strip_prefix("0x") {
        return u8::from_str_radix(hex, 16).map_err(|_| Error::invalid(format!("bad HID code {name:?}")));
    }
    hid_code(name).ok_or_else(|| Error::invalid(format!("unknown target key {name:?}; see `nova75 keys`")))
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Default => f.write_str("default"),
            Self::Media(m) => f.write_str(m.name()),
            Self::Macro { index, loops: 1 } => write!(f, "macro:{index}"),
            Self::Macro { index, loops } => write!(f, "macro:{index}:{loops}"),
            Self::Key { mods, hid } => {
                let mut parts: Vec<String> = mods.canonical_names().map(str::to_owned).collect();
                if let Some(code) = hid {
                    parts.push(hid_name(code).map_or_else(|| format!("0x{code:02x}"), str::to_owned));
                }
                f.write_str(&parts.join("+"))
            }
        }
    }
}

/// Which key layer to edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Keys pressed on their own.
    #[default]
    Normal,
    /// Keys pressed while holding Fn.
    Fn,
}

impl Layer {
    const fn opcode(self) -> u8 {
        match self {
            Self::Normal => op::REMAP,
            Self::Fn => op::REMAP_FN,
        }
    }
}

/// Build the 576-byte remap table from `{key_index: action}`.
///
/// # Errors
/// A key index outside the table.
pub fn table(remaps: &BTreeMap<u8, Action>) -> Result<[u8; TABLE_LEN]> {
    let mut buf = [0; TABLE_LEN];
    for (&idx, action) in remaps {
        let i = usize::from(idx);
        if i * 4 + 4 > TABLE_LEN - 2 {
            return Err(Error::invalid(format!("key index {idx} out of range")));
        }
        buf[i * 4..i * 4 + 4].copy_from_slice(&action.slot());
    }
    buf[TABLE_LEN - 2..].copy_from_slice(&TRAILER);
    Ok(buf)
}

/// Parse a remap table back into `{key_index: action}`, leaving out keys with their default action.
///
/// # Errors
/// Fewer than 576 bytes, or a slot [`Action::from_slot`] can't decode.
pub fn parse_table(data: &[u8]) -> Result<BTreeMap<u8, Action>> {
    let data = data.get(..TABLE_LEN - 2).ok_or_else(|| Error::invalid("remap table is too short"))?;
    let (slots, _) = data.as_chunks::<4>();
    let mut remaps = BTreeMap::new();
    for (index, slot) in (0..=u8::MAX).zip(slots) {
        let action = Action::from_slot(*slot)?;
        if action != Action::Default {
            remaps.insert(index, action);
        }
    }
    Ok(remaps)
}

/// The normal layer's remaps. The firmware has no read command for the Fn layer.
pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<BTreeMap<u8, Action>> {
    parse_table(&dev.read(op::READ_REMAP, 9)?)
}

pub(crate) fn send<T: Transport>(
    dev: &mut Device<T>,
    layer: Layer,
    remaps: &BTreeMap<u8, Action>,
) -> Result<()> {
    let table = table(remaps)?;
    dev.begin()?;
    dev.command(&command(layer.opcode(), 0, 0x09))?;
    dev.send_chunks(&table, true, dev.delay())?;
    dev.apply()?;
    dev.finalize(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::find;

    #[test]
    fn end_to_x_matches_verified_bytes() {
        let end = find("end").unwrap().key_index;
        let t = table(&BTreeMap::from([(end, "x".parse().unwrap())])).unwrap();
        assert_eq!(&t[120 * 4..121 * 4], &[0x02, 0x00, 0x1b, 0x00]);
        assert_eq!(t.iter().filter(|&&b| b != 0).count(), 4);
    }

    #[test]
    fn action_slots() {
        let cases = [
            ("a", [0x02, 0x00, 0x04, 0x00]),
            ("lctrl", [0x02, 0x01, 0x00, 0x00]),
            ("rshift", [0x02, 0x20, 0x00, 0x00]),
            ("ctrl+c", [0x02, 0x01, 0x06, 0x00]),
            ("cmd+shift+4", [0x02, 0x0a, 0x21, 0x00]),
            ("f13", [0x02, 0x00, 0x68, 0x00]),
            ("mute", [0x03, 0xe2, 0x00, 0x00]),
            ("macro:0", [0x06, 0x00, 0x01, 0x00]),
            ("macro:2:5", [0x06, 0x02, 0x05, 0x00]),
            ("default", [0x00; 4]),
        ];
        for (spec, slot) in cases {
            assert_eq!(spec.parse::<Action>().unwrap().slot(), slot, "{spec}");
        }
    }

    #[test]
    fn display_round_trips() {
        for spec in ["a", "ctrl", "cmd+c", "ctrl+shift+t", "f13", "mute", "macro:3", "macro:1:4", "default"] {
            let a: Action = spec.parse().unwrap();
            assert_eq!(a.to_string().parse::<Action>().unwrap(), a, "{spec}");
        }
    }

    #[test]
    fn rejects_bad_actions() {
        for spec in ["hyper+a", "nokey", "macro:100", "macro:1:0", "macro:x"] {
            assert!(spec.parse::<Action>().is_err(), "{spec}");
        }
    }

    #[test]
    fn table_round_trips() {
        let remaps: BTreeMap<u8, Action> =
            [(3, "cmd+shift+4"), (30, "lctrl"), (60, "mute"), (120, "macro:2:5")]
                .into_iter()
                .map(|(i, s)| (i, s.parse().unwrap()))
                .collect();
        assert_eq!(parse_table(&table(&remaps).unwrap()).unwrap(), remaps);
    }

    #[test]
    fn reset_table_reads_back_empty() {
        assert!(parse_table(&table(&BTreeMap::new()).unwrap()).unwrap().is_empty());
        assert!(Action::from_slot([0x09, 0, 0, 0]).is_err());
        assert!(Action::from_slot([0x03, 0x01, 0, 0]).is_err());
    }
}
