use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, found);
            continue;
        }
        if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn refuse(folder: &str, banned: &str, why: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let this = root.join(file!());
    let mut found = Vec::new();
    collect(&root.join(folder), &mut found);
    assert!(!found.is_empty(), "no Rust files under {folder}");
    for path in found.into_iter().filter(|path| *path != this) {
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            assert!(!line.to_lowercase().contains(&banned.to_lowercase()), "{}:{}: {why}", path.display(), number + 1);
        }
    }
}

#[test]
fn a_test_ends_only_the_processes_it_started() {
    let why = "taskkill /IM ends every copy on the PC, the founder's too; stop what you started by its process id";
    refuse("src", "taskkill /IM", why);
    refuse("tests", "taskkill /IM", why);
}

#[test]
fn integrations_never_touch_windows() {
    let why = "an integration turns what it hears into Items and Statuses; the dock draws, clips and ranks";
    refuse("src/integrations", "HWND", why);
    refuse("src/integrations", "WindowsAndMessaging", why);
}

#[test]
fn no_drop_shadow_in_the_dock_windows() {
    refuse(
        "src",
        "DropShadow",
        "a DropShadow on a LayerVisual paints the layer's whole bounds black over the taskbar; blur an offset copy of the shape instead",
    );
}

#[test]
fn no_com_callback_takes_a_variant_by_value() {
    refuse(
        "src",
        "HandlePropertyChangedEvent",
        "windows-rs passes this VARIANT by value and frees it twice, which corrupts the heap; use a WinEvent or a hand-written vtable",
    );
}
