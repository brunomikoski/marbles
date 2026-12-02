use std::path::{Path, PathBuf};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

use crate::update;

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Marbles");
const STUB: &str = "Marbles.exe";

fn stub() -> Option<PathBuf> {
    update::root().map(|root| root.join(STUB))
}

pub fn available() -> bool {
    update::root().is_some()
}

pub fn on() -> bool {
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) };
    found == ERROR_SUCCESS
}

pub fn set(on: bool) -> Result<(), String> {
    let Some(stub) = stub() else {
        return Err("Start with Windows works once Marbles is installed.".into());
    };
    if !on {
        return remove();
    }
    write(&stub)
}

pub fn installed() {
    let Some(stub) = stub() else {
        return;
    };
    let _ = write(&stub);
}

pub fn uninstalled() {
    let _ = remove();
}

pub fn command(stub: &Path) -> String {
    format!("\"{}\"", stub.display())
}

fn write(stub: &Path) -> Result<(), String> {
    let wide: Vec<u16> = command(stub).encode_utf16().chain(Some(0)).collect();
    let bytes = (wide.len() * 2) as u32;
    let done = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(wide.as_ptr().cast()), bytes) };
    if done != ERROR_SUCCESS {
        return Err(format!("Windows refused the startup entry ({})", HSTRING::from(done.to_hresult().message())));
    }
    Ok(())
}

fn remove() -> Result<(), String> {
    let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
    if done == ERROR_SUCCESS {
        return Ok(());
    }
    if done == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    Err(format!("Windows refused to remove the startup entry ({})", HSTRING::from(done.to_hresult().message())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_entry_quotes_the_stub_path() {
        let stub = Path::new(r"C:\Users\Ana Maria\AppData\Local\Marbles\Marbles.exe");
        assert_eq!(command(stub), r#""C:\Users\Ana Maria\AppData\Local\Marbles\Marbles.exe""#);
    }

    #[test]
    fn a_dock_run_from_the_build_folder_writes_no_startup_entry() {
        assert!(!available());
        assert!(set(true).is_err());
    }
}
