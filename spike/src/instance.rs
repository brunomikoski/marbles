use windows::core::HSTRING;
use windows::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

use crate::inbox;

pub fn first_dock() -> bool {
    let name = HSTRING::from(format!(r"Local\Marbles.{}", inbox::port()));
    // The handle is never closed: Windows frees the mutex when this process exits, which lets the next Marbles start.
    let Ok(mutex) = (unsafe { CreateMutexW(None, false, &name) }) else {
        return true;
    };
    let held = unsafe { WaitForSingleObject(mutex, 0) };
    if held == WAIT_ABANDONED {
        return true;
    }
    held == WAIT_OBJECT_0
}

pub fn show_running_dock() {
    let _ = crate::fetch::call("POST", &format!("http://127.0.0.1:{}/dock/hello", inbox::port()), &[], b"");
}
