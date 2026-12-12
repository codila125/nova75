//! Error type shared by the whole crate.

/// Everything that can go wrong talking to the keyboard or building a command.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The keyboard isn't plugged in by cable (configuration doesn't work over Bluetooth or 2.4 GHz).
    #[error("AULA NOVA75 not found; plug it in by USB cable (configuration doesn't work over Bluetooth)")]
    NotConnected,

    /// The keyboard was found but an interface couldn't be opened, usually because another
    /// program (or another `Nova75`) has it open: hidapi opens devices exclusively on macOS.
    #[error("can't open interface {usage_page:#06x} (is another program using the keyboard?): {reason}")]
    Open {
        /// HID usage page of the interface.
        usage_page: u16,
        /// Message from the USB layer.
        reason: String,
    },

    /// The keyboard didn't acknowledge a command (reply byte 3 wasn't `01`).
    #[error("no ACK for command {:02x} {:02x}: reply {}", command[0], command[1], hex(reply))]
    NoAck {
        /// First two bytes of the command.
        command: [u8; 2],
        /// First eight bytes of the reply.
        reply: [u8; 8],
    },

    /// A USB transfer failed.
    #[error("USB transfer failed: {0}")]
    Transfer(String),

    /// An argument was out of range or couldn't be parsed.
    #[error("{0}")]
    Invalid(String),

    /// An image couldn't be read or decoded.
    #[error("image: {0}")]
    Image(#[from] image::ImageError),

    /// Reading or writing a file failed.
    #[error("{0}")]
    Io(#[from] std::io::Error),

    /// The state file couldn't be serialised.
    #[error("state file: {0}")]
    Json(#[from] serde_json::Error),
}

/// Shorthand for `Result<T, nova75::Error>`.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub(crate) fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }
}

#[cfg(feature = "hid")]
impl From<hidapi::HidError> for Error {
    fn from(e: hidapi::HidError) -> Self {
        Self::Transfer(e.to_string())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}
