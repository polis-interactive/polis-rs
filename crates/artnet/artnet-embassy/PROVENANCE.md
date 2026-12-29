# Source provenance

Original MIT implementation in polis-rs. Packet layouts follow the
[Art-Net 4 specification](https://art-net.org.uk/downloads/art-net.pdf),
revision 1.4dp. Art-Net™ Designed by and Copyright Artistic Licence.

The example reuses the MIT build script and linker maps from
`polis-discovery-embassy`. Its host test adapts that package's in-memory
two-stack UDP test harness. The example's SPI and GPIO setup follows the
MIT `drivers/w5500/examples/embassy.rs` in polis-rs, with separate DMA
channels for the W5500 and LED output.
