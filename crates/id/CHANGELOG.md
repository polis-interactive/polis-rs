# Changelog

## 0.1.0 (unreleased)

- Add 64-bit IDs, local unicast MAC derivation, RP2040 flash and RP2350 OTP
  readers, and optional machine-derived Linux, macOS and Windows identities.
- Replace the draft `Id::load_or_create(path)` API with `Id::from_host()`.
  Existing identity files are untouched. To retain an existing ID, load its
  eight bytes in the application and pass them to `Id::from_bytes`.
