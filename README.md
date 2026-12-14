# AutoHotkey-Browser

<div align="center">
  <img src="docs/autohotkey-browser-banner.svg" alt="AutoHotkey-Browser — Alt+Tab for sequential browser tabs and Alt+Backtick for app switching" width="100%">

  <br>

  [![Release](https://img.shields.io/badge/release-v1.0.0-ff6b00?style=for-the-badge)](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases)
  [![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4?style=for-the-badge&logo=windows11&logoColor=white)](#build-from-source)
  [![Rust](https://img.shields.io/badge/Rust-Portable%20Win64-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
  [![License](https://img.shields.io/badge/license-MIT-22a06b?style=for-the-badge)](LICENSE)

  **Use `Alt+Tab` for sequential browser tabs (`1 → 2 → 3 → 4`) in Firefox/Chrome and ``Alt+` `` to switch apps with real icons — written in pure Rust, transparent Liquid Glass UI, bilingual `ID | EN`, zero-install, zero-Registry, zero telemetry.**

  **[English](#english-documentation)** · **[Bahasa Indonesia](#dokumentasi-bahasa-indonesia)** · [Releases](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases) · [Architecture](docs/ARCHITECTURE.md) · [Changelog](docs/CHANGELOG.md)
</div>

---

## English Documentation

### About AutoHotkey-Browser

**AutoHotkey-Browser v1.0.0** is a portable zero-install Windows 10/11 desktop utility written in **Rust** (`windows-sys`, Win32 native):

- **Zero-install & zero-Registry**: runs from a single **4.4 MB** executable (including embedded Times New Roman typography and native PE app icon), never installs services, never writes to `AppData`, and never touches the Windows Registry (`HKCU\...\Run` or otherwise).
- **100% Open Source & zero telemetry**: source code under the [MIT License](LICENSE), zero network calls, zero analytics.
- **Sequential browser tabs**:
  - `Alt+Tab` advances sequentially (`Ctrl+PageDown`) so Tab 1 always moves to Tab 2, Tab 3, Tab 4—bypassing Firefox's MRU setting (`browser.ctrlTab.sortByRecentlyUsed`).
  - `Alt+Shift+Tab` steps backward (`Ctrl+PageUp`) while temporarily releasing `Shift` so Firefox never reorders tabs.
- **Native MRU app switcher (``Alt+` `` / `Alt+~`)**:
  - Press ``Alt+` `` once to jump straight back to your previous app (e.g., Firefox to VS Code) without Windows UIPI blocking.
  - Hold `Alt` + tap `` ` `` or `Tab` (`Shift` to step back, `Esc` to cancel) to browse open apps in a transparent **Liquid Glass** overlay with real 24×24 application icons.
- **Bilingual `ID | EN` UI**: switch instantly between **Indonesian** and **English** across the main window, transparent tray menu, and ``Alt+` `` overlay.

> [!NOTE]
> **Why a portable desktop executable instead of a browser extension?**
> On Windows, `Alt+Tab` is intercepted by the OS Desktop Window Manager before key events reach Chrome or Firefox. Browser extensions are forbidden from overriding `Alt+Tab`. A portable Rust utility keeps zero footprint when closed.

### Key Features

| Feature | Details |
|---|---|
| Zero-install & zero-Registry | Single portable `.exe` (**4,509.5 KB / 4.404 MB**); optional `autohotkey-browser.conf` saved next to the `.exe` only when clicking **Save changes**. |
| Sequential `Alt+Tab` | Sends `Ctrl+PageDown` / `Ctrl+PageUp` (`VK_NEXT` / `VK_PRIOR`) for reliable left-to-right tab order in Firefox, Chrome, Edge, Brave, Opera, and custom browsers. |
| Transparent ``Alt+` `` App Switcher | Jump immediately on single tap or choose visually from a `WS_EX_LAYERED` transparent Liquid Glass overlay displaying real extracted app icons. |
| Transparent Liquid Glass UI | Frameless layered glass main window, interactive `ID \| EN` pill, refractive green/smoke toggle switches (click or drag), transparent tray menu, and 2× supersampled smooth Times New Roman typography loaded privately in memory (`AddFontMemResourceEx`). |
| Registry-free Startup | Optional **Start with Windows** toggle creates/removes a `.lnk` (`--minimized`) in Windows `FOLDERID_Startup` via native COM `IShellLinkW`. |
| Anti-stuck Ctrl watchdog | Automatically releases virtual `Ctrl` on `Alt` release, focus change (`EVENT_SYSTEM_FOREGROUND`), disable, panic, or Windows shutdown. |

### Download & Run

1. Download `AutoHotkey-Browser.exe` from [Releases](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases) (or build from source via `.\build.ps1`).
2. Place `AutoHotkey-Browser.exe` anywhere and double-click it—no installer needed.
3. Toggle `ID | EN` at the top right for your preferred language, choose target browsers or add custom process names (`zen, vivaldi, arc`), and click **Save changes**.
4. Click **To Tray** (or `×` / `Esc`) to keep remapping running quietly in the system tray. Right-click the tray icon for the transparent Liquid Glass quick menu, or re-open the `.exe` anytime to bring the main window back.

> [!IMPORTANT]
> Release binaries are unsigned, so Windows SmartScreen may show an *Unknown publisher* prompt on first launch. You can audit the complete Rust source code and build the binary yourself.

### Uninstall

1. Disable **Start with Windows** if enabled, then click **Exit** from the tray menu.
2. Delete `AutoHotkey-Browser.exe` (and `autohotkey-browser.conf` if present). Nothing remains in Windows Registry or `AppData`.

### Keyboard Shortcuts & CLI

| Shortcut (when target browser is focused) | Action |
|---|---|
| `Alt+Tab` | Next tab sequentially (hold `Alt` + tap `Tab` repeatedly) |
| `Alt+Shift+Tab` | Previous tab sequentially |
| ``Alt+` `` (single tap then release `Alt`) | Switch immediately to previous Windows application |
| Hold `Alt`, tap `` ` `` or `Tab` | Open transparent Liquid Glass MRU app switcher |
| ``Alt+Shift+` `` | Step backward in app switcher |
| `Esc` (overlay visible) | Cancel app switching |

```powershell
.\AutoHotkey-Browser.exe --minimized
.\AutoHotkey-Browser.exe --browsers firefox,chrome,zen
.\AutoHotkey-Browser.exe --enable-startup
.\AutoHotkey-Browser.exe --disable-startup
.\AutoHotkey-Browser.exe --version
```

---

## Dokumentasi Bahasa Indonesia

### Tentang AutoHotkey-Browser

**AutoHotkey-Browser v1.0.0** adalah utilitas desktop Windows 10/11 **portable zero-install** yang ditulis penuh menggunakan **Rust** dan Win32 API:

- Tidak membutuhkan installer maupun hak Administrator.
- Tidak menyalin file ke `AppData`, tidak menulis Windows Registry (`HKCU\...\Run` maupun kunci konfigurasi), dan **0% pengambilan data / telemetri**.
- Ukuran biner tunggal **4,4 MB** (sudah menyematkan 4 berkas font **Times New Roman** di memori via `AddFontMemResourceEx` serta ikon aplikasi native `.rsrc`).

Ketika browser target aktif:
- `Alt+Tab` berpindah ke tab berikutnya secara berurutan (`Ctrl+PageDown`), sehingga Tab 1 selalu menuju Tab 2 → Tab 3 → Tab 4 meski fitur MRU Firefox (`browser.ctrlTab.sortByRecentlyUsed`) aktif.
- `Alt+Shift+Tab` berpindah ke tab sebelumnya (`Ctrl+PageUp`) tanpa memicu pemindahan posisi tab di Firefox.
- ``Alt+` `` (tombol `~` / `` ` `` di atas `Tab`) berpindah ke aplikasi Windows lain (seperti VS Code) lewat overlay **Liquid Glass transparan** lengkap dengan ikon aplikasi asli.

Di luar browser, `Alt+Tab` dan ``Alt+` `` diteruskan 100% normal ke Windows.

### Cara Pakai & Hapus

1. Unduh `AutoHotkey-Browser.exe` dari halaman [Releases](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases) lalu jalankan langsung.
2. Jendela utama **Liquid Glass transparan** langsung terbuka; tersedia toggle **ID | EN** di kanan atas, daftar browser target, input proses tambahan, dan toggle **Buka saat menyala** (membuat shortcut `.lnk` `--minimized` di `FOLDERID_Startup` via COM `IShellLinkW`, tanpa Registry).
3. Klik **Ke Tray** (`×` / `Esc`) untuk menjalankan di latar belakang. Klik kanan ikon tray untuk membuka menu Liquid Glass transparan, atau buka ulang `.exe` untuk memanggil jendela utama.
4. Untuk menghapus permanen: matikan **Buka saat menyala**, pilih **Keluar**, lalu hapus `AutoHotkey-Browser.exe` dan `autohotkey-browser.conf`.

---

## How It Works

```mermaid
flowchart LR
    A["Keyboard Input"] --> B{"Target browser active?"}
    B -- No --> C["Pass through normally to Windows"]
    B -- Yes --> D{"Shortcut pressed?"}
    D -- "Alt+Tab / Alt+Shift+Tab" --> E["Hold virtual Ctrl + PageDown / PageUp"]
    E --> F{"Physical Alt still held?"}
    F -- Yes --> E
    F -- No --> G["Release Ctrl + mask key 0xE8"]
    D -- "Alt+Backtick (~)" --> H["Transparent Liquid Glass MRU switcher"]
    H --> I["Release Alt to focus target app"]
```

Implementation relies on `WH_KEYBOARD_LL` (`SetWindowsHookExW`), `SetWinEventHook` (`EVENT_SYSTEM_FOREGROUND` for foreground caching and MRU tracking), `EnumWindows` + `DWMWA_CLOAKED` + `SwitchToThisWindow` (UIPI-safe), `WS_EX_LAYERED` + `UpdateLayeredWindow` (`ULW_ALPHA`), and `SendInput` tagged with `dwExtraInfo` + `LLKHF_INJECTED` filtering.

## Build from Source

### Requirements

- Windows 10 or Windows 11 x64
- Rust toolchain (`rustc`, `cargo`, `clippy`, `rustfmt` — supports `x86_64-pc-windows-gnu` without requiring Visual Studio)

### Clone & Build

```powershell
git clone https://github.com/Tama-Roosevelt/AutoHotkey_Browser.git
cd AutoHotkey_Browser
.\build.ps1
```

`build.ps1` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release`, then copies the finished portable binary to `dist\AutoHotkey-Browser.exe`.

## Project Structure

```text
AutoHotkey_Browser/
├── Cargo.toml                     # Rust crate manifest (v1.0.0) & release LTO + strip profile
├── build.rs                       # Pure-Rust x64 COFF compiler embedding assets/app.ico into PE .rsrc
├── build.ps1                      # Format, clippy, unit tests, and release build
├── AGENTS.md                      # Always-on workspace engineering & security rules
├── assets/
│   ├── Times New Roman/           # 4 bundled TTF files loaded in-memory via AddFontMemResourceEx
│   └── app.ico                    # Multi-resolution app icon (16, 24, 32, 48, 64, 256px)
├── src/
│   ├── main.rs                    # Windows GUI entry point & CLI (--minimized, --browsers, --enable/disable-startup)
│   ├── app.rs                     # Hook orchestration, state machine, DPI awareness, wake-on-relaunch, i18n, shutdown
│   ├── config/
│   │   └── mod.rs                 # Portable autohotkey-browser.conf reader/writer (browsers + lang, zero Registry)
│   ├── core/
│   │   ├── mod.rs
│   │   ├── browser_filter.rs      # Process name normalization (.exe strip, CSV) + unit tests
│   │   └── state_machine.rs       # Pure-Rust keyboard state machine + unit tests
│   ├── platform/
│   │   ├── mod.rs
│   │   ├── foreground.rs          # HWND-cached foreground browser detection
│   │   ├── hook.rs                # RAII WH_KEYBOARD_LL & SetWinEventHook (catch_unwind)
│   │   ├── input.rs               # SendInput batching & emergency Ctrl release
│   │   ├── single_instance.rs     # Named mutex guard
│   │   ├── startup.rs             # Optional Startup shortcut via COM IShellLinkW (zero Registry)
│   │   └── window_switcher.rs     # MRU tracker, EnumWindows + real icons, SwitchToThisWindow
│   └── ui/
│       ├── mod.rs
│       ├── font.rs                # In-memory Times New Roman loader (zero Windows Fonts write)
│       ├── glass_canvas.rs        # Premultiplied BGRA SDF renderer (Liquid Glass shell, toggles, HICON alpha, GitHub mark)
│       ├── i18n.rs                # Complete Indonesian & English static UI string tables
│       ├── icon.rs                # 32x32 4x4 supersampled SDF tray icon + RAII DestroyIcon
│       ├── main_window.rs         # Frameless layered Liquid Glass dashboard + ID/EN & MIT/GitHub bar
│       ├── switcher_overlay.rs    # Layered WS_EX_NOACTIVATE transparent Liquid Glass Alt+` overlay
│       ├── tray.rs                # System tray, wake-on-relaunch, 100ms watchdog
│       └── tray_menu.rs           # Layered transparent Liquid Glass right-click tray menu
├── docs/
│   ├── ARCHITECTURE.md            # Internal architecture & Win32 unsafe boundary reference
│   ├── CHANGELOG.md               # Release changelog
│   └── autohotkey-browser-banner.svg
├── CONTRIBUTING.md
├── LICENSE
└── skill.md
```

## Contributing & License

- Contribution guide: [CONTRIBUTING.md](CONTRIBUTING.md)
- Technical architecture: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Changelog: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Licensed under the [MIT License](LICENSE).

<div align="center">
  Built by <a href="https://github.com/Tama-Roosevelt">Tama Roosevelt</a> for Windows power users.
</div>
