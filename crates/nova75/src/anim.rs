//! Animated lighting presets, rendered on the host and streamed with live lighting.
//!
//! ```
//! use nova75::anim::{Animation, Preset};
//! use nova75::Rgb;
//!
//! let mut ocean = Preset::Ocean.build(Rgb::WHITE, 1.0);
//! let frame = ocean.frame(0.5);
//! assert_eq!(frame.len(), 80);
//! ```

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::fmt;
use std::str::FromStr;

use crate::layout::{Key, keys};
use crate::live::Frame;
use crate::{Error, Result, Rgb};

/// Something that produces a frame for a point in time (seconds since it started).
pub trait Animation {
    /// The colours at time `t`.
    fn frame(&mut self, t: f32) -> Frame;
}

macro_rules! presets {
    ($($variant:ident, $name:literal, $doc:literal;)*) => {
        /// The built-in animations.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Preset {
            $(#[doc = $doc] $variant,)*
        }

        impl Preset {
            /// Every preset, in showcase order.
            pub const ALL: &[Self] = &[$(Self::$variant),*];

            /// Lowercase name.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)* }
            }
        }
    };
}

presets! {
    Wave, "wave", "Rainbow flowing left to right.";
    Aurora, "aurora", "Slow green, teal and violet curtains.";
    Fire, "fire", "Flames rising from the bottom row.";
    Matrix, "matrix", "Green code rain falling down the columns.";
    Breathe, "breathe", "The chosen colour fading in and out.";
    Twinkle, "twinkle", "Stars in the chosen colour on a deep blue sky.";
    Ocean, "ocean", "Blue and cyan swells.";
}

impl Preset {
    /// Create the animation. `color` is used by breathe and twinkle; `speed` is a multiplier.
    #[must_use]
    pub fn build(self, color: Rgb, speed: f32) -> Box<dyn Animation + Send> {
        match self {
            Self::Wave => Box::new(PerKey { speed, f: wave }),
            Self::Aurora => Box::new(PerKey { speed, f: aurora }),
            Self::Ocean => Box::new(PerKey { speed, f: ocean }),
            Self::Breathe => Box::new(Breathe { color, speed }),
            Self::Fire => Box::new(Fire { heat: BTreeMap::new() }),
            Self::Matrix => Box::new(Matrix { speed, drops: BTreeMap::new() }),
            Self::Twinkle => Box::new(Twinkle { color, speed, stars: BTreeMap::new() }),
        }
    }
}

impl FromStr for Preset {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::ALL.iter().copied().find(|p| p.name().eq_ignore_ascii_case(s)).ok_or_else(|| {
            let names: Vec<_> = Self::ALL.iter().map(|p| p.name()).collect();
            Error::invalid(format!("unknown preset {s:?}; one of {}", names.join(", ")))
        })
    }
}

impl fmt::Display for Preset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Scale every colour in a frame by `brightness` (0.0–1.0).
#[must_use]
pub fn dim(frame: Frame, brightness: f32) -> Frame {
    frame.into_iter().map(|(i, c)| (i, c.scale(brightness))).collect()
}

/// A stateless animation where each key's colour depends only on its position and the time.
struct PerKey {
    speed: f32,
    f: fn(&Key, f32) -> Rgb,
}

impl Animation for PerKey {
    fn frame(&mut self, t: f32) -> Frame {
        keys().iter().map(|k| (k.light_index, (self.f)(k, t * self.speed))).collect()
    }
}

fn wave(k: &Key, t: f32) -> Rgb {
    Rgb::from_hsv(k.x * 0.8 - t * 0.25, 1.0, 1.0)
}

#[allow(clippy::many_single_char_names)] // x, y, t, n, v: standard wave-maths notation
fn aurora(k: &Key, t: f32) -> Rgb {
    let (x, y) = (k.x, k.y);
    let n =
        ((x * 5.0 + t * 0.7).sin() + (x * 9.0 - t * 0.45 + y * 2.0).sin() + (y * 4.0 + t * 0.3).sin()) / 3.0;
    let hue = 0.35 + 0.22 * (n + 1.0) / 2.0;
    let v = 0.25 + 0.75 * f32::midpoint((x * 3.0 - t * 0.5 + y * 3.0).sin(), 1.0).powf(1.5);
    Rgb::from_hsv(hue, 0.9, v)
}

#[allow(clippy::many_single_char_names)] // x, y, t, n, v: standard wave-maths notation
fn ocean(k: &Key, t: f32) -> Rgb {
    let (x, y) = (k.x, k.y);
    let n = f32::midpoint((x * 6.0 - t * 1.1 + y * 2.5).sin(), (x * 2.5 + t * 0.6 - y * 4.0).sin());
    Rgb::from_hsv(0.53 + 0.07 * n, 0.85 - 0.25 * n.max(0.0), 0.35 + 0.6 * (n + 1.0) / 2.0)
}

struct Breathe {
    color: Rgb,
    speed: f32,
}

impl Animation for Breathe {
    fn frame(&mut self, t: f32) -> Frame {
        let v = f32::midpoint((t * self.speed * 1.6).sin(), 1.0);
        let c = Rgb::BLACK.lerp(self.color, 0.08 + 0.92 * v * v);
        keys().iter().map(|k| (k.light_index, c)).collect()
    }
}

struct Fire {
    heat: BTreeMap<u8, f32>,
}

impl Animation for Fire {
    fn frame(&mut self, _t: f32) -> Frame {
        const EMBER: Rgb = Rgb::new(180, 20, 0);
        const FLAME: Rgb = Rgb::new(255, 170, 20);
        keys()
            .iter()
            .map(|k| {
                let base = k.y.powf(1.6) * 1.1; // hotter near the bottom
                let flicker = fastrand::f32() * 0.45;
                let h = self.heat.entry(k.light_index).or_default();
                *h = *h * 0.55 + base * (0.6 + flicker) * 0.45;
                let c = if *h < 0.55 {
                    Rgb::BLACK.lerp(EMBER, *h * 1.8)
                } else {
                    EMBER.lerp(FLAME, (*h - 0.55) * 2.5)
                };
                (k.light_index, c)
            })
            .collect()
    }
}

struct Matrix {
    speed: f32,
    drops: BTreeMap<i32, f32>,
}

impl Matrix {
    #[allow(clippy::cast_possible_truncation)] // x is 0.0–1.0, so the column is 0–14
    fn column(k: &Key) -> i32 {
        (k.x * 14.0).round_ties_even() as i32
    }
}

impl Animation for Matrix {
    fn frame(&mut self, _t: f32) -> Frame {
        for k in keys() {
            let drop = self.drops.entry(Self::column(k)).or_insert(f32::INFINITY);
            if *drop > 1.6 {
                *drop = -fastrand::f32() * 1.5;
            }
        }
        for drop in self.drops.values_mut() {
            *drop += 0.06 * self.speed;
        }
        keys()
            .iter()
            .map(|k| {
                let d = self.drops[&Self::column(k)] - k.y;
                let c = if (0.0..0.05).contains(&d) {
                    Rgb::new(180, 255, 180) // bright head
                } else if (0.0..0.7).contains(&d) {
                    Rgb::new(0, 200, 40).lerp(Rgb::new(0, 10, 0), d / 0.7)
                } else {
                    Rgb::new(0, 6, 0)
                };
                (k.light_index, c)
            })
            .collect()
    }
}

struct Twinkle {
    color: Rgb,
    speed: f32,
    stars: BTreeMap<u8, f32>,
}

impl Animation for Twinkle {
    fn frame(&mut self, _t: f32) -> Frame {
        const SKY: Rgb = Rgb::new(2, 4, 22);
        if fastrand::f32() < 0.35 * self.speed
            && let Some(k) = fastrand::choice(keys())
        {
            self.stars.insert(k.light_index, 1.0);
        }
        let fade = 0.08 * self.speed;
        keys()
            .iter()
            .map(|k| {
                let s = self.stars.entry(k.light_index).or_default();
                let c = SKY.lerp(self.color, *s);
                *s = if *s > fade { *s - fade } else { 0.0 };
                (k.light_index, c)
            })
            .collect()
    }
}

/// One full turn of a sine wave per `period` seconds, as 0.0–1.0. Handy for custom animations.
#[must_use]
pub fn pulse(t: f32, period: f32) -> f32 {
    f32::midpoint((t / period * TAU).sin(), 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_covers_every_key() {
        for p in Preset::ALL {
            let mut a = p.build(Rgb::new(102, 204, 255), 1.0);
            for step in 0..20u8 {
                let f = a.frame(f32::from(step) * 0.1);
                assert_eq!(f.len(), 80, "{p}");
            }
            assert_eq!(p.name().parse::<Preset>().unwrap(), *p);
        }
    }

    #[test]
    fn dim_scales() {
        let f = Frame::from([(1, Rgb::new(200, 100, 50))]);
        assert_eq!(dim(f, 0.5)[&1], Rgb::new(100, 50, 25));
    }
}
