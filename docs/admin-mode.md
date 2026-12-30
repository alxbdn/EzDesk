# Admin mode

Windows does not let a normal app act on admin windows. In the simple installation, EzDesk shows no drops when you hold Task Manager, an installer, or an admin terminal. The taskbar scroll still works.

Admin mode fixes that. It does these steps:

- It copies the app to `C:\Program Files\EzDesk\`.
- It lets only administrators write to that folder.
- It adds an **EzDesk** scheduled task. The task starts EzDesk at sign-in with admin rights, and shows no UAC prompt.

## Install

- **From the installer:** open `EzDesk.exe`, select **Admin mode**, select the recommended settings, and select **Install**. Windows shows one UAC prompt.
- **From a clone of this repository:** run `cargo build --release`, then `powershell -ExecutionPolicy Bypass -File .\admin\install.ps1`. The script downloads the DLLs and checks their SHA256.

Admin mode also clears **Start with Windows** of the simple installation, so only one copy runs. It replaces these older installations:

- an admin mode from before the name change (`C:\Program Files\DesktopSwitcher\` and its "Desktop Switcher" task)
- an admin mode from the AutoHotkey versions (1.3 and earlier)

## Update

Admin mode does not update automatically. For each new release, download `EzDesk.exe` and open it again. The installer keeps your choices and updates the installation in place.

## Remove

Go to **Settings › Apps › Installed apps**, select **EzDesk**, then select **Uninstall**. For an older zip installation, double-click `admin\Uninstall admin mode.cmd`.

## Why only administrators can write to the folder

The app and all the files it loads run as admin. If any program that runs as you could write to the folder, it could replace one of those files. Then it would get admin rights at your next sign-in. For this reason, only administrators can write to the folder.
