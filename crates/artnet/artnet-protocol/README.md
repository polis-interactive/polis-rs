# polis-artnet-protocol

Allocation-free `no_std` codecs for [ArtPoll, ArtPollReply, ArtDmx and ArtDiagData](https://art-net.org.uk/downloads/art-net.pdf).
Each UDP datagram carries one Art-Net packet. Use the Tokio or Embassy
adapter for async I/O, or use this package directly with any UDP stack.

```rust
use polis_artnet_protocol::{ArtDmx, Packet, MAX_PACKET_LEN};

let levels = ArtDmx::new(0x1234, 1, &[0, 96, 48, 48])?;
let mut wire = [0; MAX_PACKET_LEN];
let bytes = Packet::Dmx(levels).encode(&mut wire)?;
if let Packet::Dmx(frame) = Packet::decode(bytes)? {
    // Fixture on channels 3 and 4, borrowed from the datagram.
    assert_eq!(frame.channels(3, 2), Some(&[48, 48][..]));
}
# Ok::<(), polis_artnet_protocol::Error>(())
```

## Wire contract

All four datagrams fit in 530 bytes. Versioned packets use revision 14
and accept newer revisions with the same layout. ArtDmx and ArtDiagData
require an exact payload length. Polls and replies allow extension bytes.

- `ArtPoll::default()` polls the whole network. `ArtPoll::targeted(low, high)`
  selects an inclusive range of Port-Addresses. Polls encode to 22 bytes
  and decode from 14 bytes, with missing fields treated as zero.
- `ArtPollReply` encodes to 239 bytes and accepts replies from 207 bytes.
  The IP address immediately follows the opcode. Names and the report
  borrow the datagram. The codec retains discovery fields and zeroes
  unsupported status and extension fields on encoding.
- Each reply describes four port positions sharing a Net and Sub-Net.
  Use `add_port(None, Some(universe))` for a fixture receiving DMX.
  Advertise additional groups with separate bind indices. `inputs()` and
  `outputs()` reconstruct complete 15-bit addresses, including universe zero.
- `ArtDmx` uses a zero-based 15-bit Port-Address and 2 to 512 slots in even
  counts. Pad odd fixture layouts on the sender. Channel numbers start at 1.
- `ArtDiagData` carries a priority byte, logical port and up to 511 ASCII
  bytes. The codec adds and removes the final NUL and rejects embedded NULs.
- `Sequence` is optional. Keep one per source, physical input and universe.
  Check fixture coverage before advancing it. Zero disables sequencing.
  Reset on source change or timeout. The half-range rule cannot distinguish
  a restart or long gap from an old packet.

The caller owns routing, timing, diagnostic subscriptions and output
buffering. Source merging and cross-universe synchronization are outside
this subset. Set the product's assigned OEM and ESTA codes for deployment.
The constructors leave both fields at zero.

Run `cargo test -p polis-artnet-protocol` for wire fixtures and boundary tests.
See PROVENANCE.md and LICENSE-MIT. Art-Net™ Designed by and Copyright Artistic Licence.
