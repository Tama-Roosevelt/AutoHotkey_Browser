use core::ffi::c_void;
use core::ptr::{null, null_mut};
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};
use windows_sys::Win32::Foundation::{BOOL, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_Startup, SHGetKnownFolderPath, ShellLink};

use crate::platform::to_wide_null;

const SHORTCUT_FILE_NAME: &str = "AutoHotkey-Browser.lnk";

const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214F9_0000_0000_C000_000000000046);
const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010B_0000_0000_C000_000000000046);

#[repr(C)]
struct IUnknownVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IShellLinkWVtbl {
    base: IUnknownVtbl,
    get_path: *const c_void,
    get_id_list: *const c_void,
    set_id_list: *const c_void,
    get_description: *const c_void,
    set_description: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    get_working_directory: *const c_void,
    set_working_directory: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    get_arguments: *const c_void,
    set_arguments: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    get_hotkey: *const c_void,
    set_hotkey: *const c_void,
    get_show_cmd: *const c_void,
    set_show_cmd: *const c_void,
    get_icon_location: *const c_void,
    set_icon_location: *const c_void,
    set_relative_path: *const c_void,
    resolve: *const c_void,
    set_path: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
}

#[repr(C)]
struct IPersistFileVtbl {
    base: IUnknownVtbl,
    get_class_id: *const c_void,
    is_dirty: *const c_void,
    load: *const c_void,
    save: unsafe extern "system" fn(*mut c_void, PCWSTR, BOOL) -> HRESULT,
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, HRESULT> {
        // SAFETY: Initializing COM apartment for shell link creation on current thread.
        let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(hr)
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Balancing a successful `CoInitializeEx` call on the same thread.
            unsafe { CoUninitialize() };
        }
    }
}

struct ComPtr(*mut c_void);

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Every COM object pointer begins with a pointer to `IUnknownVtbl`.
            unsafe {
                let vtbl = *(self.0 as *const *const IUnknownVtbl);
                ((*vtbl).release)(self.0);
            }
        }
    }
}

struct CoTaskMemStr(PWSTR);

impl Drop for CoTaskMemStr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Buffer allocated by `SHGetKnownFolderPath` must be freed via `CoTaskMemFree`.
            unsafe { CoTaskMemFree(self.0.cast()) };
        }
    }
}

pub fn startup_shortcut_path() -> Option<PathBuf> {
    let mut raw: PWSTR = null_mut();
    // SAFETY: `FOLDERID_Startup` is a static known folder GUID; `raw` receives a CoTaskMem string.
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_Startup, 0, null_mut(), &mut raw) };
    if hr < 0 || raw.is_null() {
        return None;
    }
    let guard = CoTaskMemStr(raw);

    let mut len = 0usize;
    // SAFETY: `guard.0` is a valid null-terminated UTF-16 string returned by Windows Shell.
    unsafe {
        while *guard.0.add(len) != 0 {
            len += 1;
        }
        let slice = core::slice::from_raw_parts(guard.0, len);
        let dir = PathBuf::from(String::from_utf16_lossy(slice));
        Some(dir.join(SHORTCUT_FILE_NAME))
    }
}

pub fn is_startup_enabled() -> bool {
    startup_shortcut_path()
        .map(|path| path.is_file())
        .unwrap_or(false)
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let link_path = startup_shortcut_path()
        .ok_or_else(|| "Gagal membaca folder Startup Windows".to_string())?;

    if !enabled {
        if link_path.exists() {
            fs::remove_file(&link_path)
                .map_err(|err| format!("Gagal menghapus shortcut Startup: {err}"))?;
        }
        return Ok(());
    }

    let exe_path =
        std::env::current_exe().map_err(|err| format!("Gagal membaca path executable: {err}"))?;
    create_shortcut(&exe_path, &link_path)
}

pub fn create_shortcut(target_exe: &Path, shortcut_path: &Path) -> Result<(), String> {
    let _com = ComGuard::init().map_err(|hr| format!("CoInitializeEx gagal: 0x{hr:08X}"))?;

    let mut raw_link: *mut c_void = null_mut();
    // SAFETY: Creating standard in-proc `ShellLink` COM object implementing `IShellLinkW`.
    let hr = unsafe {
        CoCreateInstance(
            &ShellLink,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut raw_link,
        )
    };
    if hr < 0 || raw_link.is_null() {
        return Err(format!("CoCreateInstance(ShellLink) gagal: 0x{hr:08X}"));
    }
    let link = ComPtr(raw_link);

    let target_wide = to_wide_null(&target_exe.to_string_lossy());
    let work_dir = target_exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let work_wide = to_wide_null(&work_dir);
    let args_wide = to_wide_null("--minimized");
    let desc_wide = to_wide_null("AutoHotkey-Browser — Alt+Tab untuk tab browser");
    let save_wide = to_wide_null(&shortcut_path.to_string_lossy());

    // SAFETY: `link.0` implements `IShellLinkW` whose vtable matches Windows SDK `ShObjIdl_core.h`.
    unsafe {
        let vtbl = *(link.0 as *const *const IShellLinkWVtbl);
        let hr_path = ((*vtbl).set_path)(link.0, target_wide.as_ptr());
        if hr_path < 0 {
            return Err(format!("IShellLinkW::SetPath gagal: 0x{hr_path:08X}"));
        }
        if !work_dir.is_empty() {
            let _ = ((*vtbl).set_working_directory)(link.0, work_wide.as_ptr());
        }
        // Start minimized in system tray on Windows boot; direct launches open the main UI.
        let _ = ((*vtbl).set_arguments)(link.0, args_wide.as_ptr());
        let _ = ((*vtbl).set_description)(link.0, desc_wide.as_ptr());

        let mut raw_persist: *mut c_void = null_mut();
        let hr_qi = ((*vtbl).base.query_interface)(link.0, &IID_IPERSIST_FILE, &mut raw_persist);
        if hr_qi < 0 || raw_persist.is_null() {
            return Err(format!("QueryInterface(IPersistFile) gagal: 0x{hr_qi:08X}"));
        }
        let persist = ComPtr(raw_persist);

        let pvtbl = *(persist.0 as *const *const IPersistFileVtbl);
        let hr_save = ((*pvtbl).save)(persist.0, save_wide.as_ptr(), 1);
        if hr_save < 0 {
            return Err(format!("IPersistFile::Save gagal: 0x{hr_save:08X}"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn creates_valid_windows_shell_link_file() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let lnk_path = std::env::temp_dir().join(format!("ahb_startup_test_{nanos}.lnk"));
        let exe = std::env::current_exe().expect("current_exe available in test");

        let res = create_shortcut(&exe, &lnk_path);
        assert!(res.is_ok(), "create_shortcut failed: {res:?}");

        let bytes = fs::read(&lnk_path).expect("created .lnk readable");
        // Windows ShellLinkHeader begins with 0x0000004C (76 bytes header size).
        assert!(bytes.len() >= 76);
        assert_eq!(&bytes[0..4], &[0x4C, 0x00, 0x00, 0x00]);

        let _ = fs::remove_file(&lnk_path);
    }
}
