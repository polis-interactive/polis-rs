use polis_artnet_protocol::{ArtPoll, ArtPollReply, Error, MAX_PACKET_LEN, Packet};
use std::net::Ipv4Addr;

const POLL: &[u8] = b"Art-Net\0\x00\x20\x00\x0e\x2c\x40\x12\xab\x12\x90\x01\x02\x03\x04";
const IP: Ipv4Addr = Ipv4Addr::new(2, 0, 1, 7);
const MAC: [u8; 6] = [2, 3, 4, 5, 6, 7];

#[test]
fn poll_uses_big_endian_bounds_and_accepts_legacy_and_future_lengths() {
    let mut poll = ArtPoll::targeted(0x1290, 0x12ab).unwrap();
    poll.flags |= 0x0c;
    poll.diagnostic_priority = 0x40;
    poll.esta = 0x0102;
    poll.oem = 0x0304;
    let mut buf = [0xa5; MAX_PACKET_LEN];
    assert_eq!(Packet::Poll(poll).encode(&mut buf), Ok(POLL));
    assert_eq!(Packet::decode(&buf[..24]), Ok(Packet::Poll(poll)));
    for len in 0..14 {
        assert_eq!(Packet::decode(&buf[..len]), Err(Error::Truncated));
    }
    buf[12] = 0;
    let Packet::Poll(old) = Packet::decode(&buf[..14]).unwrap() else {
        panic!()
    };
    assert_eq!(
        old,
        ArtPoll {
            diagnostic_priority: 0x40,
            ..Default::default()
        }
    );
    buf[11] = 13;
    assert_eq!(Packet::decode(&buf), Err(Error::OldVersion(13)));
    assert_eq!(ArtPoll::targeted(1, 0), Err(Error::InvalidUniverse));
    assert_eq!(ArtPoll::targeted(0, 0x8000), Err(Error::InvalidUniverse));
}

#[test]
fn reply_has_no_protocol_version_and_borrows_names() {
    let mut reply = ArtPollReply::new(IP, MAC, "CCT", "Polis CCT").unwrap();
    reply.firmware = 0x1234;
    reply.esta = 0x0102;
    reply.oem = 0x0304;
    reply.bind_index = 2;
    reply.status2 |= 6;
    reply.add_port(None, Some(0x12ab)).unwrap();
    reply.set_report("#0000 [0001] CCT").unwrap();
    let packet = Packet::PollReply(reply);
    let mut expected = [0; 239];
    expected[..16].copy_from_slice(b"Art-Net\0\x00\x21\x02\x00\x01\x07\x36\x19");
    expected[16..26].copy_from_slice(&[0x12, 0x34, 0x12, 10, 3, 4, 0, 0, 2, 1]);
    expected[26..29].copy_from_slice(b"CCT");
    expected[44..53].copy_from_slice(b"Polis CCT");
    expected[108..124].copy_from_slice(b"#0000 [0001] CCT");
    expected[173] = 1;
    expected[174] = 0x80;
    expected[190] = 11;
    expected[201..207].copy_from_slice(&MAC);
    expected[207..214].copy_from_slice(&[2, 0, 1, 7, 2, 14, 0xb0]);
    let mut buf = [0xa5; MAX_PACKET_LEN];
    assert_eq!(packet.encode(&mut buf).unwrap(), expected);
    assert_eq!(packet.wire_len(), expected.len());
    assert_eq!(Packet::decode(&buf[..240]), Ok(packet));
    for len in 0..207 {
        assert_eq!(Packet::decode(&buf[..len]), Err(Error::Truncated));
    }
    let Packet::PollReply(old) = Packet::decode(&buf[..207]).unwrap() else {
        panic!()
    };
    assert_eq!(old.port_name().as_ptr(), buf[26..].as_ptr());
    assert_eq!(old.long_name(), b"Polis CCT");
    assert_eq!(old.report(), b"#0000 [0001] CCT");
    assert_eq!(old.bind_ip, Ipv4Addr::UNSPECIFIED);
    assert_eq!(old.bind_index, 0);
    assert_eq!(old.status2, 0);
    assert!(old.outputs().eq([0x12ab]));
    buf[173] = 5;
    assert_eq!(Packet::decode(&buf), Err(Error::InvalidLength));
    let mut short = [0xa5; 238];
    assert_eq!(packet.encode(&mut short), Err(Error::BufferTooSmall));
    assert_eq!(short, [0xa5; 238]);
}

#[test]
fn targeted_polls_match_active_artnet_ports_including_zero() {
    let mut group = ArtPollReply::new(IP, MAC, "", "").unwrap();
    let zero = ArtPoll::targeted(0, 0).unwrap();
    assert!(ArtPoll::default().matches(&group));
    assert!(!zero.matches(&group));
    group.add_port(Some(7), None).unwrap();
    group.add_port(None, Some(0)).unwrap();
    group.add_port(Some(13), Some(15)).unwrap();
    assert!(group.inputs().eq([7, 13]));
    assert!(group.outputs().eq([0, 15]));
    assert!(zero.matches(&group));
    assert!(ArtPoll::targeted(7, 9).unwrap().matches(&group));
    assert!(ArtPoll::targeted(14, 15).unwrap().matches(&group));
    assert!(!ArtPoll::targeted(8, 12).unwrap().matches(&group));
    assert_eq!(group.add_port(Some(16), None), Err(Error::InvalidUniverse));
    assert_eq!(
        group.add_port(Some(0), Some(0x8000)),
        Err(Error::InvalidUniverse)
    );
    group.add_port(None, Some(8)).unwrap();
    assert_eq!(group.add_port(None, Some(9)), Err(Error::InvalidLength));
    let mut wire = [0; 239];
    Packet::PollReply(group).encode(&mut wire).unwrap();
    wire[178] = 8; // Disabled input
    wire[183] = 1; // sACN output
    let Packet::PollReply(decoded) = Packet::decode(&wire).unwrap() else {
        panic!()
    };
    assert!(!zero.matches(&decoded));
    assert!(decoded.inputs().eq([13]));
    assert!(decoded.outputs().eq([15, 8]));
    assert_eq!(
        ArtPollReply::new(IP, MAC, "a\0b", ""),
        Err(Error::InvalidText)
    );
    assert_eq!(
        ArtPollReply::new(IP, MAC, &"a".repeat(18), ""),
        Err(Error::InvalidLength)
    );
}
