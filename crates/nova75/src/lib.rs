//! Open-source control for the **AULA NOVA75** keyboard (USB `0C45:800A`, Sonix SN32F290).
//!
//! Everything the official Windows driver does over the cable, plus live lighting:
//!
//! | Feature | API |
//! |---|---|
//! | Built-in effects | [`Nova75::set_effect`] |
//! | Per-key colours | [`Nova75::set_key_colors`] |
//! | Key remapping (normal and Fn layers) | [`Nova75::remap`] |
//! | Macros | [`Nova75::set_macros`] |
//! | Sleep, debounce, key blocking | [`Nova75::set_settings`] |
//! | Screen clock | [`Nova75::sync_clock`] |
//! | Screen image / GIF | [`Nova75::upload`] |
//! | Live per-key frames | [`Nova75::live_frame`], [`anim`] |
//! | Read back stored settings | [`Nova75::read_info`], [`Nova75::read_settings`], [`Nova75::read_lighting`], [`Nova75::read_key_colors`], [`Nova75::read_remap`], [`Nova75::read_macros`] |
//!
//! ```no_run
//! use nova75::{Effect, EffectConfig, Level, Nova75, Rgb};
//!
//! let mut kb = Nova75::open()?;
//! kb.set_effect(&EffectConfig { effect: Effect::Ripples, color: Rgb::new(0, 170, 255), ..Default::default() })?;
//! kb.set_key_colors([("w", Rgb::new(255, 0, 0)), ("a", Rgb::new(255, 0, 0))], Some(Rgb::new(0, 0, 40)), Level::MAX)?;
//! # Ok::<(), nova75::Error>(())
//! ```
//!
//! # Design
//!
//! * Every module has pure functions that build the exact bytes (`packet`, `table`, `buffer`,
//!   `encode`), tested against bytes verified on a real keyboard.
//! * [`Transport`] is the USB boundary; [`HidTransport`] is the real one (feature `hid`, on by
//!   default). Supply your own to test or to add another backend.
//! * [`Nova75`] records what it applied in a [`State`], and can read most settings back from the
//!   keyboard (not the Fn layer).
//! * Nothing panics, prints or exits: errors are [`Error`] values.
//!
//! The wire protocol is documented in `docs/PROTOCOL.md`.

pub mod anim;
mod api;
pub mod clock;
mod color;
mod device;
mod error;
mod info;
pub mod layout;
pub mod lcd;
pub mod light;
pub mod live;
pub mod macros;
mod packet;
pub mod perkey;
pub mod remap;
pub mod settings;
pub mod state;
mod transport;

pub use api::Nova75;
pub use color::{Level, Rgb};
pub use device::Device;
pub use error::{Error, Result};
pub use info::DeviceInfo;
/// The date/time crate used in the public API ([`Nova75::sync_clock`], [`state`]).
pub use jiff;
pub use layout::{Key, KeyRef};
pub use lcd::{Fit, Frames};
pub use light::{Direction, Effect, EffectConfig};
pub use live::Frame;
pub use macros::Step;
pub use packet::Packet;
pub use remap::{Action, Layer, Media, Modifiers};
pub use settings::{Response, Settings, Sleep};
pub use state::State;
pub use transport::{CONFIG_USAGE_PAGE, LCD_USAGE_PAGE, PID, Transport, VID};
#[cfg(feature = "hid")]
pub use transport::{HidTransport, is_connected};

/// Compiles the README's Rust example as a doc test so it can't go stale.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
pub struct ReadmeDoctests;
