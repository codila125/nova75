//! Real-time per-key lighting (the driver's "Real-time Lighting").
//!
//! Decoded from `DeviceDriver.exe` 1.0.0.4 (sender at `0x427f60`, fast send at `0x44efa0`):
//! `04 20` (byte 8 = `08`, readback) → 512 bytes as 8 packets ~5 ms apart (no readback) → `04 02`
//! (readback). No begin, no finalize, no trailer. Entries `[light_index, R, G, B]` are packed in
//! order, not placed at `light_index * 4`. Nothing is written to flash, so frames can be streamed.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::device::Device;
use crate::packet::{command, op};
use crate::transport::Transport;
use crate::{Error, Result, Rgb};

/// Colours for one frame, keyed by light index. Keys not listed are off.
pub type Frame = BTreeMap<u8, Rgb>;

/// Bytes per frame.
pub const FRAME_LEN: usize = 512;
const PACKET_GAP: Duration = Duration::from_millis(5);

/// Encode a frame as 512 bytes of packed `[index, R, G, B]` entries.
///
/// # Errors
/// More than 128 entries.
pub fn encode(frame: &Frame) -> Result<[u8; FRAME_LEN]> {
    if frame.len() > FRAME_LEN / 4 {
        return Err(Error::invalid(format!("at most {} keys per frame", FRAME_LEN / 4)));
    }
    let mut buf = [0; FRAME_LEN];
    for (slot, (&idx, c)) in buf.chunks_exact_mut(4).zip(frame) {
        slot.copy_from_slice(&[idx, c.r, c.g, c.b]);
    }
    Ok(buf)
}

pub(crate) fn send<T: Transport>(dev: &mut Device<T>, frame: &Frame) -> Result<()> {
    let buf = encode(frame)?;
    dev.exchange(&command(op::LIVE, 0, 0x08), PACKET_GAP)?;
    dev.send_chunks(&buf, false, PACKET_GAP)?;
    dev.exchange(&command(op::APPLY, 0, 0), PACKET_GAP)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_in_index_order() {
        let f = Frame::from([(102, Rgb::new(1, 2, 3)), (1, Rgb::new(4, 5, 6))]);
        let buf = encode(&f).unwrap();
        assert_eq!(&buf[..8], &[1, 4, 5, 6, 102, 1, 2, 3]);
        assert!(buf[8..].iter().all(|&b| b == 0));
    }

    #[test]
    fn rejects_oversized_frames() {
        let f: Frame = (0..=128).map(|i| (i, Rgb::WHITE)).collect();
        assert!(encode(&f).is_err());
    }
}
