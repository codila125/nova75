//! Command timing and acknowledgement on top of a [`Transport`].

use std::thread;
use std::time::Duration;

use crate::packet::{Packet, command, op};
use crate::transport::Transport;
use crate::{Error, Result};

/// A connection to the keyboard: a [`Transport`] plus the vendor driver's command pacing.
#[derive(Debug)]
pub struct Device<T> {
    transport: T,
    delay: Duration,
}

impl<T: Transport> Device<T> {
    /// Delay after each command, from the vendor config (`cmd_delaytime`).
    pub const DEFAULT_DELAY: Duration = Duration::from_millis(35);

    /// Wrap a transport using [`Self::DEFAULT_DELAY`].
    pub const fn new(transport: T) -> Self {
        Self { transport, delay: Self::DEFAULT_DELAY }
    }

    /// Change the per-command delay (tests use zero).
    #[must_use]
    pub const fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The underlying transport.
    pub const fn transport(&self) -> &T {
        &self.transport
    }

    /// Take back the underlying transport.
    pub fn into_inner(self) -> T {
        self.transport
    }

    /// Send a packet, then wait `gap`. No reply is read.
    ///
    /// # Errors
    /// The USB write failed.
    pub fn send(&mut self, packet: &Packet, gap: Duration) -> Result<()> {
        self.transport.send_feature(packet)?;
        pause(gap);
        Ok(())
    }

    /// Send a packet, wait `gap`, and read the reply (without checking it).
    ///
    /// # Errors
    /// The USB write or read failed.
    pub fn exchange(&mut self, packet: &Packet, gap: Duration) -> Result<Packet> {
        self.send(packet, gap)?;
        self.transport.get_feature()
    }

    /// Exchange with the standard delay before and after the reply, without an ACK check.
    ///
    /// # Errors
    /// The USB write or read failed.
    pub fn query(&mut self, packet: &Packet) -> Result<Packet> {
        let reply = self.exchange(packet, self.delay)?;
        pause(self.delay);
        Ok(reply)
    }

    /// [`query`](Self::query), then require the ACK (reply byte 3 = `01`).
    ///
    /// # Errors
    /// [`Error::NoAck`] if the keyboard didn't acknowledge, or a USB error.
    pub fn command(&mut self, packet: &Packet) -> Result<Packet> {
        let reply = self.query(packet)?;
        if reply[3] == 0x01 {
            Ok(reply)
        } else {
            let mut short = [0; 8];
            short.copy_from_slice(&reply[..8]);
            Err(Error::NoAck { command: [packet[0], packet[1]], reply: short })
        }
    }

    /// Send `data` as consecutive 64-byte packets, reading the reply after the last one only.
    pub(crate) fn send_chunks(&mut self, data: &[u8], readback_last: bool, gap: Duration) -> Result<()> {
        debug_assert_eq!(data.len() % 64, 0, "chunked data must be a multiple of 64 bytes");
        let mut chunks = data.chunks_exact(64).peekable();
        while let Some(chunk) = chunks.next() {
            let mut p = [0; 64];
            p.copy_from_slice(chunk);
            if readback_last && chunks.peek().is_none() {
                self.exchange(&p, gap)?;
                pause(gap);
            } else {
                self.send(&p, gap)?;
            }
        }
        Ok(())
    }

    pub(crate) const fn delay(&self) -> Duration {
        self.delay
    }

    pub(crate) fn begin(&mut self) -> Result<()> {
        self.command(&command(op::BEGIN, 0, 0)).map(drop)
    }

    pub(crate) fn apply(&mut self) -> Result<()> {
        self.command(&command(op::APPLY, 0, 0)).map(drop)
    }

    /// `04 F0`; some sequences read its reply, none check it.
    pub(crate) fn finalize(&mut self, readback: bool) -> Result<()> {
        let p = command(op::FINALIZE, 0, 0);
        if readback { self.query(&p).map(drop) } else { self.send(&p, self.delay) }
    }

    /// The underlying transport, for raw access.
    pub const fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }
}

#[cfg(feature = "hid")]
impl Device<crate::HidTransport> {
    /// Open the keyboard over USB.
    ///
    /// # Errors
    /// See [`HidTransport::open`](crate::HidTransport::open).
    pub fn open() -> Result<Self> {
        crate::HidTransport::open().map(Self::new)
    }
}

fn pause(d: Duration) {
    if !d.is_zero() {
        thread::sleep(d);
    }
}
