use polis_id::Id;

#[test]
fn identity_preserves_discovery_bytes_and_has_a_stable_local_mac() {
    let bytes = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
    let id = Id::from_bytes(bytes);
    assert_eq!(id.to_u64(), 0x0123_4567_89ab_cdef);
    assert_eq!(Id::from_u64(id.to_u64()).to_bytes(), bytes);
    assert_eq!(id.to_string(), "0123456789abcdef");
    assert_eq!(id.local_mac(), [0x6e, 0xf3, 0x5c, 0x82, 0x3d, 0xc2]);
}

#[test]
fn all_input_bits_contribute_to_the_local_unicast_address() {
    let base = Id::from_u64(0).local_mac();
    for bit in 0..64 {
        let mac = Id::from_u64(1 << bit).local_mac();
        assert_eq!(mac[0] & 3, 2);
        assert_ne!(mac, base);
    }
}
