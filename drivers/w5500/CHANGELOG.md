# Changelog

## 0.1.0 Unreleased

Renamed the package to `polis-w5500` and its Rust crate to
`polis_w5500` under the workspace naming standard.

- Add a minimal, opt-in Embassy usage example for Pico and Pico 2, with
  wiring, build commands, and target build/Clippy coverage.
- Derive the example MAC from the board identity with `polis-id` and log
  both values over RTT. The driver still accepts caller-provided addresses.

Initial shared `w5500` library. See PROVENANCE.md for source attribution.
