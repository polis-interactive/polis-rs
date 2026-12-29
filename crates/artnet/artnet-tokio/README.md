# polis-artnet-tokio

Use one caller-bound UDP socket for ArtPoll, ArtPollReply, ArtDmx and
ArtDiagData. Art-Net discovery is independent of Polis discovery.
The adapter re-exports the codec as `protocol`.

The controller sends a directed broadcast for the chosen interface.
`send_poll` enables broadcast on the socket. Keep one receive loop so
diagnostics, polls and replies reach the same dispatcher. This example
uses Tokio's macros and time features for scheduling.

```no_run
use polis_artnet_tokio::{
    protocol::{ArtPoll, ArtPollReply, Packet, PORT},
    receive, send_poll, send_poll_reply, RECEIVE_CAPACITY,
};
use tokio::{net::UdpSocket, time::{interval, Duration, MissedTickBehavior}};

# async fn example(mut controller: ArtPollReply<'_>) -> std::io::Result<()> {
controller.style = 1;
let socket = UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT)).await?;
let broadcast = ([192, 0, 2, 255], PORT).into(); // Example /24 network.
let mut timer = interval(Duration::from_millis(2500));
timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
let mut buffer = [0; RECEIVE_CAPACITY];
loop {
    tokio::select! {
        _ = timer.tick() => send_poll(&socket, ArtPoll::default(), broadcast).await?,
        result = receive(&socket, &mut buffer) => match result {
            Ok((Packet::PollReply(node), _)) => {
                for universe in node.subscriptions() {
                    println!("{} subscribes to {universe}", node.ip);
                }
            }
            Ok((Packet::Poll(poll), peer)) => {
                send_poll_reply(&socket, poll, controller, peer).await?;
            }
            Ok((Packet::DiagData(report), peer)) => println!("{peer} {}", report.text()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => continue,
            Err(e) => return Err(e),
        }
    }
}
# }
```

Follow the [Art-Net 4 polling rules](https://art-net.org.uk/downloads/art-net.pdf).
Poll every 2.5 to 3 seconds, answer received polls including the controller's
own, and allow three seconds for responses. On larger networks schedule
unicast replies with up to one second of random delay. The application
supplies the controller identity and maintains subscriber lifetimes. Track
bind indices separately when a device sends multiple replies from one IP.

Use `send(&socket, Packet::Dmx(frame), destination)` to unicast levels to
subscribers on port 6454. Pace frames independently of discovery. Each
`receive` consumes one datagram. The extra byte in `RECEIVE_CAPACITY` lets
the adapter detect oversized datagrams on platforms that truncate them.

Run `cargo test -p polis-artnet-tokio` for UDP loopback coverage.
See PROVENANCE.md and LICENSE-MIT. Art-Net™ Designed by and Copyright Artistic Licence.
