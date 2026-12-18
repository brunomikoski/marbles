use std::ffi::c_void;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

const WINDOWS: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
const ELEVEN: u32 = 22000;

pub fn windows() -> String {
    let build: u32 = text(WINDOWS, w!("CurrentBuild")).parse().unwrap_or(0);
    let name = match build >= ELEVEN {
        true => text(WINDOWS, w!("ProductName")).replace("Windows 10", "Windows 11"),
        false => text(WINDOWS, w!("ProductName")),
    };
    format!("{name} {} (build {build}.{})", text(WINDOWS, w!("DisplayVersion")), number(WINDOWS, w!("UBR")))
}

fn text(key: PCWSTR, name: PCWSTR) -> String {
    let mut buffer = [0u16; 256];
    if !read(key, name, RRF_RT_REG_SZ, buffer.as_mut_ptr().cast(), std::mem::size_of_val(&buffer)) {
        return String::new();
    }
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

fn number(key: PCWSTR, name: PCWSTR) -> u32 {
    let mut value = 0u32;
    if !read(key, name, RRF_RT_REG_DWORD, (&mut value as *mut u32).cast(), std::mem::size_of::<u32>()) {
        return 0;
    }
    value
}

fn read(key: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS, into: *mut c_void, size: usize) -> bool {
    let mut size = size as u32;
    let status = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, kind, None, Some(into), Some(&mut size)) };
    status == ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_pc_names_its_windows_and_build() {
        let windows = windows();
        assert!(windows.starts_with("Windows"), "{windows}");
        assert!(windows.contains("(build ") && windows.contains('.'), "{windows}");
    }
}
