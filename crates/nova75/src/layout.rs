//! The NOVA75's 80 keys, from the official driver's `rgb-keyboard.xml`.
//!
//! Keys have friendly lowercase names (`esc`, `f1`, `1`, `q`, `capslock`, `lshift`, `up`, …);
//! see [`keys`] or `nova75 keys` for the full list.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::{Error, Result};

/// One physical key.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// Friendly name used throughout the API, e.g. `"capslock"`.
    pub name: String,
    /// Label from the vendor layout file, e.g. `"Caps Lock"`.
    pub label: String,
    /// USB HID usage code the key sends by default.
    pub hid: u8,
    /// Position in remap tables (slot = `key_index * 4`).
    pub key_index: u8,
    /// Position in lighting tables and live frames. Equal to `key_index` on the NOVA75.
    pub light_index: u8,
    /// Row on the board, 0 = top.
    pub row: u8,
    /// Column within the row.
    pub col: u8,
    /// Horizontal position, normalised 0.0 (left) – 1.0 (right).
    pub x: f32,
    /// Vertical position, normalised 0.0 (top) – 1.0 (bottom).
    pub y: f32,
}

#[derive(Deserialize)]
struct RawLayout {
    keys: Vec<RawKey>,
}

#[derive(Deserialize)]
struct RawKey {
    name: String,
    hid: u8,
    key_index: u8,
    light_index: u8,
    row: u8,
    col: u8,
    x: f32,
    y: f32,
}

const LAYOUT_JSON: &str = include_str!("../data/layout.json");

/// All 80 keys in layout order (row by row).
///
/// # Panics
///
/// Never in practice: the layout is compiled in and checked by the test suite.
pub fn keys() -> &'static [Key] {
    static KEYS: OnceLock<Vec<Key>> = OnceLock::new();
    KEYS.get_or_init(|| {
        // The file is compiled in and checked by the `layout_is_complete` test.
        #[allow(clippy::expect_used)]
        let raw: RawLayout = serde_json::from_str(LAYOUT_JSON).expect("embedded layout.json is valid");
        raw.keys
            .into_iter()
            .map(|k| Key {
                name: friendly_name(&k.name),
                label: k.name,
                hid: k.hid,
                key_index: k.key_index,
                light_index: k.light_index,
                row: k.row,
                col: k.col,
                x: k.x,
                y: k.y,
            })
            .collect()
    })
}

/// Look up a key by friendly name (case-insensitive).
#[must_use]
pub fn find(name: &str) -> Option<&'static Key> {
    keys().iter().find(|k| k.name.eq_ignore_ascii_case(name))
}

/// Look up a key by its light/key index.
#[must_use]
pub fn by_index(index: u8) -> Option<&'static Key> {
    keys().iter().find(|k| k.light_index == index)
}

/// Anything that identifies a key: a name (`"w"`), an index (`39u8`) or a [`Key`].
pub trait KeyRef {
    /// Resolve to the layout entry.
    ///
    /// # Errors
    /// [`Error::Invalid`] if no such key exists.
    fn resolve(&self) -> Result<&'static Key>;
}

impl KeyRef for str {
    fn resolve(&self) -> Result<&'static Key> {
        find(self).ok_or_else(|| Error::invalid(format!("unknown key {self:?}; see `nova75 keys`")))
    }
}

impl KeyRef for &str {
    fn resolve(&self) -> Result<&'static Key> {
        (**self).resolve()
    }
}

impl KeyRef for String {
    fn resolve(&self) -> Result<&'static Key> {
        self.as_str().resolve()
    }
}

impl KeyRef for u8 {
    fn resolve(&self) -> Result<&'static Key> {
        by_index(*self).ok_or_else(|| Error::invalid(format!("no key with index {self}")))
    }
}

impl KeyRef for &Key {
    fn resolve(&self) -> Result<&'static Key> {
        self.light_index.resolve()
    }
}

/// Extra HID targets that aren't on the board but can be produced by a remap or macro.
pub(crate) const EXTRA_HID: &[(&str, u8)] = &[
    ("insert", 0x49),
    ("home", 0x4A),
    ("printscreen", 0x46),
    ("scrolllock", 0x47),
    ("pause", 0x48),
    ("menu", 0x65),
    ("ralt", 0xE6),
    ("rwin", 0xE7),
    ("f13", 0x68),
    ("f14", 0x69),
    ("f15", 0x6A),
    ("f16", 0x6B),
    ("f17", 0x6C),
    ("f18", 0x6D),
    ("f19", 0x6E),
    ("f20", 0x6F),
    ("f21", 0x70),
    ("f22", 0x71),
    ("f23", 0x72),
    ("f24", 0x73),
];

/// HID code for a key name: a key on the board or one of [`EXTRA_HID`].
pub(crate) fn hid_code(name: &str) -> Option<u8> {
    find(name)
        .map(|k| k.hid)
        .or_else(|| EXTRA_HID.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, code)| code))
}

/// Name for a HID code (inverse of [`hid_code`]).
pub(crate) fn hid_name(code: u8) -> Option<&'static str> {
    keys()
        .iter()
        .find(|k| k.hid == code)
        .map(|k| k.name.as_str())
        .or_else(|| EXTRA_HID.iter().find(|&&(_, c)| c == code).map(|&(n, _)| n))
}

/// Names of the extra targets, for help output.
pub fn extra_targets() -> impl Iterator<Item = &'static str> {
    EXTRA_HID.iter().map(|&(n, _)| n)
}

fn friendly_name(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let special = match lower.as_str() {
        "~`" => "grave",
        "_-" => "minus",
        "+=" => "equal",
        "{[" => "lbracket",
        "}]" | "}}" => "rbracket",
        "|\\" => "backslash",
        ":;" => "semicolon",
        "\"'" => "quote",
        ",<" => "comma",
        ".>" => "dot",
        "/?" => "slash",
        "shift_l" => "lshift",
        "shift_r" => "rshift",
        "ctrl_l" => "lctrl",
        "ctrl_r" => "rctrl",
        "win_l" => "lwin",
        "alt_l" => "lalt",
        "↑" => "up",
        "↓" => "down",
        "←" => "left",
        "→" => "right",
        "del" => "delete",
        "page up" => "pageup",
        "page down" => "pagedown",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_owned();
    }
    // "!1" -> "1" (shifted symbol + digit), but not "f1".
    let mut chars = lower.chars();
    if let (Some(a), Some(d), None) = (chars.next(), chars.next(), chars.next())
        && !a.is_ascii_alphanumeric()
        && d.is_ascii_digit()
    {
        return d.to_string();
    }
    lower.replace(' ', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_complete() {
        let ks = keys();
        assert_eq!(ks.len(), 80);
        let mut names: Vec<_> = ks.iter().map(|k| k.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 80, "friendly names must be unique");
        assert!(ks.iter().all(|k| k.key_index == k.light_index));
        assert!(ks.iter().all(|k| (0.0..=1.0).contains(&k.x) && (0.0..=1.0).contains(&k.y)));
    }

    #[test]
    fn names() {
        for n in ["esc", "f1", "f12", "1", "0", "grave", "capslock", "lshift", "up", "delete", "pageup"] {
            assert!(find(n).is_some(), "{n}");
        }
        assert_eq!(find("W").unwrap().light_index, 39);
        assert_eq!(find("esc").unwrap().light_index, 1);
        assert_eq!(find("end").unwrap().key_index, 120);
        assert_eq!(hid_code("f13"), Some(0x68));
        assert_eq!(hid_name(0x1B), Some("x"));
        assert!("nokey".resolve().is_err());
        assert_eq!(39u8.resolve().unwrap().name, "w");
    }
}
