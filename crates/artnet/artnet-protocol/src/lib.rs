#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

mod poll;
mod sequence;
pub use poll::{ArtPoll, ArtPollReply};
use poll::{POLL, POLL_LEN, REPLY, REPLY_LEN};
pub use sequence::{Sequence, SequenceStatus};

/// Art-Net UDP port.
pub const PORT: u16 = 6454;
/// Maximum number of DMX slots in a universe.
pub const MAX_SLOTS: usize = 512;
const HEADER: usize = 18;
/// Maximum wire length of any supported packet, including the header.
pub const MAX_PACKET_LEN: usize = HEADER + MAX_SLOTS;
const ID: &[u8; 8] = b"Art-Net\0";
const VERSION: u16 = 14;
const DMX: u16 = 0x5000;
const DIAG: u16 = 0x2300;

/// Packet validation or encoding failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Incomplete header or declared payload.
    Truncated,
    /// Missing Art-Net identifier.
    InvalidId,
    /// This opcode is outside the supported subset.
    UnsupportedOpcode(u16),
    /// Protocol revision predates version 14.
    OldVersion(u16),
    /// Invalid Port-Address, range or port grouping.
    InvalidUniverse,
    /// Payload size is invalid or the datagram contains extra bytes.
    InvalidLength,
    /// Invalid text encoding or NUL termination.
    InvalidText,
    /// Destination is too short. No bytes were written.
    BufferTooSmall,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Art-Net packet error: {self:?}")
    }
}
impl core::error::Error for Error {}

/// A borrowed zero-start-code DMX packet. The start code is implicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtDmx<'a> {
    universe: u16,
    /// Zero disables sequencing. Enabled sequence numbers wrap from 255 to 1.
    pub sequence: u8,
    /// Source physical input port.
    pub physical: u8,
    slots: &'a [u8],
}

impl<'a> ArtDmx<'a> {
    /// Validate a 15-bit Port-Address and an even number of slots (2 through 512).
    /// The physical input defaults to zero.
    pub fn new(universe: u16, sequence: u8, slots: &'a [u8]) -> Result<Self, Error> {
        if universe > 0x7fff {
            return Err(Error::InvalidUniverse);
        }
        if !(2..=MAX_SLOTS).contains(&slots.len()) || !slots.len().is_multiple_of(2) {
            return Err(Error::InvalidLength);
        }
        Ok(Self {
            universe,
            sequence,
            physical: 0,
            slots,
        })
    }

    /// Full zero-based Port-Address, including Net and Sub-Net.
    pub const fn universe(&self) -> u16 {
        self.universe
    }

    /// All DMX levels in transmission order.
    pub const fn slots(&self) -> &'a [u8] {
        self.slots
    }

    /// Borrow a nonempty fixture range starting at a one-based DMX channel.
    /// Returns None if any part of the range is missing.
    pub fn channels(&self, first: usize, count: usize) -> Option<&'a [u8]> {
        let start = first.checked_sub(1)?;
        let range = self.slots.get(start..start.checked_add(count)?)?;
        (!range.is_empty()).then_some(range)
    }
}

/// Diagnostic text for display. Routing and priority filtering belong to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtDiagData<'a> {
    /// Art-Net diagnostic priority code.
    pub priority: u8,
    /// Logical port, or zero for a general message.
    pub logical_port: u8,
    text: &'a str,
}

impl<'a> ArtDiagData<'a> {
    /// Borrow up to 511 ASCII bytes without the terminating NUL.
    pub fn new(priority: u8, logical_port: u8, text: &'a str) -> Result<Self, Error> {
        if text.len() >= MAX_SLOTS {
            return Err(Error::InvalidLength);
        }
        if !text.is_ascii() || text.as_bytes().contains(&0) {
            return Err(Error::InvalidText);
        }
        Ok(Self {
            priority,
            logical_port,
            text,
        })
    }

    /// Diagnostic string without its wire terminator.
    pub const fn text(&self) -> &'a str {
        self.text
    }
}

/// Exactly one supported UDP datagram, borrowing its payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet<'a> {
    /// Controller discovery request.
    Poll(ArtPoll),
    /// Node or controller advertisement.
    PollReply(ArtPollReply<'a>),
    /// Lighting levels.
    Dmx(ArtDmx<'a>),
    /// Diagnostic message.
    DiagData(ArtDiagData<'a>),
}

impl<'a> Packet<'a> {
    /// Parse a complete datagram. Ignore reserved filler bytes on input.
    pub fn decode(bytes: &'a [u8]) -> Result<Self, Error> {
        let (prefix, _) = bytes.split_at_checked(10).ok_or(Error::Truncated)?;
        if &prefix[..8] != ID {
            return Err(Error::InvalidId);
        }
        let opcode = u16::from_le_bytes([prefix[8], prefix[9]]);
        match opcode {
            REPLY => return ArtPollReply::decode(bytes).map(Self::PollReply),
            POLL | DMX | DIAG => {}
            _ => return Err(Error::UnsupportedOpcode(opcode)),
        }
        let revision = bytes.get(10..12).ok_or(Error::Truncated)?;
        let version = u16::from_be_bytes([revision[0], revision[1]]);
        if version < VERSION {
            return Err(Error::OldVersion(version));
        }
        if opcode == POLL {
            return ArtPoll::decode(bytes).map(Self::Poll);
        }
        let (header, payload) = bytes.split_at_checked(HEADER).ok_or(Error::Truncated)?;
        let len = usize::from(u16::from_be_bytes([header[16], header[17]]));
        if payload.len() < len {
            return Err(Error::Truncated);
        }
        if payload.len() != len || len > MAX_SLOTS {
            return Err(Error::InvalidLength);
        }
        if opcode == DMX {
            let universe = u16::from_le_bytes([header[14], header[15]]);
            let mut dmx = ArtDmx::new(universe, header[12], payload)?;
            dmx.physical = header[13];
            Ok(Self::Dmx(dmx))
        } else {
            let text = payload.strip_suffix(&[0]).ok_or(Error::InvalidText)?;
            let text = core::str::from_utf8(text).map_err(|_| Error::InvalidText)?;
            Ok(Self::DiagData(ArtDiagData::new(
                header[13], header[14], text,
            )?))
        }
    }

    /// Exact encoded size, including any text terminator.
    pub const fn wire_len(&self) -> usize {
        match self {
            Self::Poll(_) => POLL_LEN,
            Self::PollReply(_) => REPLY_LEN,
            Self::Dmx(dmx) => HEADER + dmx.slots.len(),
            Self::DiagData(diag) => HEADER + diag.text.len() + 1,
        }
    }

    /// Encode into caller storage and return just the datagram.
    pub fn encode<'b>(&self, storage: &'b mut [u8]) -> Result<&'b [u8], Error> {
        let wire = storage
            .get_mut(..self.wire_len())
            .ok_or(Error::BufferTooSmall)?;
        wire[..8].copy_from_slice(ID);
        let opcode = match self {
            Self::Poll(_) => POLL,
            Self::PollReply(_) => REPLY,
            Self::Dmx(_) => DMX,
            Self::DiagData(_) => DIAG,
        };
        wire[8..10].copy_from_slice(&opcode.to_le_bytes());
        if opcode != REPLY {
            wire[10..12].copy_from_slice(&VERSION.to_be_bytes());
        }
        match self {
            Self::Poll(poll) => poll.encode(wire),
            Self::PollReply(reply) => reply.encode(wire),
            Self::Dmx(dmx) => {
                let (h, body) = wire.split_at_mut(HEADER);
                h[16..18].copy_from_slice(&(body.len() as u16).to_be_bytes());
                h[12] = dmx.sequence;
                h[13] = dmx.physical;
                h[14..16].copy_from_slice(&dmx.universe.to_le_bytes());
                body.copy_from_slice(dmx.slots);
            }
            Self::DiagData(diag) => {
                let (h, body) = wire.split_at_mut(HEADER);
                h[16..18].copy_from_slice(&(body.len() as u16).to_be_bytes());
                h[12..16].copy_from_slice(&[0, diag.priority, diag.logical_port, 0]);
                body[..diag.text.len()].copy_from_slice(diag.text.as_bytes());
                body[diag.text.len()] = 0;
            }
        }
        Ok(wire)
    }
}
