#![no_std]
//! WS2813B-B RGB signaling for RP2040 and RP2350A.
//!
//! Enable exactly one of `rp2040` or `rp235xa` for the hardware driver.
//! Pixel types and DMA word packing are available without an MCU feature.
//! See the package README for timing, resource, and cancellation contracts.

#[cfg(all(feature = "rp2040", feature = "rp235xa"))]
compile_error!("select only one MCU feature: rp2040 or rp235xa");

pub use smart_leds::{CctWhite, RGB8};

/// Pack a GRB pixel for `PioWs2813::write_packed`. The low byte is padding.
#[inline]
pub const fn pack_rgb(color: RGB8) -> u32 {
    u32::from_be_bytes([color.g, color.r, color.b, 0])
}

/// Pack a tunable-white pixel for `PioWs2813::write_packed`.
///
/// The three transmitted bytes are cold, warm, and zero, in that order.
/// Use this only with strips that accept this channel order and PIO timing.
#[inline]
pub const fn pack_cct(white: CctWhite<u8>) -> u32 {
    u32::from_be_bytes([white.cold, white.warm, 0, 0])
}

#[cfg(any(feature = "rp2040", feature = "rp235xa", test))]
mod waveform;

#[cfg(any(feature = "rp2040", feature = "rp235xa"))]
mod driver;
#[cfg(any(feature = "rp2040", feature = "rp235xa"))]
pub use driver::{PioWs2813, PioWs2813Program};
