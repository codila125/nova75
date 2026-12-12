//! Built-in backlight effects.
//!
//! Sequence: `04 18` begin → `04 13` (byte 8 = `01`) → data (no readback) → `04 02` apply →
//! `04 F0` (no readback). Data packet:
//!
//! ```text
//! 0 effect | 1-3 R G B | 8 rainbow | 9 brightness | 10 speed | 11 direction | 14-15 AA 55
//! ```

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::device::Device;
use crate::packet::{Packet, TRAILER, command, op};
use crate::transport::Transport;
use crate::{Error, Level, Result, Rgb};

macro_rules! effects {
    ($($variant:ident = $id:literal, $name:literal, $doc:literal;)*) => {
        /// A built-in lighting effect. Names parse case-insensitively; ids are the firmware's.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        #[repr(u8)]
        pub enum Effect {
            $(#[doc = $doc] $variant = $id,)*
        }

        impl Effect {
            /// Every effect, in firmware order.
            pub const ALL: &[Self] = &[$(Self::$variant),*];

            /// Lowercase name, e.g. `"ripples"`.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)* }
            }
        }
    };
}

effects! {
    Off = 0, "off", "Backlight off.";
    Static = 1, "static", "Solid colour.";
    SingleOn = 2, "singleon", "Keys light up when pressed.";
    SingleOff = 3, "singleoff", "Keys go dark when pressed.";
    Glittering = 4, "glittering", "Random sparkles.";
    Fluttering = 5, "fluttering", "Fluttering lights.";
    Colourful = 6, "colourful", "Static multicolour.";
    Breath = 7, "breath", "Breathing.";
    Spectrum = 8, "spectrum", "Cycles through the spectrum.";
    Outward = 9, "outward", "Waves outward from the centre.";
    Scrolling = 10, "scrolling", "Scrolling bands.";
    Rolling = 11, "rolling", "Rolling wave (factory default).";
    Rotating = 12, "rotating", "Rotating colours.";
    Explode = 13, "explode", "Bursts from pressed keys.";
    Launch = 14, "launch", "Launches up from pressed keys.";
    Ripples = 15, "ripples", "Ripples spread from pressed keys.";
    Flowing = 16, "flowing", "Flowing colours.";
    Pulsating = 17, "pulsating", "Pulsing.";
    Tilt = 18, "tilt", "Tilted wave.";
    Shuttle = 19, "shuttle", "Back-and-forth shuttle.";
}

impl Effect {
    /// The effect with firmware id `id`.
    #[must_use]
    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.iter().copied().find(|e| e.id() == id)
    }

    /// The firmware's effect id.
    #[must_use]
    pub const fn id(self) -> u8 {
        self as u8
    }
}

impl FromStr for Effect {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|e| e.name().eq_ignore_ascii_case(s) || s.parse::<u8>().is_ok_and(|n| n == e.id()))
            .ok_or_else(|| {
                let names: Vec<_> = Self::ALL.iter().map(|e| e.name()).collect();
                Error::invalid(format!("unknown effect {s:?}; one of {}", names.join(", ")))
            })
    }
}

impl fmt::Display for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Animation direction for moving effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Direction {
    /// The effect's default direction.
    #[default]
    Forward,
    /// The opposite direction.
    Reverse,
}

impl TryFrom<u8> for Direction {
    type Error = Error;

    fn try_from(v: u8) -> Result<Self> {
        match v {
            0 => Ok(Self::Forward),
            1 => Ok(Self::Reverse),
            _ => Err(Error::invalid(format!("direction must be 0 or 1, got {v}"))),
        }
    }
}

impl From<Direction> for u8 {
    fn from(d: Direction) -> Self {
        match d {
            Direction::Forward => 0,
            Direction::Reverse => 1,
        }
    }
}

/// A complete effect setting. [`Default`] is the factory look: rainbow Rolling, brightness 5, speed 3.
///
/// ```
/// use nova75::{Effect, EffectConfig, Rgb};
/// let cfg = EffectConfig { effect: Effect::Ripples, color: Rgb::new(0, 170, 255), ..Default::default() };
/// assert_eq!(&cfg.packet()[..4], &[15, 0, 170, 255]);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectConfig {
    /// Which effect.
    #[serde(rename = "mode")]
    pub effect: Effect,
    /// Colour, unless `rainbow` is set.
    pub color: Rgb,
    /// Multicolour instead of `color`.
    pub rainbow: bool,
    /// Brightness 0–5.
    pub brightness: Level,
    /// Speed 0–5.
    pub speed: Level,
    /// Direction for moving effects.
    pub direction: Direction,
}

impl Default for EffectConfig {
    fn default() -> Self {
        Self {
            effect: Effect::Rolling,
            color: Rgb::WHITE,
            rainbow: true,
            brightness: Level::MAX,
            speed: Level::DEFAULT_SPEED,
            direction: Direction::Forward,
        }
    }
}

impl EffectConfig {
    /// The 64-byte data packet. Parameters are zero for [`Effect::Off`].
    #[must_use]
    pub fn packet(&self) -> Packet {
        let mut p = [0; 64];
        p[0] = self.effect.id();
        if self.effect != Effect::Off {
            p[1..4].copy_from_slice(&<[u8; 3]>::from(self.color));
            p[8] = u8::from(self.rainbow);
            p[9] = self.brightness.get();
            p[10] = self.speed.get();
            p[11] = self.direction.into();
        }
        p[14..16].copy_from_slice(&TRAILER);
        p
    }

    /// Parse an effect packet. For [`Effect::Off`] the other fields come back as stored (zeros).
    ///
    /// # Errors
    /// Fewer than 12 bytes, an unknown effect id (including per-key mode `0x80`), or an
    /// out-of-range level or direction.
    pub fn from_packet(p: &[u8]) -> Result<Self> {
        let p = p.get(..12).ok_or_else(|| Error::invalid("effect packet is too short"))?;
        Ok(Self {
            effect: Effect::from_id(p[0])
                .ok_or_else(|| Error::invalid(format!("unknown effect id {:#04x}", p[0])))?,
            color: Rgb::new(p[1], p[2], p[3]),
            rainbow: p[8] != 0,
            brightness: Level::try_from(p[9])?,
            speed: Level::try_from(p[10])?,
            direction: Direction::try_from(p[11])?,
        })
    }
}

/// Effect id that switches to per-key colours.
pub(crate) const USER_LIGHT: u8 = 0x80;

/// Data packet for per-key "user light" mode (effect `0x80`) at a brightness.
pub(crate) fn user_light_packet(brightness: Level) -> Packet {
    let mut p = [0; 64];
    p[0] = USER_LIGHT;
    p[9] = brightness.get();
    p[14..16].copy_from_slice(&TRAILER);
    p
}

/// The stored effect packet.
pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<Vec<u8>> {
    dev.read(op::READ_LIGHT, 1)
}

pub(crate) fn send<T: Transport>(dev: &mut Device<T>, data: &Packet) -> Result<()> {
    dev.begin()?;
    dev.command(&command(op::LIGHT, 0, 0x01))?;
    dev.send(data, dev.delay())?;
    dev.apply()?;
    dev.finalize(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(head: &[u8]) -> Packet {
        let mut p = [0; 64];
        p[..head.len()].copy_from_slice(head);
        p
    }

    #[test]
    fn static_white_matches_verified_bytes() {
        let cfg = EffectConfig { effect: Effect::Static, rainbow: false, ..Default::default() };
        assert_eq!(cfg.packet(), pad(&[1, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 5, 3, 0, 0, 0, 0xaa, 0x55]));
    }

    #[test]
    fn off_zeroes_parameters() {
        let cfg = EffectConfig { effect: Effect::Off, ..Default::default() };
        assert_eq!(cfg.packet(), pad(&[0; 14].iter().copied().chain([0xaa, 0x55]).collect::<Vec<_>>()));
    }

    #[test]
    fn names_ids_and_serde_agree() {
        assert_eq!(Effect::ALL.len(), 20);
        for (i, e) in Effect::ALL.iter().enumerate() {
            assert_eq!(usize::from(e.id()), i);
            assert_eq!(e.name().parse::<Effect>().unwrap(), *e);
            assert_eq!(serde_json::to_string(e).unwrap(), format!("\"{}\"", e.name()));
        }
        assert_eq!("15".parse::<Effect>().unwrap(), Effect::Ripples);
        assert!("sparkle".parse::<Effect>().is_err());
    }

    #[test]
    fn user_light_mode() {
        assert_eq!(
            user_light_packet(Level::MAX),
            pad(&[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0xaa, 0x55])
        );
    }

    #[test]
    fn every_effect_round_trips_through_its_packet() {
        for &effect in Effect::ALL.iter().filter(|&&e| e != Effect::Off) {
            let cfg = EffectConfig {
                effect,
                color: Rgb::new(1, 2, 3),
                rainbow: false,
                brightness: Level::try_from(2).unwrap(),
                speed: Level::MAX,
                direction: Direction::Reverse,
            };
            assert_eq!(EffectConfig::from_packet(&cfg.packet()).unwrap(), cfg);
        }
    }

    #[test]
    fn parses_packet_read_from_keyboard() {
        let read = [0x0b, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0x01, 0x05, 0x03, 0x00, 0, 0, 0xaa, 0x55];
        let cfg = EffectConfig::from_packet(&read).unwrap();
        assert_eq!(cfg.packet()[..16], read);
        assert_eq!((cfg.effect, cfg.rainbow), (Effect::Rolling, true));
        assert!(EffectConfig::from_packet(&user_light_packet(Level::MAX)).is_err());
    }
}
