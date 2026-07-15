# Panduan Kontribusi AutoHotkey-Browser

Terima kasih sudah meluangkan waktu untuk membantu AutoHotkey-Browser. Kontribusi dalam bentuk laporan bug, usulan fitur, perbaikan dokumentasi, pengujian browser, maupun perubahan kode sangat diterima.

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
2. Untuk perubahan besar, buat issue terlebih dahulu agar pendekatan teknis dapat didiskusikan.
3. Jangan menyertakan data pribadi, kredensial, executable hasil build, atau file konfigurasi lokal.
4. Bersikap jelas, ramah, dan fokus pada masalah teknis saat berdiskusi.

## Melaporkan bug

Laporan yang baik mempersingkat waktu reproduksi dan perbaikan. Sertakan:

- Versi AutoHotkey-Browser dan versi Windows.
- Nama serta versi browser.
- Langkah reproduksi yang singkat dan berurutan.
- Perilaku yang diharapkan dan yang benar-benar terjadi.
- Jumlah tab/jendela serta kombinasi tombol yang digunakan.
- Pesan error atau screenshot jika relevan.
- Informasi apakah masalah muncul pada installer atau mode portable.

Contoh judul issue:

```text
Alt+Shift+Tab melewati satu tab di Firefox 128
```

## Mengusulkan fitur

Jelaskan masalah pengguna yang ingin diselesaikan, bukan hanya bentuk implementasinya. Sertakan contoh penggunaan, alternatif yang sudah dicoba, dan kemungkinan dampaknya terhadap perilaku shortcut Windows.

## Menyiapkan lingkungan

### Persyaratan

- Windows 10/11 x64
- .NET 8 SDK atau lebih baru
- Inno Setup 6 jika perubahan menyentuh installer
- Git dan PowerShell

### Fork, clone, dan branch

```powershell
git clone https://github.com/<username>/AutoHotkey_Browser.git
cd AutoHotkey_Browser
git remote add upstream https://github.com/Tama-Roosevelt/AutoHotkey_Browser.git
git switch -c fix/nama-perbaikan
```

Gunakan prefix branch yang mudah dipahami:

| Jenis | Contoh |
|---|---|
| Perbaikan | `fix/multi-tab-cycling` |
| Fitur | `feat/browser-profile` |
| Dokumentasi | `docs/install-guide` |
| Refactor | `refactor/keyboard-state` |

## Alur kontribusi

1. Sinkronkan branch dengan `upstream/main`.
2. Buat perubahan sekecil mungkin untuk satu tujuan.
3. Build dan uji perubahan pada browser yang relevan.
4. Periksa diff agar tidak ada file hasil build atau perubahan tidak terkait.
5. Commit menggunakan format Conventional Commits.
6. Push ke fork dan buka pull request menuju branch `main`.

```powershell
git fetch upstream
git rebase upstream/main
dotnet build .\AutoHotkey-Browser.csproj -c Release
git diff --check
```

## Standar kode

- Pertahankan kompatibilitas dengan target `net8.0-windows`.
- Gunakan nullable reference types dan ikuti gaya C# yang sudah ada.
- Beri komentar pada interaksi Win32 yang tidak langsung terlihat tujuannya.
- Simpan delegate hook selama hook aktif agar tidak dikumpulkan garbage collector.
- Abaikan event keyboard hasil injeksi untuk mencegah loop `SendInput`.
- Pastikan setiap jalur keluar melepas tombol virtual dan hook Windows.
- Jangan menambahkan dependency baru tanpa alasan dan diskusi yang jelas.
- Jangan commit `bin/`, `obj/`, `artifacts/`, `dist/`, atau pengaturan IDE.

## Checklist pengujian

Jalankan pemeriksaan berikut sesuai cakupan perubahan:

- [ ] `dotnet build .\AutoHotkey-Browser.csproj -c Release` selesai tanpa error dan warning.
- [ ] `Alt+Tab` tetap normal ketika aplikasi non-browser aktif.
- [ ] `Alt+Tab` berpindah ke tab berikutnya pada browser yang dipilih.
- [ ] Menahan Alt dan menekan Tab berulang dapat mencapai tiga tab atau lebih.
- [ ] `Alt+Shift+Tab` bergerak ke arah sebaliknya.
- [ ] Ctrl, Alt, dan Shift tidak tersangkut setelah fokus berpindah atau aplikasi ditutup.
- [ ] Pengaturan browser tersimpan setelah aplikasi dijalankan ulang.
- [ ] Installer dan uninstaller berhasil jika file installer diubah.
- [ ] Source code tetap disertakan dalam folder instalasi.

Pengujian keyboard hook harus dilakukan pada Windows asli karena perilaku global input tidak dapat diverifikasi sepenuhnya hanya melalui unit test.

## Commit dan pull request

Gunakan Conventional Commits dengan subject singkat dalam bentuk imperatif:

```text
fix(tabs): preserve multi-tab cycling
feat(settings): add Vivaldi preset
docs(readme): clarify portable setup
```

Pull request sebaiknya berisi:

- Ringkasan perubahan dan alasan perubahan diperlukan.
- Langkah pengujian beserta hasilnya.
- Browser dan versi Windows yang diuji.
- Screenshot untuk perubahan antarmuka.
- Referensi issue dengan `Closes #123` jika tersedia.

Pertahankan satu tujuan utama per pull request. Reviewer dapat meminta perubahan untuk keamanan hook keyboard, konsistensi UI, atau kompatibilitas installer.

## Lisensi kontribusi

Dengan mengirim kontribusi, Anda menyatakan bahwa Anda berhak mengirimkannya dan menyetujui agar kontribusi tersebut didistribusikan menggunakan [MIT License](LICENSE) proyek ini.
