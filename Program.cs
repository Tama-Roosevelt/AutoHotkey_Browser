using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace AutoHotkeyBrowser
{
    internal static class Program
    {
        private static IntPtr _hookId = IntPtr.Zero;
        private static LowLevelKeyboardProc? _hookDelegate;
        private static SettingsForm? _settingsForm;

        // Settings & States
        private static volatile bool _isEnabled = true;
        private static volatile bool _isCtrlHeldDown = false;
        // This must be tracked from non-injected hook events. SendInput deliberately
        // sends Alt Up, so GetAsyncKeyState(VK_MENU) cannot tell us whether the user
        // is still physically holding Alt during a multi-tab cycle.
        private static volatile bool _isPhysicalAltDown = false;
        private static readonly HashSet<string> _activeBrowsers = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        // Win32 Hook Constants
        private const int WH_KEYBOARD_LL = 13;
        private const int WM_KEYDOWN = 0x0100;
        private const int WM_KEYUP = 0x0101;
        private const int WM_SYSKEYDOWN = 0x0104;
        private const int WM_SYSKEYUP = 0x0105;

        // Process Access Constant
        private const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;

        // Delegate signature
        private delegate IntPtr LowLevelKeyboardProc(int nCode, IntPtr wParam, IntPtr lParam);

        [STAThread]
        static void Main(string[] args)
        {
            // Load configurations
            LoadSettings();

            // Parse arguments for install/uninstall instructions
            if (args.Length > 0)
            {
                if (args[0] == "--install")
                {
                    PerformInstall();
                    return;
                }
                else if (args[0] == "--uninstall")
                {
                    PerformUninstall();
                    return;
                }
                else if (args[0] == "--prepare-uninstall")
                {
                    PrepareForManagedUninstall();
                    return;
                }
            }

            // Normal startup configurations
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            // Self-install check (if run from non-install location, e.g. Downloads)
            string currentExe = Environment.ProcessPath ?? "";
            string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string expectedFolder = Path.Combine(localAppData, "Programs", "AutoHotkey-Browser");
            string expectedExe = Path.Combine(expectedFolder, "AutoHotkey-Browser.exe");
            string legacyExe = Path.Combine(localAppData, "AutoHotkey-Browser", "AutoHotkey-Browser.exe");

            if (!string.IsNullOrEmpty(currentExe) &&
                !string.Equals(currentExe, expectedExe, StringComparison.OrdinalIgnoreCase) &&
                !string.Equals(currentExe, legacyExe, StringComparison.OrdinalIgnoreCase))
            {
                var result = MessageBox.Show(
                    "Apakah Anda ingin memasang AutoHotkey-Browser ke sistem Anda?\n\n" +
                    "(Aplikasi akan disalin ke AppData, dibuatkan shortcut di Start Menu, dan didaftarkan pada menu Uninstall di Control Panel Windows. Tanpa membutuhkan akses Administrator!)",
                    "Instalasi AutoHotkey-Browser",
                    MessageBoxButtons.YesNo,
                    MessageBoxIcon.Question
                );

                if (result == DialogResult.Yes)
                {
                    PerformInstall();
                    return;
                }
            }

            // Prevent multiple instances using a Mutex
            using (Mutex mutex = new Mutex(true, "AutoHotkey-Browser-UniqueMutex-99218", out bool createdNew))
            {
                if (!createdNew)
                {
                    // If already running, exit silently
                    return;
                }

                // Prevent delegate from being garbage collected
                _hookDelegate = HookCallback;
                _hookId = SetHook(_hookDelegate);

                if (_hookId == IntPtr.Zero)
                {
                    MessageBox.Show(
                        "Gagal memasang keyboard hook.",
                        "Error",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error
                    );
                    return;
                }

                try
                {
                    using (var context = new TrayApplicationContext())
                    {
                        Application.Run(context);
                    }
                }
                finally
                {
                    // Ensure Ctrl is logically released on exit
                    ReleaseCtrlLogically();

                    // Clean up hook
                    if (_hookId != IntPtr.Zero)
                    {
                        UnhookWindowsHookEx(_hookId);
                    }
                }
            }
        }

        private static IntPtr SetHook(LowLevelKeyboardProc proc)
        {
            IntPtr hMod = GetModuleHandle(null);
            return SetWindowsHookEx(WH_KEYBOARD_LL, proc, hMod, 0);
        }

        private static IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
        {
            if (nCode >= 0)
            {
                KBDLLHOOKSTRUCT kbd = Marshal.PtrToStructure<KBDLLHOOKSTRUCT>(lParam);

                // Ignore keys simulated by SendInput (injected) to prevent hook self-interference
                bool isInjected = (kbd.flags & 0x10) != 0 || (kbd.flags & 0x02) != 0;
                if (isInjected)
                {
                    return CallNextHookEx(_hookId, nCode, wParam, lParam);
                }

                // Tab key
                if (_isEnabled && kbd.vkCode == 0x09)
                {
                    // LLKHF_ALTDOWN also covers the edge case where AutoHotkey-Browser was
                    // started after Alt was already held and missed the Alt Down event.
                    bool altDown = _isPhysicalAltDown || (kbd.flags & 0x20) != 0;
                    if (altDown)
                    {
                        _isPhysicalAltDown = true;
                    }

                    if (altDown)
                    {
                        if (IsTargetBrowserForeground())
                        {
                            bool isKeyDown = (wParam == (IntPtr)WM_KEYDOWN || wParam == (IntPtr)WM_SYSKEYDOWN);
                            bool isKeyUp = (wParam == (IntPtr)WM_KEYUP || wParam == (IntPtr)WM_SYSKEYUP);

                            if (isKeyDown)
                            {
                                // Every physical key-down is intentional, including
                                // Windows key-repeat while Tab is held. Suppressing fast
                                // presses here makes multi-tab navigation skip input.
                                HoldCtrlAndSendTab();
                            }

                            if (isKeyDown || isKeyUp)
                            {
                                // Suppress Alt+Tab event from propagating to Windows
                                return (IntPtr)1;
                            }
                        }
                    }
                }
                // Alt key (VK_MENU = 0x12, VK_LMENU = 0xA4, VK_RMENU = 0xA5)
                else if (kbd.vkCode == 0x12 || kbd.vkCode == 0xA4 || kbd.vkCode == 0xA5)
                {
                    bool isKeyDown = (wParam == (IntPtr)WM_KEYDOWN || wParam == (IntPtr)WM_SYSKEYDOWN);
                    bool isKeyUp = (wParam == (IntPtr)WM_KEYUP || wParam == (IntPtr)WM_SYSKEYUP);

                    if (isKeyDown)
                    {
                        _isPhysicalAltDown = true;
                    }

                    if (isKeyUp && _isCtrlHeldDown)
                    {
                        _isPhysicalAltDown = false;
                        ReleaseCtrlLogically();
                    }
                    else if (isKeyUp)
                    {
                        _isPhysicalAltDown = false;
                    }
                }
            }

            return CallNextHookEx(_hookId, nCode, wParam, lParam);
        }

        private static bool IsTargetBrowserForeground()
        {
            IntPtr hwnd = GetForegroundWindow();
            if (hwnd == IntPtr.Zero) return false;

            GetWindowThreadProcessId(hwnd, out uint pid);
            if (pid == 0) return false;

            IntPtr hProcess = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
            if (hProcess == IntPtr.Zero) return false;

            try
            {
                var builder = new System.Text.StringBuilder(1024);
                int size = builder.Capacity;
                if (QueryFullProcessImageName(hProcess, 0, builder, ref size))
                {
                    string path = builder.ToString();
                    string fileName = Path.GetFileNameWithoutExtension(path);
                    return _activeBrowsers.Contains(fileName);
                }
            }
            catch
            {
                return false;
            }
            finally
            {
                CloseHandle(hProcess);
            }
            return false;
        }

        private static void HoldCtrlAndSendTab()
        {
            var inputs = new List<INPUT>();

            // If Ctrl is not already held down, logically release Alt and press Ctrl
            if (!_isCtrlHeldDown)
            {
                // 1. Release Alt logically so Ctrl+Tab is not seen as Ctrl+Alt+Tab
                inputs.Add(new INPUT
                {
                    type = 1, // INPUT_KEYBOARD
                    U = new InputUnion
                    {
                        ki = new KEYBDINPUT
                        {
                            wVk = 0x12, // VK_MENU
                            dwFlags = 0x0002 // KEYEVENTF_KEYUP
                        }
                    }
                });

                // Mask Alt release immediately with a dummy key to prevent menu activation
                inputs.Add(new INPUT
                {
                    type = 1,
                    U = new InputUnion
                    {
                        ki = new KEYBDINPUT
                        {
                            wVk = 0xE8, // vkE8 (dummy)
                            dwFlags = 0
                        }
                    }
                });
                inputs.Add(new INPUT
                {
                    type = 1,
                    U = new InputUnion
                    {
                        ki = new KEYBDINPUT
                        {
                            wVk = 0xE8, // vkE8 (dummy)
                            dwFlags = 0x0002 // KEYEVENTF_KEYUP
                        }
                    }
                });

                // 2. Press Ctrl
                inputs.Add(new INPUT
                {
                    type = 1,
                    U = new InputUnion
                    {
                        ki = new KEYBDINPUT
                        {
                            wVk = 0x11, // VK_CONTROL
                            dwFlags = 0
                        }
                    }
                });

                _isCtrlHeldDown = true;
            }

            // 3. Press Tab. A physically held Shift is intentionally left alone,
            // so Alt+Shift+Tab naturally becomes Ctrl+Shift+Tab without changing
            // the global Shift state through synthetic key events.
            inputs.Add(new INPUT
            {
                type = 1,
                U = new InputUnion
                {
                    ki = new KEYBDINPUT
                    {
                        wVk = 0x09, // VK_TAB
                        dwFlags = 0
                    }
                }
            });

            // 4. Release Tab
            inputs.Add(new INPUT
            {
                type = 1,
                U = new InputUnion
                {
                    ki = new KEYBDINPUT
                    {
                        wVk = 0x09, // VK_TAB
                        dwFlags = 0x0002 // KEYEVENTF_KEYUP
                    }
                }
            });

            SendInput((uint)inputs.Count, inputs.ToArray(), Marshal.SizeOf(typeof(INPUT)));
        }

        private static void ReleaseCtrlLogically()
        {
            if (!_isCtrlHeldDown) return;

            var inputs = new List<INPUT>();

            // 1. Release Ctrl
            inputs.Add(new INPUT
            {
                type = 1,
                U = new InputUnion
                {
                    ki = new KEYBDINPUT
                    {
                        wVk = 0x11, // VK_CONTROL
                        dwFlags = 0x0002 // KEYEVENTF_KEYUP
                    }
                }
            });

            // 2. Send dummy key (0xE8) to mask the Alt key release sequence,
            // preventing the Firefox menu bar from activating when Alt is released.
            inputs.Add(new INPUT
            {
                type = 1,
                U = new InputUnion
                {
                    ki = new KEYBDINPUT
                    {
                        wVk = 0xE8, // vkE8
                        dwFlags = 0
                    }
                }
            });
            inputs.Add(new INPUT
            {
                type = 1,
                U = new InputUnion
                {
                    ki = new KEYBDINPUT
                    {
                        wVk = 0xE8, // vkE8
                        dwFlags = 0x0002 // KEYEVENTF_KEYUP
                    }
                }
            });

            SendInput((uint)inputs.Count, inputs.ToArray(), Marshal.SizeOf(typeof(INPUT)));
            _isCtrlHeldDown = false;
        }

        // Configuration Management
        public static void LoadSettings()
        {
            _activeBrowsers.Clear();
            const string regPath = @"Software\AutoHotkey-Browser\Settings";
            using (RegistryKey? key = Registry.CurrentUser.OpenSubKey(regPath, false))
            {
                string browsersStr = "firefox,chrome,msedge,brave,opera";
                if (key != null)
                {
                    browsersStr = key.GetValue("Browsers", browsersStr) as string ?? browsersStr;
                }

                string[] split = browsersStr.Split(new char[] { ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
                foreach (var b in split)
                {
                    _activeBrowsers.Add(b.Trim().ToLowerInvariant());
                }
            }
        }

        public static void SaveSettings(string browsersCsv)
        {
            const string regPath = @"Software\AutoHotkey-Browser\Settings";
            using (RegistryKey? key = Registry.CurrentUser.CreateSubKey(regPath))
            {
                if (key != null)
                {
                    key.SetValue("Browsers", browsersCsv);
                }
            }
            LoadSettings();
        }

        public static void ShowSettings()
        {
            if (_settingsForm == null || _settingsForm.IsDisposed)
            {
                _settingsForm = new SettingsForm();
                _settingsForm.Show();
            }
            else
            {
                _settingsForm.Activate();
            }
        }

        // Native Installer Logic
        private static void PerformInstall()
        {
            try
            {
                // Make sure we kill any other running instances of the app
                KillOtherInstances();

                string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                string destFolder = Path.Combine(localAppData, "Programs", "AutoHotkey-Browser");
                Directory.CreateDirectory(destFolder);

                string currentExe = Environment.ProcessPath ?? "";
                if (string.IsNullOrEmpty(currentExe)) return;

                string destExe = Path.Combine(destFolder, "AutoHotkey-Browser.exe");

                // Copy executable
                if (!string.Equals(currentExe, destExe, StringComparison.OrdinalIgnoreCase))
                {
                    File.Copy(currentExe, destExe, true);
                }

                // Create Start Menu shortcut via PowerShell
                string startMenuFolder = Environment.GetFolderPath(Environment.SpecialFolder.Programs);
                string shortcutPath = Path.Combine(startMenuFolder, "AutoHotkey-Browser.lnk");
                CreateShortcut(destExe, shortcutPath);

                // Enable Windows Startup
                SetStartup(true, destExe);

                // Write native Windows Uninstall keys (HKCU - no admin required!)
                const string uninstallKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\AutoHotkey-Browser";
                using (RegistryKey? key = Registry.CurrentUser.CreateSubKey(uninstallKeyPath))
                {
                    if (key != null)
                    {
                        key.SetValue("DisplayName", "AutoHotkey-Browser");
                        key.SetValue("UninstallString", $"\"{destExe}\" --uninstall");
                        key.SetValue("DisplayVersion", "1.0.0");
                        key.SetValue("Publisher", "TAMARoosevelt");
                        key.SetValue("DisplayIcon", destExe);
                    }
                }

                MessageBox.Show(
                    "AutoHotkey-Browser telah berhasil dipasang!\nAplikasi sekarang berjalan di background.",
                    "Informasi",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information
                );

                // Run the newly installed application in appdata
                Process.Start(new ProcessStartInfo
                {
                    FileName = destExe,
                    UseShellExecute = true
                });
            }
            catch (Exception ex)
            {
                MessageBox.Show($"Gagal melakukan instalasi: {ex.Message}", "Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private static void PerformUninstall()
        {
            try
            {
                // Kill any running instances
                KillOtherInstances();

                // 1. Delete Start Menu shortcut
                string startMenuFolder = Environment.GetFolderPath(Environment.SpecialFolder.Programs);
                string shortcutPath = Path.Combine(startMenuFolder, "AutoHotkey-Browser.lnk");
                if (File.Exists(shortcutPath))
                {
                    File.Delete(shortcutPath);
                }

                // 2. Remove Windows Startup key
                SetStartup(false, "");

                // 3. Remove Windows Uninstall registration
                const string uninstallKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\AutoHotkey-Browser";
                Registry.CurrentUser.DeleteSubKey(uninstallKeyPath, false);

                // 4. Remove custom config registry settings
                Registry.CurrentUser.DeleteSubKeyTree(@"Software\AutoHotkey-Browser", false);

                MessageBox.Show(
                    "AutoHotkey-Browser telah berhasil dihapus dari sistem.",
                    "Informasi",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information
                );

                // 5. Self-delete folder and files after program terminates
                string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                string folderToDelete = Path.Combine(localAppData, "Programs", "AutoHotkey-Browser");

                // Execute hidden powershell script to sleep 1 second, then recursively delete the directory
                string script = $"Start-Sleep -Seconds 1; Remove-Item -Recurse -Force '{folderToDelete}'";
                Process.Start(new ProcessStartInfo
                {
                    FileName = "powershell",
                    Arguments = $"-NoProfile -WindowStyle Hidden -Command \"{script}\"",
                    CreateNoWindow = true,
                    UseShellExecute = false
                });
            }
            catch (Exception ex)
            {
                MessageBox.Show($"Gagal menghapus aplikasi: {ex.Message}", "Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        /// <summary>
        /// Lets a real installer stop the tray process and remove per-user data
        /// before its own uninstaller removes the installed files.
        /// </summary>
        private static void PrepareForManagedUninstall()
        {
            try
            {
                KillOtherInstances();
                SetStartup(false, "");
                Registry.CurrentUser.DeleteSubKeyTree(@"Software\AutoHotkey-Browser", false);
                // Remove settings left by releases published under the old name.
                Registry.CurrentUser.DeleteSubKeyTree(@"Software\BrowserWin", false);
                using (RegistryKey? runKey = Registry.CurrentUser.OpenSubKey(
                    @"Software\Microsoft\Windows\CurrentVersion\Run", true))
                {
                    runKey?.DeleteValue("BrowserWin", false);
                }
            }
            catch
            {
                // Cleanup is best-effort; the installer must still be able to continue.
            }
        }

        private static void CreateShortcut(string targetPath, string shortcutPath)
        {
            // Call COM object dynamically via PowerShell script to avoid referencing external libraries
            string script = $"$WshShell = New-Object -ComObject WScript.Shell; $Shortcut = $WshShell.CreateShortcut('{shortcutPath}'); $Shortcut.TargetPath = '{targetPath}'; $Shortcut.Save();";
            ProcessStartInfo psi = new ProcessStartInfo
            {
                FileName = "powershell",
                Arguments = $"-NoProfile -WindowStyle Hidden -Command \"{script}\"",
                CreateNoWindow = true,
                UseShellExecute = false
            };
            using (Process? p = Process.Start(psi))
            {
                p?.WaitForExit();
            }
        }

        private static void KillOtherInstances()
        {
            int currentPid = Process.GetCurrentProcess().Id;
            // Also stop releases published under the old BrowserWin branding.
            foreach (var process in Process.GetProcessesByName("AutoHotkey-Browser")
                .Concat(Process.GetProcessesByName("BrowserWin")))
            {
                if (process.Id != currentPid)
                {
                    try
                    {
                        process.Kill();
                        process.WaitForExit(2000);
                    }
                    catch { }
                }
            }
        }

        private static bool IsStartupEnabled()
        {
            const string keyName = "AutoHotkey-Browser";
            using (RegistryKey? key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", false))
            {
                return key?.GetValue(keyName) != null;
            }
        }

        private static void SetStartup(bool run, string exePath)
        {
            const string keyName = "AutoHotkey-Browser";
            using (RegistryKey? key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", true))
            {
                if (key != null)
                {
                    if (run)
                    {
                        if (string.IsNullOrEmpty(exePath))
                        {
                            exePath = Environment.ProcessPath ?? "";
                        }
                        if (!string.IsNullOrEmpty(exePath))
                        {
                            key.SetValue(keyName, $"\"{exePath}\"");
                        }
                    }
                    else
                    {
                        key.DeleteValue(keyName, false);
                    }
                }
            }
        }

        // P/Invoke Structures
        [StructLayout(LayoutKind.Sequential)]
        private struct KBDLLHOOKSTRUCT
        {
            public uint vkCode;
            public uint scanCode;
            public uint flags;
            public uint time;
            public IntPtr dwExtraInfo;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct INPUT
        {
            public uint type;
            public InputUnion U;
        }

        [StructLayout(LayoutKind.Explicit)]
        private struct InputUnion
        {
            [FieldOffset(0)]
            public MOUSEINPUT mi;
            [FieldOffset(0)]
            public KEYBDINPUT ki;
            [FieldOffset(0)]
            public HARDWAREINPUT hi;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct KEYBDINPUT
        {
            public ushort wVk;
            public ushort wScan;
            public uint dwFlags;
            public uint time;
            public IntPtr dwExtraInfo;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct MOUSEINPUT
        {
            public int dx;
            public int dy;
            public uint mouseData;
            public uint dwFlags;
            public uint time;
            public IntPtr dwExtraInfo;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct HARDWAREINPUT
        {
            public uint uMsg;
            public ushort wParamL;
            public ushort wParamH;
        }

        // Win32 Imports
        [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
        private static extern IntPtr SetWindowsHookEx(int idHook, LowLevelKeyboardProc lpfn, IntPtr hMod, uint dwThreadId);

        [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool UnhookWindowsHookEx(IntPtr hhk);

        [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
        private static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);

        [DllImport("kernel32.dll", CharSet = CharSet.Auto, SetLastError = true)]
        private static extern IntPtr GetModuleHandle(string? lpModuleName);

        [DllImport("user32.dll")]
        private static extern short GetAsyncKeyState(int vKey);

        [DllImport("user32.dll")]
        private static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll", SetLastError = true)]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

        [DllImport("user32.dll", SetLastError = true)]
        private static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr OpenProcess(uint processAccess, bool bInheritHandle, uint processId);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Auto)]
        private static extern bool QueryFullProcessImageName(IntPtr hProcess, int dwFlags, System.Text.StringBuilder lpExeName, ref int lpdwSize);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool CloseHandle(IntPtr hObject);

        // Helper classes for System Tray
        private class TrayApplicationContext : ApplicationContext
        {
            private readonly NotifyIcon _notifyIcon;
            private readonly System.Windows.Forms.Timer _safetyTimer;

            public TrayApplicationContext()
            {
                var contextMenu = new ContextMenuStrip();

                var settingsItem = new ToolStripMenuItem("Pengaturan...");
                settingsItem.Click += (s, e) =>
                {
                    ShowSettings();
                };

                var statusItem = new ToolStripMenuItem("Status: Aktif") { Checked = _isEnabled };
                statusItem.Click += (s, e) =>
                {
                    _isEnabled = !_isEnabled;
                    statusItem.Checked = _isEnabled;
                    statusItem.Text = _isEnabled ? "Status: Aktif" : "Status: Nonaktif";

                    if (!_isEnabled)
                    {
                        ReleaseCtrlLogically();
                    }
                };

                var startupItem = new ToolStripMenuItem("Jalankan saat Windows startup")
                {
                    Checked = IsStartupEnabled()
                };
                startupItem.Click += (s, e) =>
                {
                    bool current = IsStartupEnabled();
                    SetStartup(!current, "");
                    startupItem.Checked = !current;
                };

                var exitItem = new ToolStripMenuItem("Keluar");
                exitItem.Click += (s, e) =>
                {
                    ExitThread();
                };

                contextMenu.Items.Add(settingsItem);
                contextMenu.Items.Add(new ToolStripSeparator());
                contextMenu.Items.Add(statusItem);
                contextMenu.Items.Add(startupItem);
                contextMenu.Items.Add(new ToolStripSeparator());
                contextMenu.Items.Add(exitItem);

                _notifyIcon = new NotifyIcon
                {
                    Icon = CreateTrayIcon(),
                    ContextMenuStrip = contextMenu,
                    Text = "AutoHotkey-Browser",
                    Visible = true
                };

                // Initialize safety timer to check every 100ms
                _safetyTimer = new System.Windows.Forms.Timer();
                _safetyTimer.Interval = 100;
                _safetyTimer.Tick += (s, e) =>
                {
                    if (_isCtrlHeldDown)
                    {
                        if (!_isPhysicalAltDown || !IsTargetBrowserForeground())
                        {
                            ReleaseCtrlLogically();
                        }
                    }
                };
                _safetyTimer.Start();
            }

            private Icon CreateTrayIcon()
            {
                // Programmatically draw a clean, custom tray icon:
                // Overlapping orange (active) and grey (inactive) tab rectangles.
                using (Bitmap bmp = new Bitmap(32, 32))
                using (Graphics g = Graphics.FromImage(bmp))
                {
                    g.Clear(Color.Transparent);

                    // Draw an inactive tab (background)
                    using (SolidBrush bgBrush = new SolidBrush(Color.FromArgb(120, 100, 150, 240)))
                    {
                        g.FillRectangle(bgBrush, 2, 8, 20, 18);
                    }

                    // Draw an active tab (foreground, orange)
                    using (SolidBrush fgBrush = new SolidBrush(Color.FromArgb(255, 255, 102, 0)))
                    {
                        g.FillRectangle(fgBrush, 10, 4, 20, 22);
                    }

                    // Draw a sharp white border for the active tab
                    using (Pen borderPen = new Pen(Color.White, 2))
                    {
                        g.DrawRectangle(borderPen, 10, 4, 20, 22);
                    }

                    return Icon.FromHandle(bmp.GetHicon());
                }
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing)
                {
                    _safetyTimer.Stop();
                    _safetyTimer.Dispose();
                    _notifyIcon.Visible = false;
                    _notifyIcon.Dispose();
                }
                base.Dispose(disposing);
            }
        }
    }

    // Programmatic Settings Dialog Form
    public class SettingsForm : Form
    {
        private CheckBox chkFirefox = null!;
        private CheckBox chkChrome = null!;
        private CheckBox chkEdge = null!;
        private CheckBox chkBrave = null!;
        private CheckBox chkOpera = null!;
        private TextBox txtCustom = null!;
        private Button btnSave = null!;
        private Button btnCancel = null!;

        public SettingsForm()
        {
            InitializeComponent();
        }

        private void InitializeComponent()
        {
            this.Text = "Pengaturan AutoHotkey-Browser";
            this.Size = new Size(420, 390);
            this.FormBorderStyle = FormBorderStyle.FixedDialog;
            this.MaximizeBox = false;
            this.MinimizeBox = false;
            this.StartPosition = FormStartPosition.CenterScreen;
            this.BackColor = Color.FromArgb(245, 245, 247);
            this.Font = new Font("Segoe UI", 9.5f);

            // Title Label
            var lblTitle = new Label
            {
                Text = "Konfigurasi Browser",
                Font = new Font("Segoe UI", 13.5f, FontStyle.Bold),
                ForeColor = Color.FromArgb(30, 30, 30),
                Location = new Point(20, 15),
                Size = new Size(380, 30)
            };
            this.Controls.Add(lblTitle);

            // Description Label
            var lblDesc = new Label
            {
                Text = "Pilih browser yang ingin di-remap Alt+Tab -> Ctrl+Tab:",
                ForeColor = Color.FromArgb(80, 80, 80),
                Location = new Point(20, 50),
                Size = new Size(380, 20)
            };
            this.Controls.Add(lblDesc);

            // Checkboxes for standard browsers
            chkFirefox = new CheckBox { Text = "Mozilla Firefox (firefox)", Location = new Point(30, 80), Size = new Size(350, 24), FlatStyle = FlatStyle.System };
            chkChrome = new CheckBox { Text = "Google Chrome (chrome)", Location = new Point(30, 110), Size = new Size(350, 24), FlatStyle = FlatStyle.System };
            chkEdge = new CheckBox { Text = "Microsoft Edge (msedge)", Location = new Point(30, 140), Size = new Size(350, 24), FlatStyle = FlatStyle.System };
            chkBrave = new CheckBox { Text = "Brave Browser (brave)", Location = new Point(30, 170), Size = new Size(350, 24), FlatStyle = FlatStyle.System };
            chkOpera = new CheckBox { Text = "Opera (opera)", Location = new Point(30, 200), Size = new Size(350, 24), FlatStyle = FlatStyle.System };

            this.Controls.Add(chkFirefox);
            this.Controls.Add(chkChrome);
            this.Controls.Add(chkEdge);
            this.Controls.Add(chkBrave);
            this.Controls.Add(chkOpera);

            // Custom Process Label
            var lblCustom = new Label
            {
                Text = "Proses lain (pisahkan dengan koma, misal: zen, Arc):",
                ForeColor = Color.FromArgb(80, 80, 80),
                Location = new Point(20, 235),
                Size = new Size(380, 20)
            };
            this.Controls.Add(lblCustom);

            // Custom Process TextBox
            txtCustom = new TextBox
            {
                Location = new Point(20, 255),
                Size = new Size(365, 25),
                Font = new Font("Segoe UI", 9.5f)
            };
            this.Controls.Add(txtCustom);

            // Action Buttons
            btnSave = new Button
            {
                Text = "Simpan",
                Location = new Point(190, 305),
                Size = new Size(95, 32),
                FlatStyle = FlatStyle.Flat,
                BackColor = Color.FromArgb(0, 120, 215),
                ForeColor = Color.White,
                Font = new Font("Segoe UI", 9.5f, FontStyle.Bold)
            };
            btnSave.FlatAppearance.BorderSize = 0;
            btnSave.Click += BtnSave_Click;

            btnCancel = new Button
            {
                Text = "Batal",
                Location = new Point(295, 305),
                Size = new Size(90, 32),
                FlatStyle = FlatStyle.Flat,
                BackColor = Color.FromArgb(224, 224, 224),
                ForeColor = Color.FromArgb(30, 30, 30),
                Font = new Font("Segoe UI", 9.5f)
            };
            btnCancel.FlatAppearance.BorderSize = 0;
            btnCancel.Click += (s, e) => this.Close();

            this.Controls.Add(btnSave);
            this.Controls.Add(btnCancel);

            LoadSettingsIntoUI();
        }

        private void LoadSettingsIntoUI()
        {
            const string regPath = @"Software\AutoHotkey-Browser\Settings";
            using (RegistryKey? key = Registry.CurrentUser.OpenSubKey(regPath, false))
            {
                string browsersStr = "firefox,chrome,msedge,brave,opera";
                if (key != null)
                {
                    browsersStr = key.GetValue("Browsers", browsersStr) as string ?? browsersStr;
                }

                var set = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                string[] split = browsersStr.Split(new char[] { ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
                foreach (var b in split)
                {
                    set.Add(b.Trim().ToLowerInvariant());
                }

                chkFirefox.Checked = set.Contains("firefox");
                chkChrome.Checked = set.Contains("chrome");
                chkEdge.Checked = set.Contains("msedge");
                chkBrave.Checked = set.Contains("brave");
                chkOpera.Checked = set.Contains("opera");

                // Get other custom entries
                var others = new List<string>();
                foreach (var b in set)
                {
                    if (b != "firefox" && b != "chrome" && b != "msedge" && b != "brave" && b != "opera")
                    {
                        others.Add(b);
                    }
                }
                txtCustom.Text = string.Join(", ", others);
            }
        }

        private void BtnSave_Click(object? sender, EventArgs e)
        {
            var browsers = new List<string>();
            if (chkFirefox.Checked) browsers.Add("firefox");
            if (chkChrome.Checked) browsers.Add("chrome");
            if (chkEdge.Checked) browsers.Add("msedge");
            if (chkBrave.Checked) browsers.Add("brave");
            if (chkOpera.Checked) browsers.Add("opera");

            string[] customSplit = txtCustom.Text.Split(new char[] { ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
            foreach (var b in customSplit)
            {
                string clean = b.Trim().ToLowerInvariant();
                if (!string.IsNullOrEmpty(clean) && !browsers.Contains(clean))
                {
                    browsers.Add(clean);
                }
            }

            string csv = string.Join(",", browsers);
            Program.SaveSettings(csv);
            this.Close();
        }
    }
}
