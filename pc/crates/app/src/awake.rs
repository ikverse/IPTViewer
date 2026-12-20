//! Keeps the screen on while something plays (2026-12-18): Windows is asked not to turn the
//! display off or sleep, and told again when playing stops (pause, stream error, end, leaving
//! the player). The request belongs to the thread that makes it: always the UI thread here.

use std::cell::Cell;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Ask for the screen to stay on (`true`) or let Windows turn it off as usual (`false`).
/// Repeating the same answer does nothing.
pub fn set(on: bool) {
    if ON.with(|c| c.replace(on)) == on {
        return;
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}
