//! Windows' real credential store, with a made-up login under a test-only name that the
//! test removes again. Off by default because it writes to your Windows account's store;
//! run it on purpose with:
//!
//!     cargo test --test credential_store -- --ignored

use iptviewer_app::secrets::{Login, Secrets, WindowsSecrets};

#[test]
#[ignore = "writes to the Windows credential store; run with --ignored"]
fn round_trip() {
    let s = WindowsSecrets::with_prefix("IPTViewer-test-only-made-up/");
    let l = Login { server: "http://provider.example.test:8080".into(), username: "made-up-user".into(), password: "made-up-pass-éü".into() };
    for entry in ["provider/p1", "provider/p2", "other"] {
        s.save(entry, &l).unwrap();
    }
    assert_eq!(s.load("provider/p1"), Some(l.clone()));
    s.delete("provider/p1").unwrap();
    assert_eq!(s.load("provider/p1"), None);
    assert_eq!(s.load("provider/p2"), Some(l), "the other entries stay");
    s.delete("provider/p1").unwrap(); // deleting twice is fine
    s.delete("provider/p2").unwrap();
    s.delete("other").unwrap();
    assert_eq!(s.load("other"), None);
}
