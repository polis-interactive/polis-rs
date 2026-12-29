# Source provenance

Original MIT implementation in polis-rs. Hardware readers use the public
Embassy RP flash and OTP APIs. Device identity sources follow the
[Raspberry Pi SDK convention](https://github.com/raspberrypi/pico-sdk/blob/master/src/rp2_common/pico_unique_id/include/pico/unique_id.h).
The local MAC mapping uses the crc crate. Host identity uses the Linux
machine ID or sysinfo's native product UUID on macOS and Windows. The uuid
crate decodes the identifier and RustCrypto hmac and sha2 derive the public ID.
No downstream firmware or third-party source was copied.
