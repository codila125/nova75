//! Screen clock.
//!
//! Sequence (all with readback): `04 18` → `04 28` (byte 8 = `01`) → date/time packet → `04 02`.
//!
//! ```text
//! 0 00 | 1 profile (01) | 2 5A | 3 year-2000 | 4 month | 5 day | 6 hour | 7 minute | 8 second
//! 9 00 | 10 weekday (0 = Sunday) | 62-63 AA 55
//! ```
//!
//! The firmware shows 24-hour time only.

use chrono::{Datelike, NaiveDateTime, Timelike};

use crate::device::Device;
use crate::packet::{Packet, TRAILER, command, op};
use crate::transport::Transport;
use crate::{Error, Result};

/// The keyboard's replies to the clock command and the time packet, for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockReply {
    /// Reply to `04 28` (an ACK).
    pub init: Packet,
    /// Reply to the time packet (the keyboard echoes the packet).
    pub data: Packet,
}

/// The 64-byte date/time packet.
///
/// # Errors
/// Years outside 2000–2255.
pub fn packet(t: NaiveDateTime) -> Result<Packet> {
    let year = t
        .year()
        .checked_sub(2000)
        .and_then(|y| u8::try_from(y).ok())
        .ok_or_else(|| Error::invalid(format!("year {} is outside 2000-2255", t.year())))?;
    // chrono guarantees these ranges (month 1-12, hour 0-23, …), so the narrowing is lossless.
    let narrow = |v: u32| u8::try_from(v).unwrap_or(0);
    let mut p = [0; 64];
    p[1] = 0x01;
    p[2] = 0x5A;
    p[3] = year;
    p[4] = narrow(t.month());
    p[5] = narrow(t.day());
    p[6] = narrow(t.hour());
    p[7] = narrow(t.minute());
    p[8] = narrow(t.second());
    p[10] = narrow(t.weekday().num_days_from_sunday());
    p[62..].copy_from_slice(&TRAILER);
    Ok(p)
}

pub(crate) fn send<T: Transport>(dev: &mut Device<T>, t: NaiveDateTime) -> Result<ClockReply> {
    let data = packet(t)?;
    dev.begin()?;
    let init = dev.command(&command(op::CLOCK, 0, 0x01))?;
    let data = dev.query(&data)?;
    dev.apply()?;
    Ok(ClockReply { init, data })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn matches_verified_bytes() {
        let t = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap().and_hms_opt(0, 57, 59).unwrap();
        let p = packet(t).unwrap();
        assert_eq!(&p[..11], &[0x00, 0x01, 0x5a, 0x1a, 0x0c, 0x0d, 0x00, 0x39, 0x3b, 0x00, 0x00]);
        assert_eq!(&p[62..], &TRAILER);
        assert!(p[11..62].iter().all(|&b| b == 0));
    }

    #[test]
    fn rejects_out_of_range_years() {
        let t = NaiveDate::from_ymd_opt(1999, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
        assert!(packet(t).is_err());
    }
}
