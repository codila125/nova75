//! [`Nova75`]: one method per feature, with state recording.

use std::collections::BTreeMap;
use std::path::Path;

use jiff::ZonedDateTime;
use jiff::civil::DateTime;

use crate::clock::{self, ClockReply};
use crate::device::Device;
use crate::info::{self, DeviceInfo};
use crate::layout::{KeyRef, keys};
use crate::lcd::{self, Frames, UploadReport};
use crate::live::{self, Frame};
use crate::remap::{self, Action, Layer};
use crate::state::{Lighting, Screen, Stamped, State};
use crate::transport::Transport;
use crate::{EffectConfig, Error, Level, Result, Rgb, Settings, Step, light, macros, perkey, settings};

/// The keyboard, with every feature as a method.
///
/// Each `set_*` method sends the complete command sequence, then records what it applied in
/// [`state`](Self::state). The `read_*` methods ask the keyboard what it has stored instead, which
/// also catches changes made with its own Fn shortcuts. Only the Fn layer and the screen can't be read.
///
/// ```no_run
/// use nova75::{Action, Effect, EffectConfig, Layer, Nova75, Rgb};
///
/// let mut kb = Nova75::open()?;
/// kb.set_effect(&EffectConfig { effect: Effect::Ripples, color: Rgb::new(0, 170, 255), ..Default::default() })?;
/// kb.remap(Layer::Normal, [("capslock", "ctrl".parse::<Action>()?)])?;
/// kb.sync_clock_now()?;
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Debug)]
pub struct Nova75<T> {
    device: Device<T>,
    state: State,
}

#[cfg(feature = "hid")]
impl Nova75<crate::HidTransport> {
    /// Open the keyboard over USB and load the default state file.
    ///
    /// # Errors
    /// [`Error::NotConnected`] if it isn't plugged in by cable,
    /// [`Error::Open`] if another program has it open.
    pub fn open() -> Result<Self> {
        Ok(Self::new(Device::open()?, State::load_default()))
    }
}

impl<T: Transport> Nova75<T> {
    /// Use an existing device and state store.
    pub const fn new(device: Device<T>, state: State) -> Self {
        Self { device, state }
    }

    /// What was last applied through this library.
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// The underlying device, for raw commands.
    pub const fn device_mut(&mut self) -> &mut Device<T> {
        &mut self.device
    }

    /// Set a built-in effect.
    ///
    /// # Errors
    /// USB errors, a missing ACK, or failing to save the state file.
    pub fn set_effect(&mut self, config: &EffectConfig) -> Result<()> {
        light::send(&mut self.device, &config.packet())?;
        let lighting = Lighting::Effect(*config);
        self.state.update(|s, at| s.lighting = Some(Stamped::new(lighting, at)))
    }

    /// Set per-key colours. Keys not listed get `default`, or are off if it's `None`.
    ///
    /// # Errors
    /// Unknown keys, USB errors, a missing ACK, or failing to save the state file.
    pub fn set_key_colors<K: KeyRef>(
        &mut self,
        colors: impl IntoIterator<Item = (K, Rgb)>,
        default: Option<Rgb>,
        brightness: Level,
    ) -> Result<()> {
        let mut table: BTreeMap<u8, Rgb> =
            default.map_or_else(BTreeMap::new, |c| keys().iter().map(|k| (k.light_index, c)).collect());
        for (key, color) in colors {
            table.insert(key.resolve()?.light_index, color);
        }
        perkey::send(&mut self.device, &table, brightness)?;
        let lighting = Lighting::PerKey { brightness, colors: table };
        self.state.update(|s, at| s.lighting = Some(Stamped::new(lighting, at)))
    }

    /// Remap keys on a layer. **Replaces the whole layer**: unlisted keys return to default.
    ///
    /// # Errors
    /// Unknown keys, USB errors, a missing ACK, or failing to save the state file.
    pub fn remap<K: KeyRef>(
        &mut self,
        layer: Layer,
        mapping: impl IntoIterator<Item = (K, Action)>,
    ) -> Result<()> {
        let mut table = BTreeMap::new();
        let mut record = BTreeMap::new();
        for (key, action) in mapping {
            let key = key.resolve()?;
            table.insert(key.key_index, action);
            record.insert(key.name.clone(), action.to_string());
        }
        remap::send(&mut self.device, layer, &table)?;
        self.state.update(|s, at| match layer {
            Layer::Normal => s.remap = Some(Stamped::new(record, at)),
            Layer::Fn => s.remap_fn = Some(Stamped::new(record, at)),
        })
    }

    /// Clear every remap on a layer.
    ///
    /// # Errors
    /// As for [`remap`](Self::remap).
    pub fn reset_remap(&mut self, layer: Layer) -> Result<()> {
        self.remap::<u8>(layer, [])
    }

    /// Store macros (index = macro number), replacing all existing ones. Bind them with the
    /// remap action `macro:N`. Returns the number of packets sent.
    ///
    /// # Errors
    /// Invalid steps, too many events, USB errors, or failing to save the state file.
    pub fn set_macros(&mut self, list: &[Vec<Step>]) -> Result<u8> {
        let compiled = list.iter().map(|m| macros::compile(m)).collect::<Result<Vec<_>>>()?;
        let packets = macros::send(&mut self.device, &macros::buffer(&compiled)?)?;
        let record: Vec<Vec<String>> =
            list.iter().map(|m| m.iter().map(ToString::to_string).collect()).collect();
        self.state.update(|s, at| s.macros = Some(Stamped::new(record, at)))?;
        Ok(packets)
    }

    /// Apply function settings (all of them are sent every time).
    ///
    /// # Errors
    /// USB errors, a missing ACK, or failing to save the state file.
    pub fn set_settings(&mut self, value: Settings) -> Result<()> {
        settings::send(&mut self.device, value)?;
        self.state.update(|s, at| s.settings = Some(Stamped::new(value, at)))
    }

    /// Set the screen clock.
    ///
    /// # Errors
    /// A year outside 2000–2255, USB errors or a missing ACK.
    pub fn sync_clock(&mut self, time: DateTime) -> Result<ClockReply> {
        clock::send(&mut self.device, time)
    }

    /// Set the screen clock to the local time.
    ///
    /// # Errors
    /// As for [`sync_clock`](Self::sync_clock).
    pub fn sync_clock_now(&mut self) -> Result<ClockReply> {
        self.sync_clock(ZonedDateTime::now().datetime())
    }

    /// Upload frames to the screen. `progress(sent, total)` is called after each page.
    /// `source` is only recorded in the state file.
    ///
    /// # Errors
    /// USB errors, a missing ACK, or failing to save the state file.
    pub fn upload(
        &mut self,
        frames: &Frames,
        slot: u8,
        source: &str,
        progress: impl FnMut(u16, u16),
    ) -> Result<UploadReport> {
        let report = lcd::send(&mut self.device, &frames.to_buffer()?, slot, progress)?;
        let screen = Screen { frames: frames.len(), source: source.to_owned() };
        self.state.update(|s, at| s.screen = Some(Stamped::new(screen, at)))?;
        Ok(report)
    }

    /// Load an image or GIF and upload it to slot 1.
    ///
    /// # Errors
    /// The file can't be decoded, or as for [`upload`](Self::upload).
    pub fn upload_file(&mut self, path: impl AsRef<Path>, fit: lcd::Fit) -> Result<UploadReport> {
        let path = path.as_ref();
        let frames = Frames::open(path, fit)?;
        self.upload(&frames, 1, &path.display().to_string(), |_, _| {})
    }

    /// Read the keyboard's identity (vendor/product id and firmware version).
    ///
    /// # Errors
    /// USB errors or a missing ACK.
    pub fn read_info(&mut self) -> Result<DeviceInfo> {
        info::read(&mut self.device)
    }

    /// Read the stored function settings.
    ///
    /// # Errors
    /// USB errors, a missing ACK, or a packet that doesn't parse.
    pub fn read_settings(&mut self) -> Result<Settings> {
        settings::read(&mut self.device)
    }

    /// Read the stored lighting: a built-in effect, or per-key colours (which takes a second read).
    ///
    /// # Errors
    /// USB errors, a missing ACK, or data that doesn't parse.
    pub fn read_lighting(&mut self) -> Result<Lighting> {
        let packet = light::read(&mut self.device)?;
        match packet.first() {
            Some(&light::USER_LIGHT) => {
                let brightness = Level::try_from(packet[9])?;
                Ok(Lighting::PerKey { brightness, colors: perkey::read(&mut self.device)? })
            }
            Some(_) => EffectConfig::from_packet(&packet).map(Lighting::Effect),
            None => Err(Error::invalid("empty lighting packet")),
        }
    }

    /// Read the stored per-key colour table, `{light_index: colour}`. It is kept even while a
    /// built-in effect is showing.
    ///
    /// # Errors
    /// USB errors or a missing ACK.
    pub fn read_key_colors(&mut self) -> Result<BTreeMap<u8, Rgb>> {
        perkey::read(&mut self.device)
    }

    /// Read the normal layer's remaps, `{key_index: action}`; keys doing their default are left out.
    ///
    /// # Errors
    /// USB errors, a missing ACK, or a slot that doesn't decode.
    pub fn read_remap(&mut self) -> Result<BTreeMap<u8, Action>> {
        remap::read(&mut self.device)
    }

    /// Read the stored macros, `{macro number: events}`. Use [`macros::decompile`] to turn the
    /// events back into steps.
    ///
    /// # Errors
    /// USB errors, a missing ACK, or a macro area that doesn't parse.
    pub fn read_macros(&mut self) -> Result<BTreeMap<u8, Vec<macros::Event>>> {
        macros::read(&mut self.device)
    }

    /// Show one live-lighting frame (not saved to flash; nothing is recorded).
    ///
    /// # Errors
    /// More than 128 entries, or USB errors.
    pub fn live_frame(&mut self, frame: &Frame) -> Result<()> {
        live::send(&mut self.device, frame)
    }
}
