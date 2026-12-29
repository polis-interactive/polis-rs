//! One independently updated fixture. Dispatch by universe when multiple
//! fixtures share the socket.
use embassy_futures::select::{Either, select};
use embassy_net::{IpEndpoint, Stack, udp::UdpSocket};
use embassy_time::{Duration, Instant, Timer};
use polis_artnet_embassy::{
    protocol::{ArtPoll, ArtPollReply, Packet, Sequence},
    receive, send_poll_reply,
};
use polis_pio_ws2813::{CctWhite, pack_cct};

pub struct Fixture {
    universe: u16,
    first_channel: usize,
    last_source: Option<(IpEndpoint, u8)>,
    sequence: Sequence,
}

impl Fixture {
    pub fn new(universe: u16, first_channel: usize) -> Self {
        Self {
            universe,
            first_channel,
            last_source: None,
            sequence: Sequence::new(),
        }
    }

    pub fn map(&mut self, packet: Packet<'_>, source: IpEndpoint, pending: &mut [u32]) -> bool {
        let Packet::Dmx(dmx) = packet else {
            return false;
        };
        if dmx.universe() != self.universe {
            return false;
        }
        let Some(slots) = dmx.channels(self.first_channel, pending.len() * 2) else {
            return false;
        };
        // Only a complete update can switch streams. Each sender and physical
        // input has its own sequence space.
        let stream = (source, dmx.physical);
        if self.last_source != Some(stream) {
            self.last_source = Some(stream);
            self.sequence = Sequence::new();
        }
        if !self.sequence.observe(dmx.sequence).accepted() {
            return false;
        }
        for (word, &[cold, warm]) in pending.iter_mut().zip(slots.as_chunks::<2>().0) {
            *word = pack_cct(CctWhite { cold, warm });
        }
        true
    }
}

// Store only poll metadata across LED writes. A timer never holds the socket
// or delays the next DMX frame.
pub struct Responder<'a> {
    stack: Stack<'a>,
    mac: [u8; 6],
    delay: fn() -> Duration,
    pending: [Option<(Instant, IpEndpoint, ArtPoll)>; 4],
    counter: u16,
}

impl<'a> Responder<'a> {
    pub fn new(stack: Stack<'a>, mac: [u8; 6], delay: fn() -> Duration) -> Self {
        Self {
            stack,
            mac,
            delay,
            pending: [None; 4],
            counter: 0,
        }
    }

    async fn update(
        &mut self,
        socket: &mut UdpSocket<'_>,
        fixture: &mut Fixture,
        words: &mut [u32],
    ) -> bool {
        let next = self
            .pending
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| entry.map(|(at, _, _)| (at, i)))
            .min();
        let wait = async {
            let Some((at, index)) = next else {
                return core::future::pending().await;
            };
            if at > Instant::now() {
                Timer::at(at).await;
            }
            index
        };
        enum Event {
            Frame(bool),
            Poll(IpEndpoint, ArtPoll),
        }
        let incoming = receive(socket, |packet, peer| match packet {
            Packet::Poll(poll) => Event::Poll(peer, poll),
            _ => Event::Frame(fixture.map(packet, peer, words)),
        });
        match select(wait, incoming).await {
            Either::Second(Ok(Event::Frame(mapped))) => return mapped,
            Either::Second(Ok(Event::Poll(peer, poll))) => {
                if poll.includes(fixture.universe)
                    && let Some(slot) = self.pending.iter_mut().find(|slot| slot.is_none())
                {
                    *slot = Some((Instant::now() + (self.delay)(), peer, poll));
                }
            }
            Either::First(index) => self.respond(socket, index, fixture.universe).await,
            Either::Second(Err(_)) => {}
        }
        false
    }

    async fn respond(&mut self, socket: &mut UdpSocket<'_>, index: usize, universe: u16) {
        let (_, peer, poll) = self.pending[index].take().unwrap();
        let Some(config) = self.stack.config_v4() else {
            return;
        };
        // The example reserves one whole datagram for TX. Skip a busy queue
        // so a slow link cannot stall DMX reception.
        if !socket.may_send() {
            return;
        }
        let mut reply =
            ArtPollReply::new(config.address.address(), self.mac, "CCT", "Polis CCT").unwrap();
        reply.status2 |= 0x06; // DHCP capable and configured.
        reply.add_port(None, Some(universe)).unwrap();
        let mut report = *b"#0000 [0000] CCT";
        let mut count = self.counter;
        for digit in report[7..11].iter_mut().rev() {
            *digit += (count % 10) as u8;
            count /= 10;
        }
        reply
            .set_report(core::str::from_utf8(&report).unwrap())
            .unwrap();
        if let Ok(true) = send_poll_reply(socket, poll, reply, peer).await {
            self.counter = (self.counter + 1) % 10000;
        }
    }
}

/// Keep processing datagrams while the previous frame drains. The output
/// future is never cancelled to make room for a newer packet.
pub async fn drive<const N: usize, E>(
    socket: &mut UdpSocket<'_>,
    fixture: &mut Fixture,
    mut responder: Responder<'_>,
    mut write: impl AsyncFnMut(&[u32; N]) -> Result<(), E>,
    frames: &mut [[u32; N]; 2],
    replacements: &mut u32,
) -> Result<(), E> {
    let [mut active, mut pending] = frames.each_mut();
    let mut ready = false;
    loop {
        while !ready {
            ready = responder.update(socket, fixture, pending).await;
        }
        core::mem::swap(&mut active, &mut pending);
        ready = false;
        let drain = async {
            loop {
                if responder.update(socket, fixture, pending).await {
                    if ready {
                        *replacements = replacements.saturating_add(1);
                    }
                    ready = true;
                }
            }
        };
        let Either::First(result) = select(write(active), drain).await;
        result?;
    }
}
