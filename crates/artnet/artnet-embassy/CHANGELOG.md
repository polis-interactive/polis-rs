# Changelog

## 0.1.0 (unreleased)

- Initial release. Allocation-free Art-Net reception and diagnostics for Embassy.
- Pack ArtDmx cold/warm pairs into alternating DMA buffers in the CCT link
  example and transmit through the WS2813 PIO driver.
- Receive live ArtDmx over W5500 Ethernet in the Pico and Pico 2 CCT example.
  Acquire the node address via DHCPv4 and report it over RTT.
- Accept complete updates from any sender on the configured universe and
  restart sequence tracking when the source changes.
- Derive the W5500 MAC from the board ID and print both over RTT.
- Unicast ArtPollReply directly from the TX queue and answer polls during CCT output.
