#![cfg(all(feature = "host", not(target_os = "none")))]

use polis_id::Id;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
#[test]
#[ignore = "requires a readable, provisioned platform identifier"]
fn native_id_is_repeatable() {
    let first = Id::from_host().expect("read host identity");
    let second = Id::from_host().expect("read host identity again");
    assert!(first == second);
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
#[test]
fn unsupported_platform_requires_provisioning() {
    assert_eq!(
        Id::from_host().unwrap_err().kind(),
        std::io::ErrorKind::Unsupported
    );
}
