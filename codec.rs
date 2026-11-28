//! Minimal, bounds-checked big-endian binary codec for the G6MP wire protocol.

use std::fmt;

/// Maximum allowed UDP payload size (fits comfortably below typical 1500-byte MTU).
pub const MAX_PACKET_SIZE: usize = 1400;
/// Maximum allowed length for nicknames.
pub const MAX_NICKNAME_LEN: usize = 32;
/// Maximum allowed length for chat messages and MOTDs.
pub const MAX_TEXT_LEN: usize = 256;
/// Maximum entities included in a single snapshot packet.
pub const MAX_SNAPSHOT_PLAYERS: usize = 64;
/// Maximum vehicles included in a single snapshot packet.
pub const MAX_SNAPSHOT_VEHICLES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    UnexpectedEof,
    InvalidMagic([u8; 4]),
    UnsupportedVersion(u16),
    UnknownPacketType(u8),
    InvalidUtf8,
    LengthLimitExceeded { field: &'static str, len: usize, max: usize },
    PacketTooLarge(usize),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of packet"),
            Self::InvalidMagic(m) => write!(f, "invalid packet magic: {m:?}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported protocol version: {v}"),
            Self::UnknownPacketType(t) => write!(f, "unknown packet type tag: 0x{t:02x}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 string in packet"),
            Self::LengthLimitExceeded { field, len, max } => {
                write!(f, "field '{field}' length {len} exceeds max {max}")
            }
            Self::PacketTooLarge(n) => {
                write!(f, "encoded packet size {n} exceeds max {MAX_PACKET_SIZE}")
            }
        }
    }
}

impl std::error::Error for CodecError {}

pub type Result<T> = std::result::Result<T, CodecError>;

pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_str(&mut self, s: &str, field: &'static str, max: usize) -> Result<()> {
        let bytes = s.as_bytes();
        if bytes.len() > max || bytes.len() > u16::MAX as usize {
            return Err(CodecError::LengthLimitExceeded {
                field,
                len: bytes.len(),
                max,
            });
        }
        self.write_u16(bytes.len() as u16);
        self.write_bytes(bytes);
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        if self.buf.len() > MAX_PACKET_SIZE {
            return Err(CodecError::PacketTooLarge(self.buf.len()));
        }
        Ok(self.buf)
    }
}

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(CodecError::UnexpectedEof);
        }
        let slice = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_u64(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_str(&mut self, field: &'static str, max: usize) -> Result<String> {
        let len = self.read_u16()? as usize;
        if len > max {
            return Err(CodecError::LengthLimitExceeded { field, len, max });
        }
        let bytes = self.read_bytes(len)?;
        std::str::from_utf8(bytes)
            .map(|s| s.to_owned())
            .map_err(|_| CodecError::InvalidUtf8)
    }
}
