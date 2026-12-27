//! Takes the version of the program from `tauri.conf.json`, the only place where it is written.
use std::fs;

const CONFIG: &str = "../src-tauri/tauri.conf.json";

fn main() {
    println!("cargo:rerun-if-changed={CONFIG}");
    let config = fs::read_to_string(CONFIG).expect("tauri.conf.json is readable");
    let version = config
        .split_once("\"version\"")
        .and_then(|(_, rest)| rest.split('"').nth(1))
        .expect("tauri.conf.json has a version");
    println!("cargo:rustc-env=CHAOS_LINK_VERSION={version}");
}
