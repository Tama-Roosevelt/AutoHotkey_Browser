use core::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

use crate::platform::to_wide_null;

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    /// Acquires a named Windows mutex. Returns `Ok(None)` if another instance already owns it.
    pub fn acquire(name: &str) -> Result<Option<Self>, u32> {
        let wide = to_wide_null(name);
        // SAFETY: `wide` is null-terminated UTF-16 and valid for the duration of `CreateMutexW`.
        let handle = unsafe { CreateMutexW(null(), 1, wide.as_ptr()) };
        if handle.is_null() {
            // SAFETY: `GetLastError` reads the calling thread's last-error slot.
            return Err(unsafe { GetLastError() });
        }

        // SAFETY: `GetLastError` immediately inspects the result of `CreateMutexW`.
        let err = unsafe { GetLastError() };
        if err == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` is a valid mutex handle returned by `CreateMutexW`.
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }

        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is uniquely owned by this guard and closed once on drop.
            unsafe { CloseHandle(self.handle) };
        }
    }
}
