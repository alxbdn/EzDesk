<div align="center">

<img src="brand/ezdesk.svg" width="88" alt="EzDesk logo">

# EzDesk

**Move windows between Windows virtual desktops with the mouse only.**<br>
EzDesk stays on your computer. No account, no network, no telemetry.

<a href="https://www.buymeacoffee.com/alxbdn"><img src=".github/readme/coffee.svg" width="56" alt="Buy me a coffee"></a>&emsp;&emsp;
<a href="https://apps.microsoft.com/detail/9MV9P36W441C"><img src=".github/readme/windows.svg" width="56" alt="Get EzDesk from the Microsoft Store"></a>&nbsp;&nbsp;
<a href="https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.exe"><img src=".github/readme/download.svg" width="56" alt="Download the EzDesk installer, with admin mode"></a>

<br>

<img src=".github/readme/banner.svg" width="860" alt="Switch desktops with the mouse. EzDesk moves a window to the next desktop at the edge of the screen.">

</div>

## Move a window

Hold a window by its title bar, then bring it to the edge of the screen. A red drop fills with white, and EzDesk goes to the next desktop with the window.

- **Mouse only.** There are no keyboard shortcuts to learn.
- **0.75 seconds.** Hold the window at the edge for this time. Continue to hold it, and EzDesk goes to the next desktop again.
- **Two directions.** The left edge goes to the previous desktop, and the right edge goes to the next desktop.

## Features

<p align="center">
<img src=".github/readme/card-move.svg" width="276" alt="Move a window. Hold it at the edge of the screen to go to the next desktop with it."
><img src=".github/readme/card-number.svg" width="276" alt="See your desktop number. The icon near the clock shows the current desktop."
><img src=".github/readme/card-scroll.svg" width="276" alt="Scroll on the taskbar. Turn the mouse wheel to go to the previous or next desktop."
><img src=".github/readme/card-snap.svg" width="276" alt="Windows Snap still works. Release the window before the drop fills, and Windows snaps it."
><img src=".github/readme/card-new.svg" width="276" alt="Make a new desktop. Hold a window at the right edge of the last desktop."
><img src=".github/readme/card-admin.svg" width="276" alt="Move admin windows. Admin mode also operates with Task Manager and installers.">
</p>

Click the desktop number to open Task View. EzDesk follows the light or dark theme of Windows.

[See all the gestures](docs/how-it-works.md)

## Install

EzDesk operates on Windows 11 and Windows 10.

Get EzDesk from the [Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C). Microsoft signs this version, and it updates automatically.

Or download [EzDesk.exe](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.exe), and read the [installation guide](docs/install.md#installer).

If you do not see the number near the clock, click the **^** arrow. Then drag the icon to the taskbar.

To use EzDesk with Task Manager and installers, select **Admin mode** in the [installer](docs/admin-mode.md).

## Privacy and size

- EzDesk does not use the network, and it does not read the keyboard.
- The installer is a single 2.6 MB exe.
- At rest, EzDesk uses less than 1 % of the CPU and less than 60 MB of memory. The CI checks these limits.

[Privacy policy](PRIVACY.md) · [Security policy](.github/SECURITY.md)

## Documentation

- [How it works](docs/how-it-works.md)
- [Installation guide](docs/install.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Uninstall](docs/uninstall.md)
- [Release notes](docs/release-notes/)
- [All the documents](docs/README.md)

## Contribute

To build EzDesk or send a change, read the [contributing guide](.github/CONTRIBUTING.md) and the [architecture](architecture.md). To report a problem, open an [issue](https://github.com/alxbdn/ezdesk/issues).

EzDesk is free and open source. If it helps you, you can [buy me a coffee](https://www.buymeacoffee.com/alxbdn).

## Credits

EzDesk uses [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor) and [windows-rs](https://github.com/microsoft/windows-rs) by Microsoft. [Third-party notices](THIRD-PARTY-NOTICES.md) gives the details.

[MIT license](LICENSE)
