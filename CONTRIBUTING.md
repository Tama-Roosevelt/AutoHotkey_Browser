# Panduan Kontribusi AutoHotkey-Browser

Kontribusi dalam bentuk laporan bug, usulan fitur, perbaikan dokumentasi, pengujian browser, maupun perubahan kode Rust sangat diterima.

## Daftar isi

- [Sebelum mulai](#sebelum-mulai)
- [Melaporkan bug](#melaporkan-bug)
- [Mengusulkan fitur](#mengusulkan-fitur)
- [Menyiapkan lingkungan](#menyiapkan-lingkungan)
- [Alur kontribusi](#alur-kontribusi)
- [Standar kode](#standar-kode)
- [Checklist pengujian](#checklist-pengujian)
- [Commit dan pull request](#commit-dan-pull-request)

## Sebelum mulai

1. Periksa [Issues](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/issues) untuk memastikan topik belum dilaporkan.
2. Baca [AGENTS.md](AGENTS.md), [skill.md](skill.md), dan [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) sebelum mengubah kode.
3. Jangan menyertakan data pribadi, kredensial, executable hasil build (`dist/`, `target/`), atau file konfigurasi lokal (`autohotkey-browser.conf`).

## Melaporkan bug

Sertakan informasi berikut agar masalah cepat direproduksi:

- Versi AutoHotkey-Browser (`AutoHotkey-Browser.exe --version`) dan versi Windows.
- Nama serta versi browser.
- Langkah reproduksi yang singkat dan berurutan.
- Perilaku yang diharapkan dan yang benar-benar terjadi.
- Jumlah tab/jendela serta kombinasi tombol (`Alt+Tab`, `Alt+Shift+Tab`, atau ``Alt+` ``).

## Mengusulkan fitur

Jelaskan masalah pengguna yang ingin diselesaikan, contoh penggunaan, dan dampaknya terhadap perilaku shortcut Windows serta prinsip portable zero-install.

## Menyiapkan lingkungan

### Persyaratan

- Windows 10 atau Windows 11 x64
- Rust toolchain (`rustc`, `cargo`, `clippy`, `rustfmt` — mendukung target `x86_64-pc-windows-gnu` tanpa Visual Studio)
- Git dan PowerShell

### Fork, clone, dan branch

```powershell
git clone https://github.com/<username>/AutoHotkey_Browser.git
cd AutoHotkey_Browser
git remote add upstream https://github.com/Tama-Roosevelt/AutoHotkey_Browser.git
git switch -c fix/nama-perbaikan
```

Gunakan prefix branch yang jelas: `fix/`, `feat/`, `docs/`, atau `refactor/`.

## Alur kontribusi

1. Sinkronkan branch dengan `upstream/main`.
2. Buat perubahan terarah untuk satu tujuan.
3. Jalankan gate verifikasi penuh sebelum commit:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
.\build.ps1
git diff --check
```

4. Perbarui [docs/CHANGELOG.md](docs/CHANGELOG.md) (dan [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) bila arsitektur berubah).
5. Commit memakai format Conventional Commits, lalu buka pull request ke branch `main`.

## Standar kode

- Tulis kode Rust 2021 idiomatik dengan `Result` untuk jalur fallible; hindari `unwrap()` di kode produksi.
- Jaga logika inti (`src/core/`) bebas import Win32 agar tetap 100% dapat diuji dengan `cargo test`.
- Isolasi seluruh `unsafe` Win32 di `src/platform/` dan `src/ui/`, wajib sertakan komentar `// SAFETY:` spesifik.
- Bungkus setiap callback `extern "system"` dengan `std::panic::catch_unwind`.
- Jangan menahan borrow `RefCell` melintasi `SendInput`, `CallNextHookEx`, atau `TrackPopupMenu`.
- Pertahankan prinsip **Zero-Registry & Zero-PowerShell**: dilarang menambah `RegOpen*`, `RegSet*`, `RegCreate*`, atau shell-out `powershell`.
- Jangan commit `target/`, `dist/`, `autohotkey-browser.conf`, atau pengaturan IDE.

## Checklist pengujian

- [ ] `cargo fmt --check` lulus tanpa diff.
- [ ] `cargo clippy --all-targets -- -D warnings` lulus dengan 0 warning.
- [ ] `cargo test` seluruh unit test lulus.
- [ ] `.\build.ps1` menghasilkan `dist\AutoHotkey-Browser.exe` bersih.
- [ ] `Alt+Tab` tetap normal ketika aplikasi non-browser aktif.
- [ ] `Alt+Tab` berpindah tab berurutan (1 -> 2 -> 3 -> 4) di Firefox, Chrome, dan browser target lain.
- [ ] `Alt+Shift+Tab` mundur berurutan tanpa menggeser posisi tab di Firefox.
- [ ] ``Alt+` `` menampilkan overlay ikon aplikasi dan berpindah ke aplikasi lain (mis. VSCode); `Esc` membatalkan.
- [ ] `Ctrl`, `Alt`, dan `Shift` tidak tersangkut setelah fokus berpindah, status nonaktif, atau aplikasi ditutup.
- [ ] Pengaturan tersimpan di `autohotkey-browser.conf` dan toggle Startup membuat/menghapus `.lnk` di folder Startup Windows tanpa Registry.

Pengujian keyboard hook tetap harus dilakukan pada Windows asli karena perilaku global input tidak dapat diverifikasi sepenuhnya oleh unit test.

## Commit dan pull request

Gunakan Conventional Commits:

```text
fix(tabs): enforce sequential tab switching in Firefox
feat(switcher): render native app icons in overlay
docs(readme): update Rust v1.0.0 usage guide
```

## Lisensi kontribusi

Dengan mengirim kontribusi, Anda menyetujui agar kontribusi didistribusikan di bawah [MIT License](LICENSE).
