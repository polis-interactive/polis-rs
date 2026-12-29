#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

pub use polis_artnet_protocol as protocol;
use protocol::{ArtPoll, ArtPollReply, MAX_PACKET_LEN, Packet};
use std::{io, net::SocketAddr};
use tokio::net::UdpSocket;

/// One extra byte prevents silent acceptance of an oversized, truncated datagram.
pub const RECEIVE_CAPACITY: usize = MAX_PACKET_LEN + 1;

/// Send one validated datagram to a caller-selected destination.
pub async fn send(
    socket: &UdpSocket,
    packet: Packet<'_>,
    destination: SocketAddr,
) -> io::Result<()> {
    let mut bytes = [0; MAX_PACKET_LEN];
    let wire = packet.encode(&mut bytes).expect("maximum packet capacity");
    if socket.send_to(wire, destination).await? != wire.len() {
        return Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "partial Art-Net datagram",
        ));
    }
    Ok(())
}

/// Enable UDP broadcast and send a poll to the interface's directed broadcast
/// address on port 6454, or to a specific node for a targeted poll.
/// Keep using [receive] for all replies, diagnostics and other traffic.
pub async fn send_poll(
    socket: &UdpSocket,
    poll: ArtPoll,
    destination: SocketAddr,
) -> io::Result<()> {
    socket.set_broadcast(true)?;
    send(socket, Packet::Poll(poll), destination).await
}

/// Unicast a reply to the poll source. Returns false for a nonmatching target.
pub async fn send_poll_reply(
    socket: &UdpSocket,
    poll: ArtPoll,
    reply: ArtPollReply<'_>,
    source: SocketAddr,
) -> io::Result<bool> {
    if !poll.matches(&reply) {
        return Ok(false);
    }
    send(socket, Packet::PollReply(reply), source).await?;
    Ok(true)
}

/// Read one datagram and borrow its payload from caller storage.
/// Malformed or unsupported packets return `InvalidData` with the codec error.
pub async fn receive<'a>(
    socket: &UdpSocket,
    storage: &'a mut [u8; RECEIVE_CAPACITY],
) -> io::Result<(Packet<'a>, SocketAddr)> {
    let (len, source) = socket.recv_from(storage).await?;
    if len > MAX_PACKET_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            protocol::Error::InvalidLength,
        ));
    }
    let packet = Packet::decode(&storage[..len])
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok((packet, source))
}
