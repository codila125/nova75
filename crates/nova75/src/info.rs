//! Device identity, read from the keyboard's info block with `04 05`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::device::Device;
use crate::packet::op;
use crate::transport::Transport;
use crate::{Error, Result};

/// What the keyboard reports about itself.
///
/// ```
/// use nova75::DeviceInfo;
/// let raw = [0x40, 0x30, 0, 0, 0x45, 0x0C, 0x0A, 0x80, 0x00, 0x01];
/// let info = DeviceInfo::from_bytes(&raw)?;
/// assert_eq!((info.vid, info.pid), (0x0C45, 0x800A));
/// assert_eq!(info.to_string(), "0c45:800a v1.00");
/// # Ok::<(), nova75::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// USB vendor id.
    pub vid: u16,
    /// USB product id.
    pub pid: u16,
    /// Firmware version, BCD-style: `0x0100` is 1.00.
    pub version: u16,
}

impl DeviceInfo {
    /// Parse the start of the info block: 4 unknown bytes, then VID, PID and version (u16 LE).
    ///
    /// # Errors
    /// Fewer than 10 bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        let field = |at: usize| {
            data.get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .ok_or_else(|| Error::invalid("device info block is too short"))
        };
        Ok(Self { vid: field(4)?, pid: field(6)?, version: field(8)? })
    }

    /// The version as text, e.g. `"1.00"`.
    #[must_use]
    pub fn version_string(&self) -> String {
        let [major, minor] = self.version.to_be_bytes();
        format!("{major}.{minor:02}")
    }
}

impl fmt::Display for DeviceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:04x} v{}", self.vid, self.pid, self.version_string())
    }
}

pub(crate) fn read<T: Transport>(dev: &mut Device<T>) -> Result<DeviceInfo> {
    DeviceInfo::from_bytes(&dev.read(op::READ_INFO, 1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_block_is_an_error() {
        assert!(DeviceInfo::from_bytes(&[0; 9]).is_err());
    }
}
