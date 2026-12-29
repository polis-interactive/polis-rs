/// Receiver policy for one source, physical input and universe.
/// Keep one per route, e.g. `[Sequence::new(); N]`. Reset after source expiry.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sequence {
    last: u8,
}

/// Result of observing one DMX sequence number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceStatus {
    /// Sequencing disabled. Accept and forget previous numbering.
    Disabled,
    /// First numbered packet or immediate successor.
    InOrder,
    /// Newer packet with this many intervening sequence numbers missing.
    Gap(u8),
    /// Already observed.
    Duplicate,
    /// Older packet under the half-range rule.
    Stale,
}

impl SequenceStatus {
    /// Whether the packet advances or bypasses sequencing.
    pub const fn accepted(self) -> bool {
        !matches!(self, Self::Duplicate | Self::Stale)
    }
}

impl Sequence {
    /// Start without a previous packet.
    pub const fn new() -> Self {
        Self { last: 0 }
    }

    /// Accept forward steps of 1 through 127 on the 1..=255 ring.
    /// Duplicates and stale packets leave state unchanged.
    pub fn observe(&mut self, next: u8) -> SequenceStatus {
        let result = if next == 0 {
            SequenceStatus::Disabled
        } else if self.last == 0 {
            SequenceStatus::InOrder
        } else {
            let step = (u16::from(next) + 255 - u16::from(self.last)) % 255;
            match step {
                0 => return SequenceStatus::Duplicate,
                1 => SequenceStatus::InOrder,
                2..=127 => SequenceStatus::Gap(step as u8 - 1),
                _ => return SequenceStatus::Stale,
            }
        };
        self.last = next;
        result
    }
}
