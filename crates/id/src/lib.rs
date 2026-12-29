#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

#[cfg(all(feature = "rp2040", feature = "rp235xa"))]
compile_error!("select only one MCU feature: rp2040 or rp235xa");

#[cfg(all(feature = "host", not(target_os = "none")))]
extern crate std;

#[cfg(all(feature = "host", not(target_os = "none")))]
mod host;
#[cfg(any(feature = "rp2040", feature = "rp235xa"))]
mod rp;
#[cfg(any(feature = "rp2040", feature = "rp235xa"))]
pub use rp::ReadError;

/// Stable, public device identity. Bytes are in network (big-endian) order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id([u8; 8]);

impl Id {
    /// Preserve all eight bytes of a provisioned identity.
    pub const fn from_bytes(bytes: [u8; 8]) -> Self {
        Self(bytes)
    }

    /// Construct from the numeric identifier.
    pub const fn from_u64(value: u64) -> Self {
        Self(value.to_be_bytes())
    }

    /// Full identity for discovery and storage.
    pub const fn to_bytes(self) -> [u8; 8] {
        self.0
    }

    /// Numeric form of the identity.
    pub const fn to_u64(self) -> u64 {
        u64::from_be_bytes(self.0)
    }

    /// Derive one stable locally administered unicast Ethernet address.
    ///
    /// Mix all eight bytes using CRC-64/ECMA-182, take the first six bytes in
    /// network order and set the two address flags. Collisions are possible.
    pub const fn local_mac(self) -> [u8; 6] {
        const CRC: crc::Crc<u64, crc::NoTable> =
            crc::Crc::<u64, crc::NoTable>::new(&crc::CRC_64_ECMA_182);
        let [a, b, c, d, e, f, _, _] = CRC.checksum(&self.0).to_be_bytes();
        [(a & 0xfc) | 0x02, b, c, d, e, f]
    }
}

impl core::fmt::Display for Id {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:016x}", self.to_u64())
    }
}
