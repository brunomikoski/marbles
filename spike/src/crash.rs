use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::{
    MiniDumpNormal, MiniDumpWriteDump, SetUnhandledExceptionFilter, EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId};

const DUMP_FILE: &str = "crash.dmp";
const LOG_FILE: &str = "crash.log";
const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

pub fn watch() {
    unsafe { SetUnhandledExceptionFilter(Some(on_crash)) };
    std::panic::set_hook(Box::new(|info| {
        note!("crashed: {info}");
        dump(None);
    }));
}

pub fn files() -> Option<(PathBuf, PathBuf)> {
    Some((crate::data_path(LOG_FILE)?, crate::data_path(DUMP_FILE)?))
}

pub fn pending() -> bool {
    files().is_some_and(|(_, dump)| dump.exists())
}

pub fn discard() {
    let Some((log, dump)) = files() else {
        return;
    };
    let _ = std::fs::remove_file(log);
    let _ = std::fs::remove_file(dump);
}

unsafe extern "system" fn on_crash(pointers: *const EXCEPTION_POINTERS) -> i32 {
    let record = unsafe { &*(*pointers).ExceptionRecord };
    note!("crashed: exception {:#010x} at {}", record.ExceptionCode.0, place(record.ExceptionAddress as usize));
    dump(Some(pointers));
    EXCEPTION_CONTINUE_SEARCH
}

fn place(address: usize) -> String {
    let mut module = HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    if unsafe { GetModuleHandleExW(flags, PCWSTR(address as *const u16), &mut module) }.is_err() {
        return format!("{address:#x}, outside any module");
    }
    let mut name = [0u16; 260];
    let length = unsafe { GetModuleFileNameW(Some(module), &mut name) } as usize;
    let path = String::from_utf16_lossy(&name[..length]);
    let file = path.rsplit('\\').next().unwrap_or_default();
    format!("{file}+{:#x}", address - module.0 as usize)
}

fn dump(pointers: Option<*const EXCEPTION_POINTERS>) {
    let Some((log, path)) = files() else {
        return;
    };
    let Ok(file) = std::fs::File::create(&path) else {
        return;
    };
    let exception = pointers.map(|pointers| MINIDUMP_EXCEPTION_INFORMATION {
        ThreadId: unsafe { GetCurrentThreadId() },
        ExceptionPointers: pointers as *mut EXCEPTION_POINTERS,
        ClientPointers: false.into(),
    });
    let written = unsafe {
        MiniDumpWriteDump(
            GetCurrentProcess(),
            GetCurrentProcessId(),
            HANDLE(file.as_raw_handle()),
            MiniDumpNormal,
            exception.as_ref().map(|exception| exception as *const MINIDUMP_EXCEPTION_INFORMATION),
            None,
            None,
        )
    };
    match written {
        Ok(()) => note!("crash dump saved to {}", path.display()),
        Err(e) => note!("crash dump not saved: {e}"),
    }
    if let Some(session) = crate::data_path(crate::LOG_FILE) {
        let _ = std::fs::copy(session, log);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_is_placed_in_the_module_it_happened_in() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_string();
        let here = place(a_crash_is_placed_in_the_module_it_happened_in as fn() as usize);
        assert!(here.starts_with(&format!("{name}+0x")), "{here}");
        assert!(place(16).ends_with("outside any module"));
    }
}
