# AutoHotkey-Browser

<div align="center">
  <img src="docs/autohotkey-browser-banner.svg" alt="AutoHotkey-Browser — Alt+Tab untuk berpindah tab browser" width="100%">

  <br>

  [![Release](https://img.shields.io/badge/release-v1.1.1-ff6b00?style=for-the-badge)](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases)
  [![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4?style=for-the-badge&logo=windows11&logoColor=white)](#persyaratan)
  [![.NET](https://img.shields.io/badge/.NET-8.0-512bd4?style=for-the-badge&logo=dotnet&logoColor=white)](https://dotnet.microsoft.com/)
  [![License](https://img.shields.io/badge/license-MIT-22a06b?style=for-the-badge)](LICENSE)

  **Gunakan `Alt+Tab` untuk berpindah tab ketika browser aktif—tanpa mengubah perilaku Windows di aplikasi lain.**

  [Unduh](#unduh-dan-instal) · [Fitur](#fitur-utama) · [Cara kerja](#cara-kerja) · [Build](#build-dari-source) · [Kontribusi](CONTRIBUTING.md)
</div>

---

## Tentang AutoHotkey-Browser

AutoHotkey-Browser adalah utilitas system tray ringan untuk Windows. Ketika browser pilihan Anda menjadi jendela aktif, aplikasi mengubah `Alt+Tab` menjadi `Ctrl+Tab`. Di luar browser, `Alt+Tab` tetap bekerja normal untuk berpindah aplikasi.

AutoHotkey-Browser mendukung Firefox, Chrome, Microsoft Edge, Brave, dan Opera secara bawaan. Browser lain seperti Vivaldi atau Zen dapat ditambahkan melalui nama prosesnya.

> [!NOTE]
> Versi **1.1.1** memperbaiki navigasi tiga tab atau lebih. Ctrl virtual sekarang tetap ditahan selama Alt fisik masih ditekan, sehingga perpindahan tidak lagi bolak-balik hanya di dua tab terakhir.

## Fitur utama

| Fitur | Keterangan |
|---|---|
| Multi-browser | Browser populer tersedia secara bawaan dan proses kustom dapat ditambahkan. |
| Multi-tab cycling | Tahan Alt dan tekan Tab berulang kali untuk menjangkau tab kedua, ketiga, dan seterusnya. |
| Navigasi mundur | Gunakan `Alt+Shift+Tab` untuk berpindah ke arah sebaliknya. |
| Pengaturan tray | Aktifkan/nonaktifkan aplikasi, pilih browser, dan atur startup dari system tray. |
| Watchdog keyboard | Ctrl virtual dilepas saat Alt dilepas, fokus berpindah, atau kondisi tidak aman terdeteksi. |
| Single-file EXE | .NET Runtime sudah disertakan; pengguna tidak perlu memasangnya secara terpisah. |
| Installer lengkap | Shortcut, startup opsional, source code, dan uninstaller Control Panel tersedia. |
| Open source | Source dapat dipelajari, dimodifikasi, dan didistribusikan di bawah MIT License. |

## Cara penggunaan

1. Jalankan AutoHotkey-Browser dan pastikan ikonnya tampil di system tray.
2. Buka salah satu browser yang telah diaktifkan.
3. Tahan `Alt`, lalu tekan `Tab` satu atau beberapa kali.
4. Lepaskan `Alt` pada tab yang ingin digunakan.
5. Klik kanan ikon tray untuk membuka **Pengaturan**, mengubah status, atau keluar.

| Shortcut | Hasil ketika browser aktif |
|---|---|
| `Alt+Tab` | Tab berikutnya |
| `Alt+Shift+Tab` | Tab sebelumnya |
| Tahan `Alt`, tekan `Tab` berulang | Menelusuri semua tab |

## Cara kerja

```mermaid
flowchart LR
    A[Input keyboard] --> B{Browser aktif?}
    B -- Tidak --> C[Alt+Tab normal Windows]
    B -- Ya --> D[Alt+Tab ditahan]
    D --> E[Ctrl virtual tetap ditekan]
    E --> F[Tab dikirim ke browser]
    F --> G{Alt fisik masih ditekan?}
    G -- Ya --> F
    G -- Tidak --> H[Ctrl virtual dilepas]
```

Implementasi memakai API Windows `SetWindowsHookEx`, `GetForegroundWindow`, dan `SendInput`. Event keyboard hasil injeksi ditandai dan diabaikan oleh hook agar tidak diproses berulang.

## Unduh dan instal

### Installer—direkomendasikan

1. Buka halaman [Releases](https://github.com/Tama-Roosevelt/AutoHotkey_Browser/releases).
2. Unduh `AutoHotkey-Browser-Setup-<versi>.exe`.
3. Jalankan installer dan pilih opsi startup atau shortcut Desktop sesuai kebutuhan.
4. Klik **Finish** untuk menjalankan AutoHotkey-Browser.

AutoHotkey-Browser dipasang untuk pengguna saat ini di `%LocalAppData%\Programs\AutoHotkey-Browser` dan normalnya tidak memerlukan hak Administrator.

> [!IMPORTANT]
> Paket rilis belum ditandatangani dengan sertifikat code signing. Windows SmartScreen dapat menampilkan **Unknown publisher**. Pastikan installer berasal dari repository ini dan cocokkan checksum yang dicantumkan pada release.

### Mode portable

Jalankan `AutoHotkey-Browser.exe` langsung jika tidak ingin memasang aplikasi. Saat dialog instalasi muncul, pilih **No** untuk melanjutkan dalam mode portable.

## Uninstall

1. Buka **Settings > Apps > Installed apps** atau **Control Panel > Programs and Features**.
2. Cari **AutoHotkey-Browser**, lalu pilih **Uninstall**.
3. Uninstaller akan menghentikan proses tray dan menghapus shortcut, startup, pengaturan, serta file aplikasi.

## Build dari source

### Persyaratan

- Windows 10 atau Windows 11 x64
- [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0) atau lebih baru
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) untuk membuat installer

Clone dan build:

```powershell
git clone https://github.com/Tama-Roosevelt/AutoHotkey_Browser.git
cd AutoHotkey_Browser
.\build.ps1
```

| Hasil | Lokasi |
|---|---|
| Aplikasi portable | `artifacts\publish\AutoHotkey-Browser.exe` |
| Installer lengkap | `dist\AutoHotkey-Browser-Setup-1.1.1.exe` |

Build versi tertentu atau hanya aplikasi portable:

```powershell
.\build.ps1 -Version 1.2.0
.\build.ps1 -SkipInstaller
```

## Struktur proyek

```text
AutoHotkey_Browser/
├── Program.cs                    # Hook keyboard, tray, pengaturan, install legacy
├── AutoHotkey-Browser.csproj     # Target framework dan metadata aplikasi
├── build.ps1                     # Build EXE dan installer sekali jalan
├── installer/
│   ├── AutoHotkey-Browser.iss    # Konfigurasi Inno Setup
│   └── INSTALL_COMPLETE.txt      # Informasi setelah instalasi
├── docs/
│   └── autohotkey-browser-banner.svg # Banner repository
├── CONTRIBUTING.md               # Panduan kontribusi
└── LICENSE                       # MIT License
```

## Kontribusi

Kontribusi sangat terbuka—mulai dari laporan bug, dokumentasi, dukungan browser baru, peningkatan aksesibilitas, sampai perbaikan kode. Baca [CONTRIBUTING.md](CONTRIBUTING.md) sebelum mengirim pull request.

Jika proyek ini membantu, Anda dapat memberi ⭐ pada repository agar lebih mudah ditemukan developer lain.

## Lisensi

AutoHotkey-Browser tersedia di bawah [MIT License](LICENSE). Anda bebas menggunakan, mempelajari, memodifikasi, dan mendistribusikan source dengan tetap menyertakan pemberitahuan hak cipta dan lisensi.

<div align="center">
  Dibuat oleh <a href="https://github.com/Tama-Roosevelt">Tama Roosevelt</a> untuk komunitas Windows.
</div>
