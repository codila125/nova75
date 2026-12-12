//! Function settings: sleep time, key response time, key blocking and the Fn switch.
//!
//! Decoded from the official driver (`DeviceDriver.exe` 1.0.0.4, sender at `0x4141a0`):
//! `04 18` → `04 17` (byte 2 = `01`, byte 8 = `01`) → data (no readback) → `04 02`.
//!
//! ```text
//! 0-1 00 01 | 2 block Alt+Tab | 3 block Alt+F4 | 4 block Win/Cmd | 5 Fn switch
//! 6 sleep (0 never, 1 = 1 min, 2 = 5 min, 3 = 30 min) | 8 response level 1-5 | 62-63 AA 55
//! ```
//!
//! Every send sets all of them; read the current values with
//! [`Nova75::read_settings`](crate::Nova75::read_settings).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::device::Device;
use crate::packet::{Packet, TRAILER, command, op};
use crate::transport::Transport;
use crate::{Error, Result};

/// Auto-sleep timeout (only matters on battery).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sleep {
    /// Never sleep.
    #[serde(rename = "never")]
    Never,
    /// After 1 minute idle.
    #[serde(rename = "1m")]
    OneMinute,
    /// After 5 minutes idle.
    #[default]
    #[serde(rename = "5m")]
    FiveMinutes,
    /// After 30 minutes idle.
    #[serde(rename = "30m")]
    ThirtyMinutes,
}

impl Sleep {
    /// Every option.
    pub const ALL: &[Self] = &[Self::Never, Self::OneMinute, Self::FiveMinutes, Self::ThirtyMinutes];

    /// Short name: `never`, `1m`, `5m`, `30m`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::OneMinute => "1m",
            Self::FiveMinutes => "5m",
            Self::ThirtyMinutes => "30m",
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Never),
            1 => Some(Self::OneMinute),
            2 => Some(Self::FiveMinutes),
            3 => Some(Self::ThirtyMinutes),
            _ => None,
        }
    }

    const fn code(self) -> u8 {
        match self {
            Self::Never => 0,
            Self::OneMinute => 1,
            Self::FiveMinutes => 2,
            Self::ThirtyMinutes => 3,
        }
    }
}

impl FromStr for Sleep {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|v| v.name().eq_ignore_ascii_case(s))
            .ok_or_else(|| Error::invalid(format!("sleep must be never, 1m, 5m or 30m, got {s:?}")))
    }
}

impl fmt::Display for Sleep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Key response (debounce) level, 1 (fastest, ~2–3 ms wired) to 5 (~17–18 ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Response(u8);

impl Response {
    /// Fastest.
    pub const FASTEST: Self = Self(1);
    /// Slowest; use if keys chatter.
    pub const SLOWEST: Self = Self(5);

    /// The level, 1–5.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for Response {
    fn default() -> Self {
        Self(2)
    }
}

impl TryFrom<u8> for Response {
    type Error = Error;

    fn try_from(v: u8) -> Result<Self> {
        if (Self::FASTEST.0..=Self::SLOWEST.0).contains(&v) {
            Ok(Self(v))
        } else {
            Err(Error::invalid(format!("response level must be 1-5, got {v}")))
        }
    }
}

impl From<Response> for u8 {
    fn from(r: Response) -> Self {
        r.0
    }
}

impl FromStr for Response {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        s.parse::<u8>()
            .map_err(|_| Error::invalid(format!("response level must be 1-5, got {s:?}")))?
            .try_into()
    }
}

impl fmt::Display for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// All function settings. [`Default`] is 5-minute sleep, response level 2, nothing blocked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)] // mirrors the firmware's independent on/off flags
pub struct Settings {
    /// Auto-sleep timeout.
    pub sleep: Sleep,
    /// Key response level.
    pub response: Response,
    /// The driver's "Fn switch" option (exact effect unknown).
    pub fn_switch: bool,
    /// Disable the Win/Cmd key.
    pub block_win: bool,
    /// Disable Alt+F4.
    pub block_alt_f4: bool,
    /// Disable Alt+Tab.
    pub block_alt_tab: bool,
}

impl Settings {
    /// The 64-byte data packet.
    #[must_use]
    pub fn packet(&self) -> Packet {
        let mut p = [0; 64];
        p[1] = 0x01;
        p[2] = self.block_alt_tab.into();
        p[3] = self.block_alt_f4.into();
        p[4] = self.block_win.into();
        p[5] = self.fn_switch.into();
        p[6] = self.sleep.code();
        p[8] = self.response.get();
        p[62..].copy_from_slice(&TRAILER);
        p
    }

    /// Parse a settings packet, as returned by [`Nova75::read_settings`](crate::Nova75::read_settings).
    ///
    /// # Errors
    /// Fewer than 9 bytes, or an unknown sleep code or response level.
    pub fn from_packet(p: &[u8]) -> Result<Self> {
        let p = p.get(..9).ok_or_else(|| Error::invalid("settings packet is too short"))?;
        Ok(Self {
            sleep: Sleep::from_code(p[6])
                .ok_or_else(|| Error::invalid(format!("unknown sleep code {}", p[6])))?,
            response: Response::try_from(p[8])?,
            fn_switch: p[5] != 0,
            block_win: p[4] != 0,
            block_alt_f4: p[3] != 0,
            block_alt_tab: p[2] != 0,
        })
    }
}

pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<Settings> {
    Settings::from_packet(&dev.read(op::READ_SETTINGS, 1)?)
}

pub(crate) fn send<T: Transport>(dev: &mut Device<T>, settings: Settings) -> Result<()> {
    dev.begin()?;
    dev.command(&command(op::SETTINGS, 0x01, 0x01))?;
    dev.send(&settings.packet(), dev.delay())?;
    dev.apply()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_minutes_level_two_matches_verified_bytes() {
        let p = Settings::default().packet();
        assert_eq!(&p[..9], &[0, 1, 0, 0, 0, 0, 2, 0, 2]);
        assert_eq!(&p[62..], &TRAILER);
        assert!(p[9..62].iter().all(|&b| b == 0));
    }

    #[test]
    fn packet_round_trips() {
        let s = Settings {
            sleep: Sleep::ThirtyMinutes,
            response: Response::SLOWEST,
            fn_switch: true,
            block_win: true,
            block_alt_f4: false,
            block_alt_tab: true,
        };
        assert_eq!(Settings::from_packet(&s.packet()).unwrap(), s);
    }

    #[test]
    fn parses_packet_read_from_keyboard() {
        let read = [0, 1, 0, 0, 0, 0, 2, 0, 2];
        assert_eq!(Settings::from_packet(&read).unwrap(), Settings::default());
        assert!(Settings::from_packet(&[0, 1, 0, 0, 0, 0, 9, 0, 2]).is_err());
    }

    #[test]
    fn flags() {
        let s = Settings {
            sleep: Sleep::Never,
            response: Response::FASTEST,
            fn_switch: true,
            block_win: true,
            block_alt_f4: true,
            block_alt_tab: true,
        };
        assert_eq!(&s.packet()[2..9], &[1, 1, 1, 1, 0, 0, 1]);
    }

    #[test]
    fn parse_and_serde() {
        assert_eq!("30m".parse::<Sleep>().unwrap(), Sleep::ThirtyMinutes);
        assert!("2h".parse::<Sleep>().is_err());
        assert!("6".parse::<Response>().is_err());
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert_eq!(
            json,
            r#"{"sleep":"5m","response":2,"fn_switch":false,"block_win":false,"block_alt_f4":false,"block_alt_tab":false}"#
        );
    }
}
