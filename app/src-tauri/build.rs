use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

/// Pinned cloudflared 2026.5.2 (windows-amd64) SHA-256 checksum.
const PINNED_CLOUDFLARED_SHA256: &str =
    "20b9638f685333d623798e733effbad2487093f15ba592f6c7752360ff3b7ab7";

fn main() {
    println!("cargo:rerun-if-env-changed=CHAOS_LINK_VERIFY_CLOUDFLARED");
    println!("cargo:rerun-if-changed=resources/cloudflared.exe");
    println!("cargo:rerun-if-changed=resources/LICENSE-cloudflared.txt");

    let cloudflared_path = Path::new("resources/cloudflared.exe");
    let require_check = std::env::var("CHAOS_LINK_VERIFY_CLOUDFLARED").as_deref() == Ok("1");

    if cloudflared_path.is_file() {
        let bytes = fs::read(cloudflared_path)
            .unwrap_or_else(|e| panic!("failed to read resources/cloudflared.exe: {e}"));
        let digest = Sha256::digest(&bytes);
        let mut actual = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut actual, "{b:02x}");
        }
        assert_eq!(
            actual, PINNED_CLOUDFLARED_SHA256,
            "resources/cloudflared.exe SHA-256 mismatch! Expected {PINNED_CLOUDFLARED_SHA256}, got {actual}"
        );
    } else if require_check {
        panic!("CHAOS_LINK_VERIFY_CLOUDFLARED=1 is set, but resources/cloudflared.exe is missing");
    }

    tauri_build::build();
}
