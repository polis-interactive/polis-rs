use polis_artnet_protocol::{
    ArtDiagData, ArtDmx, Error, MAX_PACKET_LEN, Packet, Sequence, SequenceStatus::*,
};

const DMX: &[u8] = b"Art-Net\0\x00\x50\x00\x0e\xff\x03\xab\x12\x00\x04\x01\x02\x03\x04";
const DIAG: &[u8] = b"Art-Net\0\x00\x23\x00\x0e\x00\x40\x02\x00\x00\x03OK\0";

#[test]
fn fixed_datagrams_match_in_both_directions() {
    let mut dmx = ArtDmx::new(0x12ab, 255, &[1, 2, 3, 4]).unwrap();
    dmx.physical = 3;
    let diag = ArtDiagData::new(0x40, 2, "OK").unwrap();
    for (wire, packet) in [(DMX, Packet::Dmx(dmx)), (DIAG, Packet::DiagData(diag))] {
        assert_eq!(Packet::decode(wire), Ok(packet));
        let mut buf = [0xa5; MAX_PACKET_LEN];
        assert_eq!(packet.encode(&mut buf), Ok(wire));
        assert_eq!(buf[wire.len()], 0xa5);
        assert_eq!(packet.wire_len(), wire.len());
        for len in 0..wire.len() {
            assert_eq!(Packet::decode(&wire[..len]), Err(Error::Truncated));
        }
        assert_eq!(
            Packet::decode(&buf[..wire.len() + 1]),
            Err(Error::InvalidLength)
        );
        let mut short = [0x7f; 19];
        assert_eq!(packet.encode(&mut short), Err(Error::BufferTooSmall));
        assert_eq!(short, [0x7f; 19]);
    }
}

#[test]
fn fixture_views_borrow_validated_channels() {
    let Packet::Dmx(dmx) = Packet::decode(DMX).unwrap() else {
        panic!()
    };
    assert_eq!(dmx.universe(), 0x12ab);
    assert_eq!(dmx.slots().as_ptr(), DMX[18..].as_ptr());
    assert_eq!(dmx.channels(3, 2).unwrap(), [3, 4]);
    for (first, count) in [(0, 1), (1, 0), (2, 4), (usize::MAX, 3), (4, usize::MAX)] {
        assert!(dmx.channels(first, count).is_none());
    }
    let Packet::DiagData(diag) = Packet::decode(DIAG).unwrap() else {
        panic!()
    };
    assert_eq!(diag.text().as_ptr(), DIAG[18..].as_ptr());
}

#[test]
fn limits_and_malformed_packets() {
    let mut buf = [0; MAX_PACKET_LEN];
    let text = "a".repeat(511);
    for packet in [
        Packet::Dmx(ArtDmx::new(0x7fff, 0, &[42; 512]).unwrap()),
        Packet::DiagData(ArtDiagData::new(0x80, 0, &text).unwrap()),
    ] {
        assert_eq!(packet.encode(&mut buf).unwrap().len(), MAX_PACKET_LEN);
        assert_eq!(Packet::decode(&buf), Ok(packet));
    }
    for len in [0, 1, 3, 511, 513, 514] {
        assert_eq!(
            ArtDmx::new(0, 0, &[0; 514][..len]),
            Err(Error::InvalidLength)
        );
    }
    assert_eq!(
        ArtDiagData::new(0, 0, &"a".repeat(512)),
        Err(Error::InvalidLength)
    );
    for text in ["x\0y", "°C"] {
        assert_eq!(ArtDiagData::new(0, 0, text), Err(Error::InvalidText));
    }
    for (wire, offset, value, error) in [
        (DMX, 7, 1, Error::InvalidId),
        (DMX, 9, 0x24, Error::UnsupportedOpcode(0x2400)),
        (DMX, 11, 13, Error::OldVersion(13)),
        (DMX, 15, 0x80, Error::InvalidUniverse),
        (DMX, 17, 5, Error::Truncated),
        (DIAG, 20, 1, Error::InvalidText),
        (DIAG, 18, 0, Error::InvalidText),
        (DIAG, 18, 255, Error::InvalidText),
    ] {
        let mut bytes = wire.to_vec();
        bytes[offset] = value;
        assert_eq!(Packet::decode(&bytes), Err(error));
    }
}

#[test]
fn independent_routes_handle_gaps_wrap_and_restart() {
    let mut routes = [Sequence::new(); 4];
    for route in &mut routes {
        assert_eq!(route.observe(255), InOrder);
        assert_eq!(route.observe(1), InOrder);
        assert_eq!(route.observe(1), Duplicate);
        assert!(!route.observe(255).accepted());
        assert_eq!(route.observe(4), Gap(2));
        assert_eq!(route.observe(3), Stale);
        assert_eq!(route.observe(5), InOrder);
        assert_eq!(route.observe(0), Disabled);
        assert_eq!(route.observe(200), InOrder);
        assert_eq!(route.observe(72), Gap(126));
        assert_eq!(route.observe(200), Stale);
    }
}
