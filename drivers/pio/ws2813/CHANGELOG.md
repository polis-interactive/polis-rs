# Changelog

## 0.1.0 Unreleased

- Add portable `pack_rgb` and `pack_cct` helpers and `write_packed` for DMA
  directly from caller-owned frames. Existing RGB writes share the same transfer path.

Renamed the package to `polis-pio-ws2813` and its Rust crate to
`polis_pio_ws2813` under the workspace naming standard.

- Add a minimal, opt-in Embassy usage example for Pico and Pico 2, with
  wiring, build commands, and target build/Clippy coverage.

Initial shared `pio-ws2813` library. See PROVENANCE.md for source attribution.

Use `led_outputs!` in the linked two-chain example.
