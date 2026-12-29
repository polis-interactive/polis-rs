use embassy_net::{
    Config, IpAddress, IpEndpoint, Ipv4Address, Ipv4Cidr, StackResources, StaticConfigV4,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_net_driver_channel::{
    RxRunner, State, TxRunner,
    driver::{HardwareAddress, LinkState},
};
use polis_artnet_embassy::{
    protocol::{ArtDiagData, ArtDmx, ArtPoll, Error, MAX_PACKET_LEN, PORT, Packet},
    receive, send_diagnostic,
};

#[path = "../examples/support/mod.rs"]
mod support;

fn config(last: u8) -> Config {
    Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(Ipv4Address::new(192, 168, 1, last), 24),
        gateway: None,
        dns_servers: Default::default(),
    })
}

async fn forward(mut from: TxRunner<'_, 1536>, mut to: RxRunner<'_, 1536>) {
    loop {
        let packet = from.tx_buf().await;
        let len = packet.len();
        to.rx_buf().await[..len].copy_from_slice(packet);
        to.rx_done(len);
        from.tx_done();
    }
}

#[test]
fn only_complete_matching_frames_switch_the_sequence_source() {
    let a = IpEndpoint::new(IpAddress::v4(192, 0, 2, 1), PORT);
    let b = IpEndpoint::new(IpAddress::v4(192, 0, 2, 2), PORT);
    let c = IpEndpoint::new(b.addr, 40001);
    let mut fixture = support::Fixture::new(7, 1);
    let mut words = [0; 2];
    let first = Packet::Dmx(ArtDmx::new(7, 80, &[10; 4]).unwrap());
    assert!(fixture.map(first, a, &mut words));
    let short = Packet::Dmx(ArtDmx::new(7, 1, &[20; 2]).unwrap());
    let other = Packet::Dmx(ArtDmx::new(8, 1, &[20; 4]).unwrap());
    assert!(!fixture.map(short, b, &mut words));
    assert!(!fixture.map(other, b, &mut words));
    assert!(!fixture.map(first, a, &mut words));
    assert_eq!(words, [0x0a0a_0000; 2]);

    let mut next = ArtDmx::new(7, 1, &[20; 4]).unwrap();
    assert!(!fixture.map(Packet::Dmx(next), a, &mut words));
    assert!(fixture.map(Packet::Dmx(next), b, &mut words));
    assert_eq!(words, [0x1414_0000; 2]);
    assert!(!fixture.map(Packet::Dmx(next), b, &mut words));
    assert!(fixture.map(Packet::Dmx(next), c, &mut words));
    next.physical = 3;
    assert!(fixture.map(Packet::Dmx(next), c, &mut words));
    assert!(!fixture.map(Packet::Dmx(next), c, &mut words));
}

#[tokio::test]
async fn polling_lighting_and_diagnostics_over_embassy_udp() {
    // Two real Embassy/smoltcp stacks joined by an in-memory Ethernet cable.
    let mut a_state = State::<1536, 4, 4>::new();
    let mut b_state = State::<1536, 4, 4>::new();
    let (mut a_channel, a_driver) = embassy_net_driver_channel::new(
        &mut a_state,
        HardwareAddress::Ethernet([2, 0, 0, 0, 0, 1]),
    );
    let (mut b_channel, b_driver) = embassy_net_driver_channel::new(
        &mut b_state,
        HardwareAddress::Ethernet([2, 0, 0, 0, 0, 2]),
    );
    a_channel.set_link_state(LinkState::Up);
    b_channel.set_link_state(LinkState::Up);
    let (_, a_rx, a_tx) = a_channel.split();
    let (_, b_rx, b_tx) = b_channel.split();
    let mut a_resources = StackResources::<2>::new();
    let mut b_resources = StackResources::<2>::new();
    let (a_stack, mut a_runner) = embassy_net::new(a_driver, config(1), &mut a_resources, 1);
    let (b_stack, mut b_runner) = embassy_net::new(b_driver, config(2), &mut b_resources, 2);
    let (mut a_rx_meta, mut a_tx_meta) = ([PacketMetadata::EMPTY; 4], [PacketMetadata::EMPTY; 4]);
    let (mut b_rx_meta, mut b_tx_meta) = ([PacketMetadata::EMPTY; 4], [PacketMetadata::EMPTY; 4]);
    let (mut a_rx_buf, mut a_tx_buf) = ([0; 1024], [0; 1024]);
    let (mut b_rx_buf, mut b_tx_buf) = ([0; 1024], [0; 1024]);
    let mut host = UdpSocket::new(
        a_stack,
        &mut a_rx_meta,
        &mut a_rx_buf,
        &mut a_tx_meta,
        &mut a_tx_buf,
    );
    let mut device = UdpSocket::new(
        b_stack,
        &mut b_rx_meta,
        &mut b_rx_buf,
        &mut b_tx_meta,
        &mut b_tx_buf,
    );
    host.bind(PORT).unwrap();
    device.bind(PORT).unwrap();
    let destination = IpEndpoint::new(IpAddress::v4(192, 168, 1, 2), PORT);
    let host_address = IpEndpoint::new(IpAddress::v4(192, 168, 1, 1), PORT);

    let scenario = async {
        let mut wire = [0; MAX_PACKET_LEN];
        host.send_to(b"short", destination).await.unwrap();
        assert_eq!(
            receive(&mut device, |_, _| panic!()).await,
            Err(Error::Truncated)
        );

        let levels = Packet::Dmx(ArtDmx::new(91, 1, &[23; 512]).unwrap());
        host.send_to(levels.encode(&mut wire).unwrap(), destination)
            .await
            .unwrap();
        let peer = receive(&mut device, |packet, peer| {
            assert_eq!(packet, levels);
            peer
        })
        .await
        .unwrap();
        assert_eq!(peer, host_address);
        let diagnostic = ArtDiagData::new(0x40, 3, "Signal restored").unwrap();
        send_diagnostic(&mut device, diagnostic, peer)
            .await
            .unwrap();
        let (len, meta) = host.recv_from(&mut wire).await.unwrap();
        assert_eq!(meta.endpoint, destination);
        assert_eq!(
            Packet::decode(&wire[..len]),
            Ok(Packet::DiagData(diagnostic))
        );

        let mut fixture = support::Fixture::new(91, 3);
        let mut frames = [[0u32; 2]; 2];
        let buffers = frames.each_ref().map(|words| words.as_ptr());
        let mut replacements = 0;
        let mut sent = Vec::new();
        let controller = async {
            let broadcast = IpEndpoint::new(IpAddress::v4(192, 168, 1, 255), PORT);
            // Discover the device before sending any lighting data.
            let poll = Packet::Poll(ArtPoll::default());
            host.send_to(poll.encode(&mut wire).unwrap(), broadcast)
                .await
                .unwrap();
            let (len, meta) = host.recv_from(&mut wire).await.unwrap();
            assert_eq!(meta.endpoint, destination);
            let Packet::PollReply(node) = Packet::decode(&wire[..len]).unwrap() else {
                panic!()
            };
            assert_eq!(node.ip, Ipv4Address::new(192, 168, 1, 2));
            assert_eq!(node.mac, [2, 0, 0, 0, 0, 2]);
            assert!(node.outputs().eq([91]));
            assert_eq!(node.report(), b"#0000 [0000] CCT");

            for (seq, slots) in [
                (1, &[0, 0, 10, 20, 255, 0][..]),
                (2, &[0, 0, 30, 40, 70, 80]),
                (3, &[0, 0, 50, 60, 0, 255]),
                (4, &[0, 0, 70, 80]), // Short frame must not overwrite the first pixel.
                (2, &[0, 0, 70, 80, 90, 100]),
            ] {
                let packet = Packet::Dmx(ArtDmx::new(91, seq, slots).unwrap());
                host.send_to(packet.encode(&mut wire).unwrap(), destination)
                    .await
                    .unwrap();
                if seq == 1 {
                    // The fixture must continue to process polls during a slow write.
                    let targeted = Packet::Poll(ArtPoll::targeted(91, 91).unwrap());
                    host.send_to(targeted.encode(&mut wire).unwrap(), destination)
                        .await
                        .unwrap();
                }
            }
            let (len, meta) = host.recv_from(&mut wire).await.unwrap();
            assert_eq!(meta.endpoint, destination);
            let Packet::PollReply(node) = Packet::decode(&wire[..len]).unwrap() else {
                panic!()
            };
            assert_eq!(node.report(), b"#0000 [0001] CCT");
        };
        // End the example loop after two writes via the mock's terminal error.
        let driver = support::drive(
            &mut device,
            &mut fixture,
            support::Responder::new(b_stack, [2, 0, 0, 0, 0, 2], || {
                embassy_time::Duration::from_millis(1)
            }),
            async |words| {
                // The output borrows the original arrays in alternating order.
                assert_eq!(words.as_ptr(), buffers[1 - sent.len()]);
                sent.push(*words);
                if sent.len() == 2 {
                    return Err(());
                }
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                assert_eq!(*words, sent[0]);
                Ok(())
            },
            &mut frames,
            &mut replacements,
        );
        let (result, ()) = tokio::join!(driver, controller);
        assert!(result.is_err());
        assert_eq!(
            sent,
            [[0x0a14_0000, 0xff00_0000], [0x323c_0000, 0x00ff_0000]]
        );
        assert_eq!(replacements, 1);
    };
    tokio::select! {
        _ = a_runner.run() => panic!("network runner stopped"),
        _ = b_runner.run() => panic!("network runner stopped"),
        _ = forward(a_tx, b_rx) => panic!("cable stopped"),
        _ = forward(b_tx, a_rx) => panic!("cable stopped"),
        result = tokio::time::timeout(std::time::Duration::from_secs(3), scenario) => result.unwrap(),
    }
}
