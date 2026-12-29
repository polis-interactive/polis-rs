use polis_artnet_tokio::{
    RECEIVE_CAPACITY,
    protocol::{ArtDiagData, ArtDmx, MAX_PACKET_LEN, Packet},
    receive, send,
};
use tokio::{
    net::UdpSocket,
    time::{Duration, timeout},
};

#[tokio::test]
async fn unicast_levels_and_diagnostics_survive_bad_datagrams() {
    timeout(Duration::from_secs(3), async {
        let host = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let node = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let destination = node.local_addr().unwrap();
        let mut storage = [0; RECEIVE_CAPACITY];
        let mut oversized = [0; MAX_PACKET_LEN + 20];
        let full = Packet::Dmx(ArtDmx::new(0, 1, &[1; 512]).unwrap());
        full.encode(&mut oversized).unwrap();
        host.send_to(&oversized, destination).await.unwrap();
        assert_eq!(
            receive(&node, &mut storage).await.unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
        for universe in [0, 0x1234, 0x7fff] {
            let levels = Packet::Dmx(ArtDmx::new(universe, 1, &[7; 512]).unwrap());
            send(&host, levels, destination).await.unwrap();
            let (received, peer) = receive(&node, &mut storage).await.unwrap();
            assert_eq!(received, levels);
            assert_eq!(peer, host.local_addr().unwrap());
            let report = Packet::DiagData(ArtDiagData::new(0x10, 1, "Signal restored").unwrap());
            send(&node, report, peer).await.unwrap();
            assert_eq!(
                receive(&host, &mut storage).await.unwrap(),
                (report, destination)
            );
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn poll_and_unicast_reply_share_the_diagnostic_socket() {
    use polis_artnet_tokio::{
        protocol::{ArtPoll, ArtPollReply},
        send_poll, send_poll_reply,
    };
    timeout(Duration::from_secs(3), async {
        let host = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let node = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let destination = node.local_addr().unwrap();
        let mut storage = [0; RECEIVE_CAPACITY];
        let mut reply =
            ArtPollReply::new(std::net::Ipv4Addr::LOCALHOST, [2; 6], "CCT", "Test node").unwrap();
        reply.add_port(None, Some(0x7fff)).unwrap();
        for target in [0, 0x7fff] {
            let request = ArtPoll::targeted(target, target).unwrap();
            send_poll(&host, request, destination).await.unwrap();
            assert!(host.broadcast().unwrap());
            let (Packet::Poll(poll), peer) = receive(&node, &mut storage).await.unwrap() else {
                panic!()
            };
            assert_eq!(poll, request);
            assert_eq!(
                send_poll_reply(&node, poll, reply, peer).await.unwrap(),
                target == 0x7fff
            );
        }
        let diagnostic = Packet::DiagData(ArtDiagData::new(0x40, 0, "Ready").unwrap());
        send(&node, diagnostic, host.local_addr().unwrap())
            .await
            .unwrap();
        assert_eq!(
            receive(&host, &mut storage).await.unwrap(),
            (Packet::PollReply(reply), destination)
        );
        assert_eq!(
            receive(&host, &mut storage).await.unwrap(),
            (diagnostic, destination)
        );
    })
    .await
    .unwrap();
}
