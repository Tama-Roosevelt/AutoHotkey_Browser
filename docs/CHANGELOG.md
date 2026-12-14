# Changelog — AutoHotkey-Browser

Dokumen ini mencatat seluruh riwayat rilis dan perubahan arsitektur agar developer maupun AI agent selalu memiliki konteks lengkap.

---

## [1.0.0] — 2026-12-12 (Rilis Perdana Rust Portable Zero-Install)

### Arsitektur & Fitur Utama
- **Rust Portable Zero-Install (`windows-sys v0.59`, `x86_64-pc-windows-gnu`)**:
  - 1 file `.exe` mandiri (**4.509,5 KB / 4,404 MB**, termasuk font Times New Roman tertanam di dalam biner) di `dist/AutoHotkey-Browser.exe`, tanpa installer, tanpa menyalin file ke `AppData`, tanpa menulis Windows Registry, dan tanpa panggilan `powershell`.
  - Konfigurasi opsional hanya ditulis ke `autohotkey-browser.conf` di samping `.exe` saat pengguna menekan **Simpan perubahan** (`browsers=` + `lang=id|en`); mendukung override memori lewat CLI `--browsers firefox,chrome,zen` serta mode tray `--minimized` / `--tray`.
- **Navigasi Tab Berurutan (`Alt+Tab` / `Alt+Shift+Tab`)**:
  - Pure-Rust state machine (`src/core/state_machine.rs`) memetakan `Alt+Tab` menjadi `Ctrl+PageDown` (`VK_NEXT` dengan `KEYEVENTF_EXTENDEDKEY`) agar perpindahan tab selalu berurutan (Tab 1 → Tab 2 → Tab 3 → Tab 4) di Firefox, Chrome, Edge, Brave, Opera, dan browser kustom—bahkan saat `browser.ctrlTab.sortByRecentlyUsed` aktif di Firefox.
  - `Alt+Shift+Tab` melepas Shift logis sementara di sekitar `Ctrl+PageUp` (`VK_PRIOR`) lalu memulihkannya sehingga tab mundur tanpa memicu reorder tab Firefox (`Ctrl+Shift+PageUp`).
  - Mempertahankan pelacakan fisik `LeftAlt`/`RightAlt`, fallback `LLKHF_ALTDOWN`, mask key `0xE8`, filter event injeksi (`LLKHF_INJECTED` + `dwExtraInfo`), cache foreground per `HWND` via `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`, watchdog `100 ms`, dan `emergency_release_ctrl()` pada panic hook.
- **Pindah Aplikasi Native MRU (``Alt+` `` / `Alt+~`)**:
  - Menekan ``Alt+` `` 1x langsung berpindah ke aplikasi sebelumnya (mis. Firefox ke VSCode) bebas blokir UIPI via `EnumWindows` + `DWMWA_CLOAKED` + `MruTracker` + `SwitchToThisWindow`.
  - Menahan `Alt` sambil menekan `` ` `` atau `Tab` (tambah `Shift` untuk mundur, `Esc` untuk batal) menampilkan overlay Win32 `WS_EX_NOACTIVATE` bersudut bulat Windows 11 (`DWMWCP_ROUND`) lengkap dengan ikon aplikasi asli 24×24 (`SendMessageTimeoutW(WM_GETICON)` → `GetClassLongPtrW` → `SHGetFileInfoW`).
- **Jendela Utama & Menu Tray Liquid Glass Transparan (`WS_EX_LAYERED` + `UpdateLayeredWindow`)**:
  - Membuka `dist/AutoHotkey-Browser.exe` menampilkan jendela frameless **Liquid Glass** (`src/ui/glass_canvas.rs` + `src/ui/main_window.rs`) berbasis `WS_EX_LAYERED` + `UpdateLayeredWindow` (`ULW_ALPHA`, premultiplied 32-bit BGRA, Per-Monitor DPI v2) agar kaca benar-benar tembus pandang per-piksel secara real-time di Windows 10 & Windows 11 (bebas fallback abu-abu solid DWM/Battery Saver, bebas titlebar buram), lengkap dengan shadow mengambang, rim kristal Fresnel diagonal 135°, drag jendela dari area kaca kosong, dan tombol kaca `—` / `×`.
  - Renderer pure-Rust anti-aliased SDF menghadirkan **Liquid Glass toggle** (`draw_liquid_toggle`, hijau emerald `#34C759` saat ON, kaca asap transparan saat OFF, kapsul memanjang yang membesar menjadi lensa kaca bening refraktif saat ditekan/digeser, mendukung klik dan drag horizontal + animasi pegas 60fps on-demand).
  - Dukungan bilingual penuh **Indonesia / English (`ID | EN`)**: toggle kapsul interaktif di jendela utama menerjemahkan jendela utama, menu tray, dan overlay ``Alt+` `` secara real-time (`src/ui/i18n.rs`), disimpan di `autohotkey-browser.conf` (`lang=id|en`).
  - Overlay switcher aplikasi ``Alt+` `` (`src/ui/switcher_overlay.rs`) dirombak ke `WS_EX_LAYERED | WS_EX_NOACTIVATE` + `UpdateLayeredWindow` transparan Liquid Glass senada dengan jendela utama, lengkap dengan kompositor alpha ikon aplikasi asli (`GlassCanvas::draw_hicon`).
  - Menu klik kanan system tray diganti dari `TrackPopupMenu` buram ke popup layered **Liquid Glass transparan** (`src/ui/tray_menu.rs`) dengan mini toggle interaktif yang tersinkronisasi langsung dengan jendela utama.
  - Panel kepercayaan **Open Source · Lisensi MIT · Tanpa Pengambilan Data** dilengkapi ikon perisai privasi, tombol **MIT** ke dokumen lisensi, dan tombol ikon **GitHub Invertocat (`Tama-Roosevelt`)** yang membuka `https://github.com/Tama-Roosevelt` via `ShellExecuteW` native.
  - Perbaikan bug klik: `state.pressed` diekstrak sebelum `ReleaseCapture()` agar dispatch sinkron `WM_CAPTURECHANGED` tidak menghapus state klik tombol/toggle.
  - Menjalankan ulang `AutoHotkey-Browser.exe` saat sudah aktif di tray otomatis membangunkan dan memfokuskan jendela utama (`WM_WAKE_MAIN_WINDOW`); klik kiri atau klik ganda ikon tray juga membuka jendela utama.
  - Tipografi keseluruhan UI (jendela utama, menu klik kanan tray, dan overlay ``Alt+` ``) memakai font **Times New Roman** dari `assets/Times New Roman/` (`times.ttf`, `timesbd.ttf`, `timesi.ttf`, `timesbi.ttf`) yang dimuat khusus di memori proses via `AddFontMemResourceEx` (`src/ui/font.rs`) tanpa menulis ke `%WINDIR%\Fonts` atau Registry, dan dirender dengan **2× supersampled `CLEARTYPE_NATURAL_QUALITY`** + *2×2 subpixel box-downsampling* (`src/ui/glass_canvas.rs`) untuk melewati tabel TrueType `gasp` (`<=17 ppem`) sehingga huruf tetap halus pada segala ukuran.
  - Ikon aplikasi native tertanam ke resource PE `.rsrc` (`build.rs` + `assets/app.ico`, multi-resolusi 16–256px dari siluet tab oranye/slate brand) sehingga Windows Explorer, Taskbar, shortcut Startup, dan pemilih aplikasi menampilkan ikon resmi `AutoHotkey-Browser.exe`.
  - Ikon system tray 32×32 berbasis *4×4 supersampled SDF anti-aliasing* dengan RAII `DestroyIcon`.
  - Auto-start opsional via shortcut `.lnk` di `FOLDERID_Startup` menggunakan COM native `IShellLinkW` + `IPersistFile` (`src/platform/startup.rs`) dengan argumen `--minimized` agar saat laptop menyala aplikasi langsung berjalan tenang di tray, tersedia dari jendela utama, menu tray Liquid Glass, dan CLI `--enable-startup` / `--disable-startup`.

### Keamanan & Verifikasi
- Seluruh skill global (`antislop`, `antislop-code`, `antislop-ui`, `rust-best-practices`, `rust-review`) dan 9 skill lokal proyek di `.agents/skills/` (`frontend-design`, `web-design-guidelines`, `eframe-project`, `egui-ui-design`, `egui-kittest`, `tauri-architecture`, `tauri-rust`, `tauri-frontend`, `tauri-security`) dipindai **NVIDIA SkillSpector (`v2.13.9`)** dan lulus rekomendasi `SAFE`.
- Skill yang mendapat rekomendasi `DO NOT INSTALL` oleh SkillSpector (`impeccable` 100/100 CRITICAL, `design-system` 51/100 HIGH, dan paket skrip `ui-ux-pro-max`) ditolak otomatis oleh gerbang keamanan.
- Aturan workspace always-on aktif di `AGENTS.md`.
- Zero-Registry/PowerShell/AppData check (`Select-String` di `src/**/*.rs`): **0 kecocokan**.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan **29/29 unit test** lulus.
