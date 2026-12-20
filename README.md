<p align="center">
  <img src="brand/ezdesk.svg" width="80" height="80" alt="EzDesk logo" />
</p>

<h1 align="center">EzDesk</h1>

<p align="center">Move windows between Windows virtual desktops with the mouse only.</p>

<p align="center">
  <a href="https://apps.microsoft.com/detail/9MV9P36W441C"><strong>Microsoft Store</strong></a> ·
  <a href="https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.zip">Download the zip</a> ·
  <a href="https://github.com/alxbdn/ezdesk/releases">Releases</a> ·
  <a href="./docs/README.md">Docs</a> ·
  <a href="https://github.com/alxbdn/ezdesk/issues">Issues</a>
</p>

https://github.com/user-attachments/assets/f2da5e65-471d-4356-8566-0b6103217ed0

https://github.com/user-attachments/assets/49fcb27b-0a43-4b74-a364-c29653e6bf3f

EzDesk adds mouse gestures to Windows virtual desktops. Hold a window at the edge of the screen, and EzDesk moves it to the next desktop. The tray icon shows the number of the current desktop.

EzDesk works on Windows 11 and Windows 10. Its name was Desktop Switcher before version 1.2.

## What you get

- **Mouse only.** Hold a window by its title bar and move it to a screen edge. EzDesk goes to the next desktop with the window. There are no keyboard shortcuts to learn.
- **The desktop number in the tray.** The tray icon shows the current desktop. Click it to open Task View.
- **Taskbar scroll.** Turn the mouse wheel on the taskbar to go to the previous or next desktop.
- **Windows Snap still works.** Release the window at the edge before the drop fills, and Windows snaps it as usual.
- **Light and dark.** EzDesk follows the Windows theme.
- **Private.** EzDesk has no account and no telemetry, and it does not use the network. Read [PRIVACY.md](PRIVACY.md).
- **Small.** One exe, and a 0.4 MB zip. The CI checks that EzDesk uses less than 1 % of the CPU and less than 60 MB of memory at rest.
- **Open.** EzDesk uses Rust, and its source code has the MIT license.

## Install

### Microsoft Store (recommended)

[Get EzDesk from the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C). Select **Get**, then **Open**. Microsoft signs the Store version, so Windows shows no warning, and the app updates automatically.

EzDesk starts with Windows. To stop this, go to **Settings › Apps › Startup**.

### Zip file

1. [Download EzDesk.zip](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.zip).
2. Right-click the zip file and select **Properties**. Select **Unblock**, then select **OK**.
3. Right-click the zip file and select **Extract All**. Select your **Documents** folder, then select **Extract**.
4. Open the `EzDesk` folder and double-click **`EzDesk.exe`**.
5. Right-click the tray icon and select **Start with Windows**.

> **"Windows protected your PC"?** Select **More info**, then **Run anyway**. The exe has no code signature, so Windows does not recognize it. [GitHub Actions](.github/workflows/release.yml) builds the zip from the code in this repository. Step 2 usually prevents the warning.

Keep the folder where you extracted it, because **Start with Windows** uses this location. If you move the folder, start `EzDesk.exe` once from the new location.

### Find the tray icon

If the numbered icon is not near the clock, click the **^** arrow next to the clock. Drag the icon to the taskbar.

## Power users: admin mode

Windows does not let a normal app act on admin windows, for example Task Manager, installers, and admin terminals. Admin mode starts EzDesk with admin rights at sign-in, so it also works with these windows.

To install it, double-click `admin\Install admin mode.cmd` in the zip folder. [Admin mode](docs/admin-mode.md) explains what it changes and how to remove it.

## Why EzDesk?

Windows has virtual desktops, but to move a window to another desktop, you must open Task View. Also, nothing shows which desktop is the current one. EzDesk puts both under the mouse.

EzDesk is free and has nothing to sell. It does one task, and it stays small and fast.

## Documentation

- [How it works](docs/how-it-works.md): all gestures and the tray menu.
- [Admin mode](docs/admin-mode.md): use EzDesk with admin windows.
- [Uninstall](docs/uninstall.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Build from source](docs/build.md)
- [Architecture](architecture.md): how the code works.
- [Release notes](docs/release-notes/)

[All docs](docs/README.md) has the full list.

## Contributing

- Read [CONTRIBUTING.md](.github/CONTRIBUTING.md) before you report a bug or open a pull request.
- Put bug reports and ideas in the [issues](https://github.com/alxbdn/ezdesk/issues).
- Report a vulnerability privately, as [SECURITY.md](.github/SECURITY.md) describes.
- Read the [roadmap](.github/ROADMAP.md), the [governance](.github/GOVERNANCE.md), and the [code of conduct](.github/CODE_OF_CONDUCT.md).

## License

The source code in this repository has the [MIT License](LICENSE). The exe includes VirtualDesktopAccessor's `winvd` (MIT) and Microsoft's windows-rs (MIT). The release zip also contains the VirtualDesktopAccessor DLLs (MIT) for older Windows versions. Read [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for details.
