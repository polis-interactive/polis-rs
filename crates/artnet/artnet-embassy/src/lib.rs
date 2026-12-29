#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

use embassy_net::{
    IpEndpoint,
    udp::{SendError, UdpSocket},
};
pub use polis_artnet_protocol as protocol;
use protocol::{ArtDiagData, ArtPoll, ArtPollReply, Error, Packet};

/// Process one datagram directly in the socket's receive buffer.
/// Return an owned result. Finish all stack access and async work outside
/// this synchronous callback, which runs while the stack is borrowed.
pub async fn receive<R>(
    socket: &mut UdpSocket<'_>,
    handle: impl FnOnce(Packet<'_>, IpEndpoint) -> R,
) -> Result<R, Error> {
    socket
        .recv_from_with(|bytes, meta| {
            Packet::decode(bytes).map(|packet| handle(packet, meta.endpoint))
        })
        .await
}

/// Queue one diagnostic directly in the socket's transmit buffer.
/// The caller selects its destination and controls the reporting rate.
pub async fn send_diagnostic(
    socket: &mut UdpSocket<'_>,
    diagnostic: ArtDiagData<'_>,
    destination: IpEndpoint,
) -> Result<(), SendError> {
    send(socket, Packet::DiagData(diagnostic), destination).await
}

/// Unicast a reply to the poll source directly from the socket's transmit buffer.
/// Returns false for a nonmatching target. Call after [receive] releases the stack.
pub async fn send_poll_reply(
    socket: &mut UdpSocket<'_>,
    poll: ArtPoll,
    reply: ArtPollReply<'_>,
    source: IpEndpoint,
) -> Result<bool, SendError> {
    if !poll.matches(&reply) {
        return Ok(false);
    }
    send(socket, Packet::PollReply(reply), source).await?;
    Ok(true)
}

async fn send(
    socket: &mut UdpSocket<'_>,
    packet: Packet<'_>,
    destination: IpEndpoint,
) -> Result<(), SendError> {
    socket
        .send_to_with(packet.wire_len(), destination, |wire| {
            let len = packet
                .encode(wire)
                .expect("reserved exact packet length")
                .len();
            (len, ())
        })
        .await
}
