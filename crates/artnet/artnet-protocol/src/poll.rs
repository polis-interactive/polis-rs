use core::net::Ipv4Addr;

use super::{Error, PORT};

pub(super) const POLL: u16 = 0x2000;
pub(super) const REPLY: u16 = 0x2100;
pub(super) const POLL_LEN: usize = 22;
pub(super) const REPLY_LEN: usize = 239;
const TARGETED: u8 = 1 << 5;

/// Controller poll. The default requests replies from every node, without diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArtPoll {
    /// ArtPoll Flags. Bits 2 and 3 request diagnostics and unicast routing.
    pub flags: u8,
    /// Minimum diagnostic priority when diagnostics are requested.
    pub diagnostic_priority: u8,
    /// Inclusive upper Port-Address when flag bit 5 is set.
    pub top: u16,
    /// Inclusive lower Port-Address when flag bit 5 is set.
    pub bottom: u16,
    /// Controller manufacturer's ESTA code.
    pub esta: u16,
    /// Controller product's OEM code.
    pub oem: u16,
}

impl ArtPoll {
    /// Request replies only from subscribers in an inclusive 15-bit range.
    pub fn targeted(bottom: u16, top: u16) -> Result<Self, Error> {
        if bottom > top || top > 0x7fff {
            return Err(Error::InvalidUniverse);
        }
        Ok(Self {
            flags: TARGETED,
            bottom,
            top,
            ..Self::default()
        })
    }

    /// Whether the requested range includes a specific Port-Address.
    pub fn includes(&self, address: u16) -> bool {
        self.flags & TARGETED == 0 || (self.bottom..=self.top).contains(&address)
    }

    /// Whether this poll requests a reply from the advertised port group.
    pub fn matches(&self, reply: &ArtPollReply<'_>) -> bool {
        self.flags & TARGETED == 0 || reply.subscriptions().any(|address| self.includes(address))
    }

    pub(super) fn decode(wire: &[u8]) -> Result<Self, Error> {
        if wire.len() < 14 {
            return Err(Error::Truncated);
        }
        // Older revisions omit the tail. Even a partially present word is zero-extended.
        let word = |i| u16::from_be_bytes([byte(wire, i), byte(wire, i + 1)]);
        Ok(Self {
            flags: wire[12] & 0x3e,
            diagnostic_priority: wire[13],
            top: word(14),
            bottom: word(16),
            esta: word(18),
            oem: word(20),
        })
    }

    pub(super) fn encode(&self, wire: &mut [u8]) {
        wire[12] = self.flags & 0x3e;
        wire[13] = self.diagnostic_priority;
        wire[14..16].copy_from_slice(&self.top.to_be_bytes());
        wire[16..18].copy_from_slice(&self.bottom.to_be_bytes());
        wire[18..20].copy_from_slice(&self.esta.to_be_bytes());
        wire[20..22].copy_from_slice(&self.oem.to_be_bytes());
    }
}

fn byte(wire: &[u8], index: usize) -> u8 {
    wire.get(index).copied().unwrap_or(0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Port {
    kind: u8,
    input: u8,
    output: u8,
    good_input: u8,
    good_output_a: u8,
    good_output_b: u8,
}

/// Discovery fields of one ArtPollReply. Each group shares a Net and Sub-Net.
/// Advertise additional groups with separate bind indices on the same device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtPollReply<'a> {
    /// Node IPv4 address.
    pub ip: Ipv4Addr,
    /// Ethernet MAC, or zero if unknown.
    pub mac: [u8; 6],
    /// Firmware revision.
    pub firmware: u16,
    /// Product OEM code.
    pub oem: u16,
    /// Manufacturer ESTA code.
    pub esta: u16,
    /// Equipment style, e.g. 0 for a node or 1 for a controller.
    pub style: u8,
    /// Root device address for bound nodes.
    pub bind_ip: Ipv4Addr,
    /// Position within a bound device. Zero and one both identify the root.
    pub bind_index: u8,
    /// Status2 flags, including 15-bit addressing and DHCP capability and use.
    pub status2: u8,
    port_name: &'a [u8],
    long_name: &'a [u8],
    report: &'a [u8],
    base: u16,
    count: u8,
    ports: [Port; 4],
}

impl<'a> ArtPollReply<'a> {
    /// Create a root node with no ports. Supply assigned OEM and ESTA codes
    /// for the product before sending. Names allow 17 and 63 bytes respectively.
    pub fn new(
        ip: Ipv4Addr,
        mac: [u8; 6],
        port_name: &'a str,
        long_name: &'a str,
    ) -> Result<Self, Error> {
        Ok(Self {
            ip,
            mac,
            firmware: 0,
            oem: 0,
            esta: 0,
            style: 0,
            bind_ip: ip,
            bind_index: 1,
            status2: 0x08,
            port_name: checked_text(port_name, 17)?,
            long_name: checked_text(long_name, 63)?,
            report: &[],
            base: 0,
            count: 0,
            ports: [Port::default(); 4],
        })
    }

    /// Set a formatted NodeReport including its status code and reply counter.
    pub fn set_report(&mut self, report: &'a str) -> Result<(), Error> {
        self.report = checked_text(report, 63)?;
        Ok(())
    }

    /// Port name bytes up to the first NUL. Field devices may use non-UTF-8 names.
    pub fn port_name(&self) -> &'a [u8] {
        self.port_name
    }

    /// Long device name without padding.
    pub fn long_name(&self) -> &'a [u8] {
        self.long_name
    }

    /// Node status report without padding.
    pub fn report(&self) -> &'a [u8] {
        self.report
    }

    /// Append a DMX port with input, output or both. Each reply describes
    /// four port positions sharing the high 11 bits of the Port-Address.
    pub fn add_port(&mut self, input: Option<u16>, output: Option<u16>) -> Result<(), Error> {
        let address = input.or(output).ok_or(Error::InvalidUniverse)?;
        let base = address & 0xfff0;
        if address > 0x7fff
            || output.is_some_and(|out| out & 0xfff0 != base)
            || (self.count != 0 && base != self.base)
        {
            return Err(Error::InvalidUniverse);
        }
        let port = self
            .ports
            .get_mut(self.count as usize)
            .ok_or(Error::InvalidLength)?;
        *port = Port::default();
        self.base = base;
        if let Some(input) = input {
            port.kind |= 0x40;
            port.input = input as u8 & 15;
        }
        if let Some(output) = output {
            port.kind |= 0x80;
            port.output = output as u8 & 15;
            port.good_output_b = 0xb0; // No RDM or background discovery.
        }
        self.count += 1;
        Ok(())
    }

    /// Full Port-Addresses feeding Art-Net from this node.
    pub fn inputs(&self) -> impl Iterator<Item = u16> + '_ {
        self.ports[..self.count as usize]
            .iter()
            .filter(|p| p.kind & 0x40 != 0 && p.good_input & 0x09 == 0)
            .map(|p| self.base | u16::from(p.input & 15))
    }

    /// Full Port-Addresses receiving Art-Net at this node.
    pub fn outputs(&self) -> impl Iterator<Item = u16> + '_ {
        self.ports[..self.count as usize]
            .iter()
            .filter(|p| p.kind & 0x80 != 0 && p.good_output_a & 1 == 0)
            .map(|p| self.base | u16::from(p.output & 15))
    }

    /// Port-Addresses advertised for ArtDmx subscription, in input then output
    /// order. Multiple ports can subscribe to the same address.
    pub fn subscriptions(&self) -> impl Iterator<Item = u16> + '_ {
        self.inputs().chain(self.outputs())
    }

    pub(super) fn decode(wire: &'a [u8]) -> Result<Self, Error> {
        if wire.len() < 207 {
            return Err(Error::Truncated);
        }
        let count = u16::from_be_bytes([wire[172], wire[173]]);
        if count > 4 {
            return Err(Error::InvalidLength);
        }
        Ok(Self {
            ip: Ipv4Addr::new(wire[10], wire[11], wire[12], wire[13]),
            mac: wire[201..207].try_into().unwrap(),
            firmware: u16::from_be_bytes([wire[16], wire[17]]),
            oem: u16::from_be_bytes([wire[20], wire[21]]),
            esta: u16::from_le_bytes([wire[24], wire[25]]),
            port_name: read_text(&wire[26..44]),
            long_name: read_text(&wire[44..108]),
            report: read_text(&wire[108..172]),
            style: wire[200],
            bind_ip: Ipv4Addr::from(core::array::from_fn::<_, 4, _>(|i| byte(wire, 207 + i))),
            bind_index: byte(wire, 211),
            status2: byte(wire, 212),
            base: (u16::from(wire[18] & 127) << 8) | (u16::from(wire[19] & 15) << 4),
            count: count as u8,
            ports: core::array::from_fn(|i| Port {
                kind: wire[174 + i],
                good_input: wire[178 + i],
                good_output_a: wire[182 + i],
                input: wire[186 + i],
                output: wire[190 + i],
                good_output_b: byte(wire, 213 + i),
            }),
        })
    }

    pub(super) fn encode(&self, wire: &mut [u8]) {
        wire[10..].fill(0);
        wire[10..14].copy_from_slice(&self.ip.octets());
        wire[14..16].copy_from_slice(&PORT.to_le_bytes());
        wire[16..18].copy_from_slice(&self.firmware.to_be_bytes());
        wire[18] = (self.base >> 8) as u8;
        wire[19] = (self.base >> 4) as u8 & 15;
        wire[20..22].copy_from_slice(&self.oem.to_be_bytes());
        wire[24..26].copy_from_slice(&self.esta.to_le_bytes());
        wire[26..26 + self.port_name.len()].copy_from_slice(self.port_name);
        wire[44..44 + self.long_name.len()].copy_from_slice(self.long_name);
        wire[108..108 + self.report.len()].copy_from_slice(self.report);
        wire[173] = self.count;
        for (i, port) in self.ports.iter().enumerate() {
            wire[174 + i] = port.kind;
            wire[178 + i] = port.good_input;
            wire[182 + i] = port.good_output_a;
            wire[186 + i] = port.input;
            wire[190 + i] = port.output;
            wire[213 + i] = port.good_output_b;
        }
        wire[200] = self.style;
        wire[201..207].copy_from_slice(&self.mac);
        wire[207..211].copy_from_slice(&self.bind_ip.octets());
        wire[211] = self.bind_index;
        wire[212] = self.status2;
    }
}

fn checked_text(text: &str, max: usize) -> Result<&[u8], Error> {
    if text.len() > max {
        return Err(Error::InvalidLength);
    }
    if text.as_bytes().contains(&0) {
        return Err(Error::InvalidText);
    }
    Ok(text.as_bytes())
}

fn read_text(field: &[u8]) -> &[u8] {
    field.split(|&b| b == 0).next().unwrap_or_default()
}
