# Skill & Arsitektur Proyek: AutoHotkey-Browser (Rust v1.0.0 Portable)

Dokumen ini menjadi acuan teknis tunggal proyek **AutoHotkey-Browser** berbasis **Rust v1.0.0 Portable Zero-Install** (4,404 MB dengan aset font tertanam).

---

## 1. Ringkasan Proyek

| Atribut | Nilai |
|---|---|
| **Nama Aplikasi** | `AutoHotkey-Browser` |
| **Versi** | `1.0.0` (`Cargo.toml`) |
| **Bahasa & Target** | Rust 2021 (`1.100.1`, `x86_64-pc-windows-gnu`), `windows-sys` v0.59 |
| **Model Distribusi** | **Portable Zero-Install** (1 file EXE, tanpa installer, tanpa Registry; shortcut Startup opsional via COM `FOLDERID_Startup`) |
| **Ukuran Biner Rilis** | **4.509,5 KB (4,404 MB)** di `dist/AutoHotkey-Browser.exe` (termasuk aset font Times New Roman & ikon PE) |
| **Lisensi** | MIT License |

### Keputusan Arsitektur: Mengapa Portable Desktop EXE, Bukan Ekstensi Browser
Di Windows, `Alt+Tab` ditangani pada level OS oleh Windows Desktop Window Manager (`explorer.exe`) sebelum event keyboard diteruskan ke Chrome atau Firefox. WebExtensions (Chrome Manifest V3 & Firefox) tidak diizinkan mengikat `Alt+Tab`. Untuk mempertahankan pintasan `Alt+Tab` asli ala Microsoft Edge tanpa meninggalkan jejak sistem, aplikasi dibangun sebagai biner Rust portable yang hanya hidup di RAM selama dijalankan.

---

## 2. Struktur Kode & Pemisahan Tanggung Jawab

```text
assets/
├── Times New Roman/           # 4 berkas TTF Times New Roman dimuat di memori via AddFontMemResourceEx
└── app.ico                    # Ikon aplikasi multi-resolusi (16..256px) untuk Windows PE .rsrc
build.rs                       # Compiler resource COFF x64 pure-Rust menyematkan assets/app.ico ke EXE
src/
├── main.rs                    # Entry point (#![windows_subsystem = "windows"]) + parser CLI
├── app.rs                     # Koordinasi thread-local RuntimeState, loop pesan, dan shutdown
├── config/
│   └── mod.rs                 # Baca/tulis autohotkey-browser.conf di samping EXE (tanpa Registry)
├── core/                      # PURE RUST (0 import Win32; seluruhnya diuji oleh cargo test)
│   ├── mod.rs
│   ├── browser_filter.rs      # Normalisasi nama proses (lowercase, trim, strip .exe, CSV)
│   └── state_machine.rs       # Mesin status Alt+Tab -> Ctrl+PageDown/PageUp, Alt+` app switcher, watchdog
├── platform/                  # Boundary unsafe Win32 terisolasi dengan komentar // SAFETY:
│   ├── mod.rs
│   ├── foreground.rs          # ForegroundCache per HWND + OpenProcess/QueryFullProcessImageNameW
│   ├── hook.rs                # RAII WH_KEYBOARD_LL & EVENT_SYSTEM_FOREGROUND + catch_unwind
│   ├── input.rs               # SendInput batch, dwExtraInfo signature, emergency_release_ctrl
│   ├── single_instance.rs     # CreateMutexW("AutoHotkey-Browser-UniqueMutex-99218")
│   ├── startup.rs             # Shortcut Startup via COM IShellLinkW (--minimized) + FOLDERID_Startup (tanpa Registry)
│   └── window_switcher.rs     # MRU tracker, EnumWindows + DWMWA_CLOAKED, Rc<OwnedIcon>, SwitchToThisWindow
└── ui/                        # Win32 native UI Liquid Glass (WS_EX_LAYERED + UpdateLayeredWindow + SDF ARGB)
    ├── mod.rs
    ├── font.rs                # Loader in-memory Times New Roman (AddFontMemResourceEx + RAII Drop)
    ├── glass_canvas.rs        # Renderer premultiplied 32-bit BGRA SDF (shell kaca, rim 135°, toggle lensa & ID|EN, HICON, GitHub/MIT)
    ├── i18n.rs                # Kamus string UI Bahasa Indonesia & Inggris (ID / EN)
    ├── icon.rs                # Ikon tray 32x32 4x4 supersampled SDF + RAII DestroyIcon
    ├── main_window.rs         # Jendela frameless Liquid Glass, drag kaca, toggle ID|EN, klik/drag, MIT & GitHub link
    ├── switcher_overlay.rs    # Overlay layered WS_EX_LAYERED | WS_EX_NOACTIVATE Liquid Glass berikon aplikasi 24x24
    ├── tray.rs                # Shell_NotifyIconW, WM_WAKE_MAIN_WINDOW, klik buka jendela/tray_menu, watchdog 100ms
    └── tray_menu.rs           # Popup menu klik kanan tray Liquid Glass transparan (WS_EX_LAYERED) + mini toggle live
```

---

## 3. Invarian Teknis yang Wajib Dijaga

1. **Pelacakan Alt Fisik**: Status Alt (`left_alt_down`, `right_alt_down`) wajib dilacak dari event *non-injected* di `KeyboardStateMachine`, bukan dari `GetAsyncKeyState(VK_MENU)`, karena `SendInput` sengaja melepas Alt secara logis saat siklus pertama agar browser tidak menerima `Ctrl+Alt+Tab`.
2. **Bootstrap `LLKHF_ALTDOWN`**: Jika aplikasi baru dijalankan saat `Alt` sudah ditahan, flag `LLKHF_ALTDOWN` pada event `VK_TAB` menyetel status Alt fisik sebagai fallback.
3. **Menu Mask Key (`0xE8`)**: Dikirim segera setelah pelepasan Alt logis dan pelepasan Ctrl agar menu bar Firefox tidak aktif saat pengguna melepas `Alt`.
4. **Anti Loop `SendInput`**: Event dengan `LLKHF_INJECTED`, `LLKHF_LOWER_IL_INJECTED`, atau `dwExtraInfo == 0x4148_4252` langsung diteruskan ke `CallNextHookEx`.
5. **Navigasi Tab Berurutan & Key-Repeat**: Penekanan `Tab` (termasuk auto-repeat) selama `Ctrl` virtual ditahan mengirim `Ctrl+PageDown` (`VK_NEXT` extended) dan `Alt+Shift+Tab` mengirim `Ctrl+PageUp` (`VK_PRIOR` extended, dengan pelepasan Shift sementara agar Firefox tidak memicu reorder tab) sehingga urutan tab selalu kiri-ke-kanan melewati MRU Firefox.
6. **Bebas Re-entrancy `RefCell`**: `app.rs` wajib mengekstrak `HookDecision` / `Vec<SyntheticOp>`, menjatuhkan pinjaman `RefCell` sepenuhnya, baru memanggil `execute_ops` (`SendInput`).
7. **Keamanan FFI (`rust-review`)**: Seluruh callback `extern "system"` (`keyboard_proc`, `win_event_proc`, `tray_wnd_proc`, `tray_menu_wnd_proc`, `main_wnd_proc`, `overlay_wnd_proc`) dibungkus `std::panic::catch_unwind` agar tidak terjadi unwind lintas batas ABI; `emergency_release_ctrl()` memakai `AtomicBool` agar aman dipanggil dari panic hook.
8. **Jaminan Zero-Install & Zero-Registry**: Dilarang menambah kode Registry (`RegOpen*`, `RegSet*`, `RegCreate*`), `AppData`, atau shell-out `powershell`. File `autohotkey-browser.conf` hanya dibuat bila pengguna menekan **Simpan perubahan** pada jendela utama.

---

## 4. Kontrak Konfigurasi & CLI

- **CLI**:
  - Tanpa argumen: Membuka jendela aplikasi utama (atau membangunkan jendela instance yang sudah berjalan di tray).
  - `--minimized` / `--tray`: Langsung berjalan tenang di system tray tanpa menampilkan jendela utama (digunakan otomatis oleh shortcut Startup Windows).
  - `--browsers <csv>`: Menimpa daftar browser target hanya di memori (tidak membaca/menulis disk).
  - `--enable-startup` / `--disable-startup`: Membuat atau menghapus shortcut `.lnk` di `FOLDERID_Startup`.
  - `--version` / `-V`: Menampilkan versi aplikasi.
  - `--help` / `-h`: Menampilkan bantuan penggunaan.
- **Konfigurasi Portable**:
  - Lokasi: `autohotkey-browser.conf` di folder yang sama dengan `AutoHotkey-Browser.exe`.
  - Default tanpa file config: `firefox,chrome,msedge,brave,opera`.
  - Format: `browsers=firefox,chrome,msedge,brave,opera` dan `lang=id` atau `lang=en`.

---

## 5. Agent & Skill Terpasang (Terverifikasi NVIDIA SkillSpector)

Sebelum menulis ulang proyek ini, seluruh skill eksternal dipindai dengan **NVIDIA SkillSpector (`v2.13.9`)** dan dipasang ke `C:\Users\USER\.agents\skills\`:

| Skill | Sumber | Lokasi | Tujuan di Proyek |
|---|---|---|---|
| `antislop`, `antislop-code`, `antislop-ui` | `miqdadbadjuber/anti-slop` | Global (`~/.agents/skills/`) | Menjaga komentar, kode, dan UI bebas boilerplate generik |
| `rust-best-practices` | `pedronauck/skills` | Global (`~/.agents/skills/`) | Idiom ownership, `Result`, Clippy, struktur test Rust |
| `rust-review` | `trailofbits/skills` | Global (`~/.agents/skills/`) | Audit keamanan `unsafe`, batas FFI (`catch_unwind`), RAII handle & GDI |
| `frontend-design` | `anthropics/skills` | Proyek (`.agents/skills/`) | Arah visual, tipografi, dan hirarki UI jendela aplikasi |
| `web-design-guidelines` | `vercel-labs/agent-skills` | Proyek (`.agents/skills/`) | Standar aksesibilitas, fokus keyboard, dan konsistensi komponen |
| `eframe-project`, `egui-ui-design`, `egui-kittest` | `gregorycarnegie/egui-agent-skills` | Proyek (`.agents/skills/`) | Arsitektur, desain, dan pengujian UI otomatis untuk GUI Rust `egui` |
| `tauri-architecture`, `tauri-rust`, `tauri-frontend`, `tauri-security` | `fxckcode/tauri-skills` | Proyek (`.agents/skills/`) | Arsitektur, IPC Rust, frontend, dan keamanan untuk GUI `Tauri 2` |

---

## 6. Gate Verifikasi Wajib

1. `Select-String -Path "src\**\*.rs" -Pattern "RegOpen|RegSet|RegCreate|powershell|AppData"` → **0 kecocokan**.
2. `cargo fmt --check` → exit code `0`.
3. `cargo clippy --all-targets -- -D warnings` → exit code `0`.
4. `cargo test` → seluruh unit test (`core::browser_filter`, `core::state_machine`, `config`, `cli`) lulus.
5. `.\build.ps1` → menghasilkan `dist\AutoHotkey-Browser.exe`.
6. **Pengujian Manual Windows Asli**: Verifikasi `Alt+Tab` normal di luar browser, perpindahan 3+ tab di Firefox & Chrome, `Alt+Shift+Tab`, menu bar Firefox tidak muncul saat `Alt` dilepas, serta dialog Pengaturan dan tray `Keluar`.
