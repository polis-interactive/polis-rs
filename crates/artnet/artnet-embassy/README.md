# polis-artnet-embassy

Allocation-free `no_std` UDP reception, poll replies and diagnostics. Supply
an Embassy IPv4 UDP socket bound to `protocol::PORT` (6454). The caller
owns the network runner, packet queues and output storage. Allow 530 bytes
and one metadata entry per maximum-sized datagram in each queue. Size RX
for bursts across all subscribed universes.

```rust
use embassy_net::{IpEndpoint, udp::UdpSocket};
use polis_artnet_embassy::{receive, send_diagnostic, protocol::{ArtDiagData, Packet}};

# async fn example(socket: &mut UdpSocket<'_>, diagnostic_peer: IpEndpoint) {
let result = receive(socket, |packet, _source| match packet {
    Packet::Dmx(frame) if frame.universe() == 7 =>
        frame.channels(1, 2).map(|pair| (pair[0], pair[1])),
    _ => None,
}).await;
if let Ok(Some((cold, warm))) = result {
    // Use the two levels here, after the socket borrow has ended.
    # let _ = (cold, warm);
}
let report = ArtDiagData::new(0x40, 0, "Signal restored").unwrap();
send_diagnostic(socket, report, diagnostic_peer).await.unwrap();
# }
```

`receive` borrows the queued datagram directly. Keep its callback short and
avoid re-entering the network stack. Return owned values or update caller
storage before awaiting further I/O. Send diagnostics to an explicitly
selected peer and rate-limit them in the application.

For `Packet::Poll(poll)`, return the owned poll and source endpoint from
the callback. Call `send_poll_reply(socket, poll, reply, source)` after the
borrow ends. The helper checks the target range and encodes a matching
reply directly in the socket TX queue. The application schedules replies.

## CCT example

[`examples/cct.rs`](examples/cct.rs) receives ArtDmx through `polis-w5500` and
drives 60 tunable-white ICs through `PioWs2813`. The W5500 runner, Embassy
network stack and UDP receiver run concurrently. The `link-check` feature
enables the example's hardware dependencies.

| Signal | Pico / Pico 2 GPIO |
| --- | --- |
| W5500 SCK, MOSI, MISO | GP18, GP19, GP16 |
| W5500 CS, INT, RESET | GP17, GP20, GP21 |
| Strip data | GP2 |

SPI0 runs at 8 MHz with DMA channels 1 and 2. The strip uses PIO0 SM0 and
DMA channel 0. Use a W5500 module with 3.3 V-compatible logic, connect INT
and RESET, and share ground with the Pico. Use a level shifter as required
by the strip.

Connect the W5500 to a network with a DHCPv4 server. The example uses
`polis-id` to derive a stable local MAC from the Pico flash UID or Pico 2
OTP chip ID. Locate the Pico with ArtPoll or read its address over RTT.
The example waits for DHCP without a static fallback.

The example advertises the current lease, MAC and configured output universe
on the same socket as ArtDmx. It queues four pending polls and randomizes
each reply delay between zero and one second. DMX processing continues
during that delay. A full queue or busy transmitter can drop a reply.
The example leaves OEM and ESTA codes at zero.

Unicast ArtDmx to the Pico's leased address on UDP port 6454. Send universe 0,
channels 1–120 in cold/warm pairs. Any sender can drive the strip without
polling first. The latest complete matching frame wins. A change of source IP,
UDP port or physical input resets sequence tracking. Concurrent senders can
alternate control of the strip. The example does not merge their levels.

`examples/support/mod.rs` packs each borrowed pair of ArtDmx channels directly
into the pending DMA frame with `pack_cct`. Each IC receives cold, warm, then
zero. Two 60-word buffers occupy 480 bytes in total. The example swaps
references and calls `write_packed` on the active buffer. It keeps that buffer
immutable through reset while accepting and counting replacements of the
pending frame. For multiple universes dispatch from a single socket reader and
maintain independent route state.
Kelvin conversion, calibration and signal-loss policy belong to the application.

Run `cargo test -p polis-artnet-embassy` for two-stack UDP and slow-output tests.
Run `python3 tools/check.py build --platform all --package polis-artnet-embassy`
to build and link the example for Pico and Pico 2. Physical Ethernet and
LED timing require hardware validation.

See PROVENANCE.md and LICENSE-MIT. Art-Net™ Designed by and Copyright Artistic Licence.
