use crate::Id;

/// Failure to read a usable hardware identity.
#[derive(Debug)]
pub enum ReadError {
    /// The flash driver could not read the unique ID.
    #[cfg(feature = "rp2040")]
    Flash(embassy_rp::flash::Error),
    /// The OTP chip ID could not be read.
    #[cfg(feature = "rp235xa")]
    Otp(embassy_rp::otp::Error),
    /// Reject blank or unresponsive hardware instead of sharing a fallback ID.
    Blank,
}

impl Id {
    fn hardware(id: Self) -> Result<Self, ReadError> {
        match id.to_u64() {
            0 | u64::MAX => Err(ReadError::Blank),
            _ => Ok(id),
        }
    }

    /// Read the RP2040 board's external flash UID in wire order.
    /// Call on core 0 during startup, before starting DMA or the second core.
    #[cfg(feature = "rp2040")]
    pub fn from_flash<M: embassy_rp::flash::Mode, const SIZE: usize>(
        flash: &mut embassy_rp::flash::Flash<'_, embassy_rp::peripherals::FLASH, M, SIZE>,
    ) -> Result<Self, ReadError> {
        let mut bytes = [0; 8];
        flash
            .blocking_unique_id(&mut bytes)
            .map_err(ReadError::Flash)?;
        Self::hardware(Self::from_bytes(bytes))
    }

    /// Read the public RP2350 chip ID from OTP rows 0–3.
    #[cfg(feature = "rp235xa")]
    pub fn from_otp() -> Result<Self, ReadError> {
        let value = embassy_rp::otp::get_chipid().map_err(ReadError::Otp)?;
        Self::hardware(Self::from_u64(value))
    }
}
