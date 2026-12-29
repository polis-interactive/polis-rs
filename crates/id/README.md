# polis-id

`Id` is a stable, public 64-bit identity. Its eight bytes are suitable for
Polis discovery across UDP and RS-485. The default library is allocation-free
and `no_std`. It selects no chip, network interface, runtime or storage path.

| Feature | Identity source |
| --- | --- |
| None | Provisioned bytes or a big-endian `u64` |
| `rp2040` | `Id::from_flash(&mut flash)` reads the external flash UID in device order |
| `rp235xa` | `Id::from_otp()` reads the public RP2350 chip ID in big-endian order |
| `host` | `Id::from_host()` derives an ID from the native machine identifier |

## Discovery and Ethernet

Use `polis_discovery_protocol::DeviceId(id.to_bytes())` for announcements,
participant identity and registry keys. Keep the full eight bytes even when
using Ethernet. A scan's `discovery_id` is a separate, fresh correlation
number. Neither identity authenticates a device.

```rust
use polis_id::Id;

let id = Id::from_u64(0x0123_4567_89ab_cdef);
assert_eq!(id.to_bytes(), [1, 35, 69, 103, 137, 171, 205, 239]);
assert_eq!(id.local_mac(), [0x6e, 0xf3, 0x5c, 0x82, 0x3d, 0xc2]);
```

`local_mac()` takes the first six big-endian bytes of CRC-64/ECMA-182 over
the identity and sets the local bit and clears the group bit. This leaves
46 variable bits. Check for address collisions on the local network and
assign separate addresses for additional interfaces on the same device.

## Pico startup

Select one MCU feature. Read the ID once after Embassy RP initialization.
On RP2040, borrow an existing Embassy flash driver on core 0 before starting
DMA or core 1. Replacing the flash changes the identity. A compatible chip
must implement the unique ID command. Both readers propagate device errors
and reject all-zero or all-one hardware readings. The W5500 and Art-Net CCT
examples show both startup paths.

## Servers

Enable `host` on a system with `std`. Read the identity once at startup.
This is synchronous and creates no files.

```no_run
# #[cfg(all(feature = "host", not(target_os = "none")))]
# fn main() -> std::io::Result<()> {
let id = polis_id::Id::from_host()?;
let discovery_bytes = id.to_bytes();
# Ok(())
# }
# #[cfg(not(all(feature = "host", not(target_os = "none"))))]
# fn main() {}
```

| Platform | Source |
| --- | --- |
| Linux | [`/etc/machine-id`](https://www.freedesktop.org/software/systemd/man/248/machine-id.html) |
| macOS | [IOKit platform UUID](https://developer.apple.com/documentation/iokit/kioplatformuuidkey) |
| Windows | [SMBIOS system UUID](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-computersystemproduct) |

The ID is the first eight bytes of HMAC-SHA256 with the fixed public key
`polis-id/host/v1`. The input is the platform name (`linux`, `macos` or
`windows`), a zero byte and the 16 decoded identifier bytes in textual order.
Only the derived value belongs in discovery. All Polis processes using the
same platform identity get the same ID.

Missing, malformed, all-zero and all-one values return errors. Other host
platforms return `Unsupported`. Bare-metal targets omit the API. Linux
reinstallation or hardware replacement can change an ID. Cloned machines
and containers can share one. Use `Id::from_bytes` if you provision IDs
separately or need to retain an existing eight-byte installation identity.

## Validation

Run `cargo test -p polis-id --features host` for conversion, MAC and
platform derivation tests. Add `-- --include-ignored` on a provisioned host
to exercise two native reads. Build both MCU readers and their linked examples with
`python3 tools/check.py build --platform all --package polis-id --package polis-w5500 --package polis-artnet-embassy`.
Confirm actual UIDs and Ethernet addresses on hardware.

See PROVENANCE.md and LICENSE-MIT.
