//! 64-byte feature-report packets and command opcodes.

/// One 64-byte feature report (without the report-ID byte).
pub type Packet = [u8; 64];

/// The `AA 55` marker (`0x55AA` little-endian) that ends data packets and tables.
pub(crate) const TRAILER: [u8; 2] = [0xAA, 0x55];

/// Command opcodes (byte 1 of a `04 xx` command). Each `READ_*` returns what its odd-numbered
/// write partner stored.
pub(crate) mod op {
    pub(crate) const APPLY: u8 = 0x02;
    pub(crate) const READ_INFO: u8 = 0x05;
    pub(crate) const READ_REMAP: u8 = 0x10;
    pub(crate) const READ_LIGHT: u8 = 0x12;
    pub(crate) const READ_MACRO: u8 = 0x14;
    pub(crate) const READ_SETTINGS: u8 = 0x16;
    pub(crate) const READ_PERKEY: u8 = 0x22;
    pub(crate) const REMAP: u8 = 0x11;
    pub(crate) const LIGHT: u8 = 0x13;
    pub(crate) const MACRO: u8 = 0x15;
    pub(crate) const SETTINGS: u8 = 0x17;
    pub(crate) const BEGIN: u8 = 0x18;
    pub(crate) const MACRO_BEGIN: u8 = 0x19;
    pub(crate) const LIVE: u8 = 0x20;
    pub(crate) const PERKEY: u8 = 0x23;
    pub(crate) const REMAP_FN: u8 = 0x27;
    pub(crate) const CLOCK: u8 = 0x28;
    pub(crate) const LCD: u8 = 0x72;
    pub(crate) const FINALIZE: u8 = 0xF0;
}

/// A `04 <op>` command packet with optional byte 2 and byte 8 values.
pub(crate) const fn command(op: u8, byte2: u8, byte8: u8) -> Packet {
    let mut p = [0; 64];
    p[0] = 0x04;
    p[1] = op;
    p[2] = byte2;
    p[8] = byte8;
    p
}
