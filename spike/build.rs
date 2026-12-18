use std::path::Path;

const KEY: &str = "GOOGLE_DESKTOP_CLIENT_SECRET";
const LOCAL: &str = "../.env.local";
const MANIFEST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Marbles.manifest");
const RESOURCES: &str = "Marbles.rc";
const ICON: &str = "assets/marbles.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={MANIFEST}");
    println!("cargo:rerun-if-changed={RESOURCES}");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rustc-link-arg-bin=Marbles=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=Marbles=/MANIFESTINPUT:{MANIFEST}");
    embed_resource::compile_for(RESOURCES, ["Marbles"], embed_resource::NONE).manifest_required().unwrap();
    println!("cargo:rerun-if-env-changed={KEY}");
    if Path::new(LOCAL).exists() {
        println!("cargo:rerun-if-changed={LOCAL}");
    }
    let Some(secret) = std::env::var(KEY).ok().filter(|value| !value.is_empty()).or_else(local) else {
        println!("cargo:warning=No {KEY}: this build cannot connect Google Calendar.");
        return;
    };
    println!("cargo:rustc-env=MARBLES_GOOGLE_SECRET={secret}");
}

fn local() -> Option<String> {
    let text = std::fs::read_to_string(LOCAL).ok()?;
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == KEY)
        .map(|(_, value)| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
}
