//! The USB boundary. [`Transport`] is what [`Device`](crate::Device) talks through; the real
//! implementation is [`HidTransport`], and tests (or other backends) can supply their own.

use std::time::Duration;

use crate::Result;
use crate::packet::Packet;

/// USB vendor ID (Sonix).
pub const VID: u16 = 0x0C45;
/// USB product ID of the NOVA75 in normal (wired) mode.
pub const PID: u16 = 0x800A;
/// Usage page of interface 3: 64-byte configuration feature reports.
pub const CONFIG_USAGE_PAGE: u16 = 0xFF13;
/// Usage page of interface 2: 4096-byte LCD output reports and 64-byte ACKs.
pub const LCD_USAGE_PAGE: u16 = 0xFF68;

/// Raw access to the keyboard's two vendor interfaces.
pub trait Transport {
    /// Send a 64-byte feature report on the config interface (report ID 0).
    ///
    /// # Errors
    /// The USB write failed.
    fn send_feature(&mut self, report: &Packet) -> Result<()>;

    /// Read the 64-byte feature report reply from the config interface.
    ///
    /// # Errors
    /// The USB read failed.
    fn get_feature(&mut self) -> Result<Packet>;

    /// Write one 4096-byte page to the LCD interface (interrupt OUT, report ID 0).
    ///
    /// # Errors
    /// The interface couldn't be opened or the write failed.
    fn write_lcd(&mut self, page: &[u8]) -> Result<()>;

    /// Wait up to `timeout` for the LCD interface's per-page ACK; returns whether one arrived.
    ///
    /// # Errors
    /// The interface couldn't be opened or the read failed.
    fn read_lcd_ack(&mut self, timeout: Duration) -> Result<bool>;
}

impl<T: Transport + ?Sized> Transport for &mut T {
    fn send_feature(&mut self, report: &Packet) -> Result<()> {
        (**self).send_feature(report)
    }
    fn get_feature(&mut self) -> Result<Packet> {
        (**self).get_feature()
    }
    fn write_lcd(&mut self, page: &[u8]) -> Result<()> {
        (**self).write_lcd(page)
    }
    fn read_lcd_ack(&mut self, timeout: Duration) -> Result<bool> {
        (**self).read_lcd_ack(timeout)
    }
}

#[cfg(feature = "hid")]
pub use hid::{HidTransport, is_connected};

#[cfg(feature = "hid")]
mod hid {
    use std::fmt;
    use std::time::Duration;

    use hidapi::{HidApi, HidDevice};

    use super::{CONFIG_USAGE_PAGE, LCD_USAGE_PAGE, PID, Transport, VID};
    use crate::packet::Packet;
    use crate::{Error, Result};

    /// The keyboard over USB, via hidapi. Opens the config interface immediately and the LCD
    /// interface on first use. hidapi opens devices exclusively on macOS, so keep one per process.
    pub struct HidTransport {
        api: HidApi,
        config: HidDevice,
        lcd: Option<HidDevice>,
    }

    impl fmt::Debug for HidTransport {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("HidTransport").field("lcd_open", &self.lcd.is_some()).finish_non_exhaustive()
        }
    }

    impl HidTransport {
        /// Find and open the keyboard.
        ///
        /// # Errors
        /// [`Error::NotConnected`] if it isn't plugged in by cable, [`Error::Open`] if it's busy.
        pub fn open() -> Result<Self> {
            let api = HidApi::new()?;
            let config = open_page(&api, CONFIG_USAGE_PAGE)?;
            Ok(Self { api, config, lcd: None })
        }

        fn lcd(&mut self) -> Result<&HidDevice> {
            if self.lcd.is_none() {
                self.lcd = Some(open_page(&self.api, LCD_USAGE_PAGE)?);
            }
            self.lcd.as_ref().ok_or(Error::NotConnected)
        }
    }

    fn open_page(api: &HidApi, usage_page: u16) -> Result<HidDevice> {
        let info = api
            .device_list()
            .find(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == usage_page)
            .ok_or(Error::NotConnected)?;
        info.open_device(api).map_err(|e| Error::Open { usage_page, reason: e.to_string() })
    }

    /// Whether the keyboard is plugged in by cable. Doesn't open anything.
    #[must_use]
    pub fn is_connected() -> bool {
        HidApi::new().is_ok_and(|api| {
            api.device_list()
                .any(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == CONFIG_USAGE_PAGE)
        })
    }

    impl Transport for HidTransport {
        fn send_feature(&mut self, report: &Packet) -> Result<()> {
            let mut buf = [0u8; 65];
            buf[1..].copy_from_slice(report);
            Ok(self.config.send_feature_report(&buf)?)
        }

        fn get_feature(&mut self) -> Result<Packet> {
            let mut buf = [0u8; 65];
            let n = self.config.get_feature_report(&mut buf)?;
            if n < 2 {
                return Err(Error::Transfer(format!("short feature report ({n} bytes)")));
            }
            let mut out = [0u8; 64];
            out.copy_from_slice(&buf[1..]);
            Ok(out)
        }

        fn write_lcd(&mut self, page: &[u8]) -> Result<()> {
            let mut buf = Vec::with_capacity(page.len() + 1);
            buf.push(0);
            buf.extend_from_slice(page);
            self.lcd()?.write(&buf)?;
            Ok(())
        }

        fn read_lcd_ack(&mut self, timeout: Duration) -> Result<bool> {
            let mut buf = [0u8; 64];
            let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
            Ok(self.lcd()?.read_timeout(&mut buf, ms)? > 0)
        }
    }
}
