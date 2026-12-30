# Install EzDesk

EzDesk operates on Windows 11 and Windows 10. Its name was Desktop Switcher before version 1.2.

## Microsoft Store (recommended)

1. Open [EzDesk in the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C).
2. Select **Get**, then **Open**.

Microsoft signs the Store version, so Windows shows no warning. The app updates automatically.

EzDesk starts with Windows. To stop this, go to **Settings › Apps › Startup**.

## Installer

1. [Download EzDesk.exe](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.exe) and open it.
2. Select **Normal**, or select **Admin mode** to also move admin windows.
3. Select the three recommended settings, then select **Install**.

> **"Windows protected your PC"?** Select **More info**, then **Run anyway**. The installer has no code signature, so Windows does not recognize it. [GitHub Actions](../.github/workflows/release.yml) builds it from the code in this repository.

To update, open the new `EzDesk.exe`. The installer keeps your choices and replaces an older zip installation.

The installer also includes the VirtualDesktopAccessor DLLs for older Windows versions.

## Find the tray icon

If the numbered icon is not near the clock, click the **^** arrow next to the clock. Drag the icon to the taskbar.

## Admin mode

Windows does not let a normal app act on admin windows, for example Task Manager, installers, and admin terminals. [Admin mode](admin-mode.md) starts EzDesk with admin rights at sign-in, so it also works with these windows.
