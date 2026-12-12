//! Colours and the 0–5 level scale used for brightness and speed.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// A 24-bit RGB colour. Parses from and displays as `RRGGBB` hex (a leading `#` is accepted).
///
/// ```
/// use nova75::Rgb;
/// let c: Rgb = "#00aaff".parse()?;
/// assert_eq!(c, Rgb::new(0x00, 0xaa, 0xff));
/// assert_eq!(c.to_string(), "00aaff");
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "[u8; 3]", into = "[u8; 3]")]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// Off.
    pub const BLACK: Self = Self::new(0, 0, 0);
    /// Full white.
    pub const WHITE: Self = Self::new(255, 255, 255);

    /// A colour from its components.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Multiply every channel by `factor` (clamped to 0.0–1.0), truncating like integer conversion.
    #[must_use]
    pub fn scale(self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 1.0);
        self.map(|c| f32::from(c) * f)
    }

    /// Linear blend from `self` (t = 0) to `other` (t = 1); `t` is clamped.
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let ch = |a: u8, b: u8| f32::from(a) + (f32::from(b) - f32::from(a)) * t;
        Self::new(to_u8(ch(self.r, other.r)), to_u8(ch(self.g, other.g)), to_u8(ch(self.b, other.b)))
    }

    /// Colour from hue/saturation/value, each 0.0–1.0 (hue wraps).
    #[must_use]
    #[allow(clippy::many_single_char_names)] // h, s, v, p, q, t: the textbook HSV algorithm
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        let h = h.rem_euclid(1.0) * 6.0;
        let sector = h.floor();
        let f = h - sector;
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        // `sector` is in 0.0..6.0, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (r, g, b) = match sector as u8 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        Self::new(to_u8(r * 255.0), to_u8(g * 255.0), to_u8(b * 255.0))
    }

    fn map(self, f: impl Fn(u8) -> f32) -> Self {
        Self::new(to_u8(f(self.r)), to_u8(f(self.g)), to_u8(f(self.b)))
    }
}

/// Saturating float-to-byte conversion that truncates toward zero.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn to_u8(v: f32) -> u8 {
    v as u8 // `as` saturates at 0 and 255 and truncates the fraction, which is what we want
}

impl From<[u8; 3]> for Rgb {
    fn from([r, g, b]: [u8; 3]) -> Self {
        Self::new(r, g, b)
    }
}

impl From<Rgb> for [u8; 3] {
    fn from(c: Rgb) -> Self {
        [c.r, c.g, c.b]
    }
}

impl FromStr for Rgb {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        let bad = || Error::invalid(format!("bad colour {s:?}; use RRGGBB hex, e.g. ff8800"));
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(bad());
        }
        let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
        Ok(Self::new(ch(0)?, ch(2)?, ch(4)?))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Brightness or speed level, 0–5. The driver offers 6, but on the NOVA75 it looks the same as 5.
///
/// ```
/// use nova75::Level;
/// assert_eq!(Level::try_from(3)?.get(), 3);
/// assert!(Level::try_from(6).is_err());
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Level(u8);

impl Level {
    /// Off / slowest.
    pub const MIN: Self = Self(0);
    /// Brightest / fastest.
    pub const MAX: Self = Self(5);
    /// The factory speed for effects.
    pub const DEFAULT_SPEED: Self = Self(3);

    /// The raw value, 0–5.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Level {
    type Error = Error;

    fn try_from(v: u8) -> Result<Self> {
        if v <= Self::MAX.0 {
            Ok(Self(v))
        } else {
            Err(Error::invalid(format!("level must be 0-{}, got {v}", Self::MAX.0)))
        }
    }
}

impl From<Level> for u8 {
    fn from(l: Level) -> Self {
        l.0
    }
}

impl FromStr for Level {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        s.parse::<u8>().map_err(|_| Error::invalid(format!("level must be 0-5, got {s:?}")))?.try_into()
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_parse_and_display() {
        assert_eq!("ff8800".parse::<Rgb>().unwrap(), Rgb::new(255, 136, 0));
        assert!("ff88".parse::<Rgb>().is_err());
        assert!("gg0000".parse::<Rgb>().is_err());
        assert!("ééé".parse::<Rgb>().is_err());
        assert_eq!(Rgb::new(1, 2, 255).to_string(), "0102ff");
    }

    #[test]
    fn hsv_matches_colorsys() {
        // Values produced by Python's colorsys + int() truncation, which the animations were tuned with.
        assert_eq!(Rgb::from_hsv(0.0, 1.0, 1.0), Rgb::new(255, 0, 0));
        assert_eq!(Rgb::from_hsv(1.0 / 3.0, 1.0, 1.0), Rgb::new(0, 255, 0));
        assert_eq!(Rgb::from_hsv(0.53, 0.85, 0.7), Rgb::new(26, 151, 178));
        assert_eq!(Rgb::from_hsv(-0.25, 1.0, 1.0), Rgb::new(127, 0, 255));
    }

    #[test]
    fn lerp_and_scale() {
        assert_eq!(Rgb::BLACK.lerp(Rgb::WHITE, 0.5), Rgb::new(127, 127, 127));
        assert_eq!(Rgb::WHITE.scale(2.0), Rgb::WHITE);
        assert_eq!(Rgb::new(100, 50, 3).scale(0.5), Rgb::new(50, 25, 1));
    }

    #[test]
    fn serde_as_array() {
        assert_eq!(serde_json::to_string(&Rgb::new(1, 2, 3)).unwrap(), "[1,2,3]");
        assert!(serde_json::from_str::<Level>("6").is_err());
    }
}
