---
description: Always-on engineering rules, mandatory pre-execution skill workflow, security gates, and documentation sync for AutoHotkey-Browser.
---

# AutoHotkey-Browser — Workspace Agent Rules

Aturan ini selalu aktif pada setiap prompt di repositori `AutoHotkey-Browser`. Sebelum mengeksekusi perubahan apa pun, agent wajib menjalankan alur prapemeriksaan, memuat skill yang sesuai, menegakkan invarian proyek, dan menyajikan laporan verifikasi detail.

## 1. Alur Wajib Sebelum Eksekusi (Pre-Execution Checklist)

Setiap kali menerima permintaan baru pada proyek ini:
1. **Baca Konteks Proyek Terlebih Dahulu**:
   - Baca `skill.md`, `docs/CHANGELOG.md`, dan `docs/ARCHITECTURE.md` bila konteks belum ada di sesi aktif agar tidak mengulang kesalahan atau menyimpang dari arsitektur.
2. **Aktifkan Skill/Agent Secara Otomatis Sesuai Jenis Tugas**:
   - **Semua perubahan kode, komentar, dokumentasi, atau UI**: baca dan terapkan `antislop` + `antislop-code` (serta `antislop-ui` jika menyentuh antarmuka).
   - **Desain & pengembangan UI/UX jendela aplikasi**: aktifkan skill lokal `.agents/skills/frontend-design` dan `.agents/skills/web-design-guidelines` (serta plugin `Mobbin` untuk referensi layar nyata bila dibutuhkan).
   - **Pengembangan GUI Desktop Rust**:
     - Jika memakai `egui`/`eframe`: aktifkan `.agents/skills/eframe-project`, `.agents/skills/egui-ui-design`, dan `.agents/skills/egui-kittest`.
     - Jika memakai `Tauri 2`: aktifkan `.agents/skills/tauri-architecture`, `.agents/skills/tauri-rust`, `.agents/skills/tauri-frontend`, dan `.agents/skills/tauri-security`.
   - **Perubahan kode Rust (`src/**/*.rs`, `Cargo.toml`)**: baca dan terapkan `rust-best-practices` (ownership, `Result`, Clippy, testing) dan `rust-review` (audit `unsafe`, `// SAFETY:`, `catch_unwind` di batas FFI, RAII `Drop`, bebas re-entrancy `RefCell`).
   - **Investigasi bug / regresi**: terapkan `investigate-first` sebelum mengedit, lalu `surgical-patch` untuk perbaikan terarah.
   - **Fitur baru**: terapkan `lean-build` agar tidak overbuilding.
   - **Penambahan skill/plugin eksternal atau perubahan `skill.md`**: jalankan `skillspector scan <target> --no-llm` terlebih dahulu sebagai gerbang keamanan. Tolak seluruh skill yang mendapat rekomendasi `DO NOT INSTALL`.
   - **Sebelum menutup tugas**: terapkan `verify-and-stop` untuk membuktikan seluruh gate lulus.

## 2. Invarian Keras Proyek (Jangan Pernah Dilanggar)

1. **Portable Zero-Install & Zero-Registry**:
   - Dilarang menambah kode Windows Registry (`RegOpen*`, `RegSet*`, `RegCreate*`), `AppData` hardcode, installer, penyalinan `.exe`, atau panggilan `powershell`.
   - File `autohotkey-browser.conf` hanya boleh ditulis di samping `.exe` saat pengguna secara eksplisit menyimpan pengaturan.
   - Auto-start opsional hanya boleh menggunakan shortcut `.lnk` di `FOLDERID_Startup` via COM native `IShellLinkW` (`src/platform/startup.rs`).
2. **Keamanan Keyboard Hook & FFI**:
   - Jangan gunakan `GetAsyncKeyState(VK_MENU)` untuk mendeteksi `Alt` fisik selama siklus multi-tab; wajib gunakan pelacakan event non-injected di `KeyboardStateMachine`.
   - Pertahankan filter `LLKHF_INJECTED`, `LLKHF_LOWER_IL_INJECTED`, dan `dwExtraInfo == INJECTED_SIGNATURE`.
   - Pertahankan menu mask key `0xE8` dan `emergency_release_ctrl()` pada panic hook serta shutdown Windows.
   - Jangan pernah menahan borrow `RefCell` melintasi `SendInput`, `CallNextHookEx`, atau `TrackPopupMenu`.
   - Setiap blok `unsafe` wajib memiliki komentar `// SAFETY:` spesifik dan setiap callback `extern "system"` wajib dibungkus `std::panic::catch_unwind`.

## 3. Sinkronisasi Dokumentasi & Gate Verifikasi Wajib

Setelah perubahan kode selesai:
1. Perbarui `docs/CHANGELOG.md` (dan `docs/ARCHITECTURE.md` / `skill.md` jika arsitektur atau perilaku berubah).
2. Jalankan seluruh gate verifikasi berikut sebelum menyatakan selesai:
   - Pemeriksaan Zero-Registry/PowerShell: `Select-String` pada `src/**/*.rs` untuk `RegOpen|RegSet|RegCreate|powershell|AppData` harus **0 hasil**.
   - `cargo fmt --check` → exit code `0`.
   - `cargo clippy --all-targets -- -D warnings` → exit code `0` (0 warning).
   - `cargo test` → seluruh unit test lulus.
   - `.\build.ps1` → biner rilis `dist\AutoHotkey-Browser.exe` terbangun bersih.
3. **Format Laporan Akhir Detail**:
   - Sebutkan skill/agent yang dijalankan pada sesi tersebut.
   - Ringkas akar masalah (jika bug), daftar file yang diubah beserta tautan kliknya, hasil setiap perintah verifikasi (termasuk jumlah test lulus & ukuran biner faktual), serta item pengujian manual Windows yang masih perlu diuji langsung di desktop.
