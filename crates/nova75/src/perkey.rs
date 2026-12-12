//! Per-key backlight colours.
//!
//! 1. Switch to "user light" mode: the lighting sequence with effect `0x80` and the brightness.
//! 2. `04 18` → `04 23` (byte 8 = `09`) → 576-byte table in 9 packets (readback after the last)
//!    → `04 02` → `04 F0` (readback).
//!
//! Table: 144 four-byte slots at `light_index * 4` holding `[light_index, R, G, B]`; the last two
//! bytes are `AA 55`.

use std::collections::BTreeMap;

use crate::device::Device;
use crate::light;
use crate::packet::{TRAILER, command, op};
use crate::transport::Transport;
use crate::{Error, Level, Result, Rgb};

/// Size of the per-key and remap tables.
pub(crate) const TABLE_LEN: usize = 0x240;
const SLOTS: usize = TABLE_LEN / 4;

/// Build the 576-byte colour table from `{light_index: colour}`. Unlisted keys are off.
///
/// # Errors
/// An index outside the table.
pub fn table(colors: &BTreeMap<u8, Rgb>) -> Result<[u8; TABLE_LEN]> {
    let mut buf = [0; TABLE_LEN];
    for (&idx, c) in colors {
        let i = usize::from(idx);
        if !(1..SLOTS - 1).contains(&i) {
            return Err(Error::invalid(format!("light index {idx} out of range")));
        }
        buf[i * 4..i * 4 + 4].copy_from_slice(&[idx, c.r, c.g, c.b]);
    }
    buf[TABLE_LEN - 2..].copy_from_slice(&TRAILER);
    Ok(buf)
}

/// Parse a colour table back into `{light_index: colour}`. Slots whose first byte isn't their own
/// index are unset.
///
/// # Errors
/// Fewer than 576 bytes.
pub fn parse_table(data: &[u8]) -> Result<BTreeMap<u8, Rgb>> {
    let data = data.get(..TABLE_LEN).ok_or_else(|| Error::invalid("colour table is too short"))?;
    let (slots, _) = data.as_chunks::<4>();
    Ok(slots
        .iter()
        .enumerate()
        .take(SLOTS - 1)
        .skip(1)
        .filter_map(|(i, &[idx, r, g, b])| (usize::from(idx) == i).then_some((idx, Rgb::new(r, g, b))))
        .collect())
}

pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<BTreeMap<u8, Rgb>> {
    parse_table(&dev.read(op::READ_PERKEY, 9)?)
}

pub(crate) fn send<T: Transport>(
    dev: &mut Device<T>,
    colors: &BTreeMap<u8, Rgb>,
    brightness: Level,
) -> Result<()> {
    let table = table(colors)?;
    light::send(dev, &light::user_light_packet(brightness))?;
    dev.begin()?;
    dev.command(&command(op::PERKEY, 0, 0x09))?;
    dev.send_chunks(&table, true, dev.delay())?;
    dev.apply()?;
    dev.finalize(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::find;

    #[test]
    fn wasd_red_esc_green_matches_verified_layout() {
        let w = find("w").unwrap().light_index;
        let esc = find("esc").unwrap().light_index;
        let t = table(&BTreeMap::from([(w, Rgb::new(255, 0, 0)), (esc, Rgb::new(0, 255, 0))])).unwrap();
        assert_eq!(&t[39 * 4..40 * 4], &[0x27, 0xff, 0, 0]);
        assert_eq!(&t[4..8], &[1, 0, 0xff, 0]);
        assert_eq!(&t[TABLE_LEN - 2..], &TRAILER);
        assert_eq!(t.iter().filter(|&&b| b != 0).count(), 6);
    }

    #[test]
    fn rejects_out_of_range() {
        assert!(table(&BTreeMap::from([(0, Rgb::WHITE)])).is_err());
        assert!(table(&BTreeMap::from([(200, Rgb::WHITE)])).is_err());
    }

    #[test]
    fn table_round_trips() {
        let colors =
            BTreeMap::from([(1, Rgb::new(0, 0, 0x30)), (37, Rgb::new(255, 0, 0)), (101, Rgb::WHITE)]);
        assert_eq!(parse_table(&table(&colors).unwrap()).unwrap(), colors);
        assert!(parse_table(&[0; 10]).is_err());
    }
}
