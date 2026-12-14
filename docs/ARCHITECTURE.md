# Arsitektur Teknis — AutoHotkey-Browser (v1.0.0)

Dokumen ini menjelaskan desain internal, batas `unsafe`, alur pesan Win32, serta arsitektur Rust portable zero-install.

---

## 1. Peta Modul

| Path | Lapisan | Tanggung Jawab |
|---|---|---|
| `Cargo.toml` / `build.rs` | Build Script | Kompilasi `assets/app.ico` (16–256px) ke objek COFF `.rsrc` (`RT_ICON` + `RT_GROUP_ICON`) untuk disematkan ke PE `AutoHotkey-Browser.exe` |
| `src/main.rs` | Entry / CLI | Subsistem GUI Windows, parsing argumen `--browsers`, `--minimized`/`--tray`, `--enable-startup`, `--disable-startup`, `--version`, `--help` |
| `src/app.rs` | Orkestrator | `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`, `thread_local! RuntimeState`, wake-on-relaunch, koordinasi hook, cache foreground, message loop (`Esc`/`Enter`), panic hook |
| `src/core/browser_filter.rs` | Pure Rust | Normalisasi proses (trim, lowercase, strip `.exe`), preset default, parsing/serialisasi CSV |
| `src/core/state_machine.rs` | Pure Rust | Mesin status `KeyboardStateMachine` (tanpa Win32 I/O; 100% unit-testable) |
| `src/config/mod.rs` | Portable Config | Membaca/menulis `autohotkey-browser.conf` (`browsers=` + `lang=id\|en`) di samping EXE; nol akses Registry/AppData |
| `src/platform/hook.rs` | Win32 FFI (`unsafe`) | RAII `WH_KEYBOARD_LL` & `EVENT_SYSTEM_FOREGROUND`, filter injected events, `catch_unwind` |
| `src/platform/input.rs` | Win32 FFI (`unsafe`) | Batch `SendInput` bertanda `dwExtraInfo = 0x4148_4252`, `emergency_release_ctrl()` via `AtomicBool` |
| `src/platform/foreground.rs` | Win32 FFI (`unsafe`) | Cache `(HWND, bool)` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` |
| `src/platform/single_instance.rs` | Win32 FFI (`unsafe`) | Named mutex `AutoHotkey-Browser-UniqueMutex-99218` dengan RAII `CloseHandle` |
| `src/platform/startup.rs` | Win32 COM (`unsafe`) | Shortcut Startup opsional di `FOLDERID_Startup` via `IShellLinkW` (`--minimized`) + `IPersistFile` (tanpa Registry/PowerShell) |
| `src/platform/window_switcher.rs` | Win32 FFI (`unsafe`) | `MruTracker`, `SwitchSession`, enumerasi jendela (`EnumWindows` + `DWMWA_CLOAKED`), ekstraksi `Rc<OwnedIcon>`, aktivasi jendela (`SwitchToThisWindow`) |
| `src/ui/font.rs` | Win32 GDI (`unsafe`) | Memuat 4 berkas font **Times New Roman** (`assets/Times New Roman/*.ttf`) di memori proses lewat `AddFontMemResourceEx` + RAII `RemoveFontMemResourceEx` dan helper `CreateFontW` **2× `CLEARTYPE_NATURAL_QUALITY`** |
| `src/ui/glass_canvas.rs` | Pure-Rust SDF + GDI (`unsafe`) | Renderer premultiplied 32-bit BGRA `UpdateLayeredWindow` (`ULW_ALPHA`) Liquid Glass (shell frameless, rim 135°, toggle lensa & `ID\|EN`, `draw_hicon`, ikon brand/privasi/GitHub, kompositor teks *2×2 box-downsampling*) + RAII `DibSurface` |
| `src/ui/i18n.rs` | UI Strings | Tabel string statis lengkap Bahasa Indonesia & Inggris (`ID`/`EN`) tanpa alokasi heap |
| `src/ui/icon.rs` | Win32 GDI (`unsafe`) | Render ikon tray 32×32 *4×4 supersampled SDF* anti-aliased + RAII `DestroyIcon` |
| `src/ui/switcher_overlay.rs` | Win32 Layered UI (`unsafe`) | Popup overlay ``Alt+` `` **Liquid Glass transparan** (`WS_EX_LAYERED \| WS_EX_NOACTIVATE` + `UpdateLayeredWindow`) dengan ikon aplikasi 24×24 & i18n |
| `src/ui/tray.rs` | Win32 Shell (`unsafe`) | Window pesan tersembunyi, `WM_WAKE_MAIN_WINDOW`, `Shell_NotifyIconW`, klik kiri buka jendela, klik kanan buka `tray_menu`, timer watchdog `100 ms` |
| `src/ui/tray_menu.rs` | Win32 Layered UI (`unsafe`) | Popup menu tray **Liquid Glass transparan** (`WS_POPUP` + `WS_EX_LAYERED` + `UpdateLayeredWindow` + mini toggle interaktif) menggantikan `TrackPopupMenu` |
| `src/ui/main_window.rs` | Win32 Layered UI (`unsafe`) | Jendela dashboard frameless **Liquid Glass** (`WS_EX_LAYERED` + `UpdateLayeredWindow`, drag kaca `HTCAPTION`, tombol `_`/`×`, toggle klik + drag 60fps on-demand, custom frosted input, bar privasi MIT + tautan GitHub via `ShellExecuteW`) |

---

## 2. Alur Eksekusi & State Machine Keyboard

1. `keyboard_proc` (`WH_KEYBOARD_LL`) menerima event fisik:
   - Abaikan jika `ncode < 0`, `LLKHF_INJECTED`, `LLKHF_LOWER_IL_INJECTED`, atau `dwExtraInfo == 0x4148_4252`.
2. `app::handle_keyboard_hook` meminjam `RUNTIME` (`RefCell`) dalam blok singkat:
   - Jika tombol `Tab` dan aktif, cek `foreground.is_target_browser(&filter)` (O(1) jika `HWND` sama dengan cache).
   - Evaluasi `KeyboardStateMachine::on_key_event(...)` dan hasilkan `HookDecision` + daftar `SyntheticOp`.
   - Pinjaman `RefCell` **dilepas sepenuhnya** sebelum `execute_ops(&ops)` (`SendInput`) dipanggil untuk mencegah *re-entrancy panic*.
3. Urutan `SendInput`:
   - Penekanan `Tab` pertama saat `Alt` ditahan: `[ReleaseAlt (VK_MENU UP), TapMenuMaskKey (0xE8), HoldCtrl (VK_CONTROL DOWN), TapNextTab (VK_NEXT extended DOWN/UP)]`.
   - Penekanan `Tab` berikutnya / auto-repeat selama `Alt` tetap ditahan: `[TapNextTab]` (selalu berurutan Tab 1 → 2 → 3 → 4, melewati MRU Firefox `browser.ctrlTab.sortByRecentlyUsed`).
   - Penekanan `Alt+Shift+Tab`: sementara melepas `VK_LSHIFT`/`VK_RSHIFT` logis, mengirim `TapPrevTab (VK_PRIOR extended DOWN/UP)`, lalu memulihkan Shift agar Firefox tidak memicu reorder tab (`Ctrl+Shift+PageUp`).
   - Pelepasan `Alt` fisik terakhir (`!left_alt_down && !right_alt_down`): `[ReleaseCtrl (VK_CONTROL UP), TapMenuMaskKey (0xE8)]`.
4. Pengaman anti *stuck-Ctrl*:
   - `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` langsung menginvalidasi cache dan melepas `Ctrl` saat fokus pindah ke jendela non-browser.
   - Watchdog `WM_TIMER` tiap `100 ms` memverifikasi status fisik Alt dan foreground.
   - `WM_QUERYENDSESSION`, `WM_ENDSESSION`, `WM_DESTROY`, dan `std::panic::set_hook` memanggil pelepasan `Ctrl`.

---

## 3. Desain Switcher Aplikasi (``Alt+` ``) vs Microsoft Edge

### Mengapa Diperlukan ``Alt+` `` di Dalam Browser
Saat jendela foreground berada di `BrowserFilter`, seluruh `Alt+Tab` di-suppress (`return 1`) dan diterjemahkan ke navigasi tab berurutan (`Ctrl+PageDown` / `Ctrl+PageUp`). Akibatnya Windows Task Switcher tidak menerima `Alt+Tab` selama browser aktif.

### Perbandingan dengan Microsoft Edge
Microsoft Edge tidak mencegat `Alt+Tab`; Windows 10/11 memiliki integrasi OS bawaan (*Settings → System → Multitasking*) yang menyisipkan tab Edge langsung ke Windows `Alt+Tab`.

### Implementasi Native MRU App Switcher (``Alt+` ``)
Karena `SendInput(Alt+Tab)` dari aplikasi portable non-`uiAccess` diblokir oleh Windows UIPI, v1.0.0 mengimplementasikan switcher aplikasi native tanpa memerlukan sertifikat *code signing* atau instalasi ke `%ProgramFiles%`:
- Saat browser aktif, ``Alt+` `` (`VK_OEM_3`) langsung memicu `AppSwitchAction::Step` (melepas `Ctrl` virtual lebih dahulu jika sebelumnya berada di tengah siklus tab).
- `MruTracker` mencatat urutan `HWND` dari `EVENT_SYSTEM_FOREGROUND`; `enumerate_app_windows` memfilter jendela `Alt+Tab`-eligible (`IsWindowVisible`, bukan `WS_EX_TOOLWINDOW`, bukan `DWMWA_CLOAKED`, bukan proses sendiri) lalu mengurutkannya sesuai MRU sehingga pilihan pertama (indeks 1) selalu aplikasi terakhir sebelum browser (mis. VSCode).
- `switcher_overlay` menampilkan daftar aplikasi memakai `WS_EX_NOACTIVATE` agar fokus tidak terganggu; `Tab`/`Backtick` melangkah maju/mundur (`Shift` membalik arah), `Esc` membatalkan, dan pelepasan `Alt` memanggil `SwitchToThisWindow` + `SetForegroundWindow`.
