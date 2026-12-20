https://github.com/user-attachments/assets/f2da5e65-471d-4356-8566-0b6103217ed0

https://github.com/user-attachments/assets/49fcb27b-0a43-4b74-a364-c29653e6bf3f

**[Get it from the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C)** · or [download the zip](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.zip)

<img src="brand/ezdesk.svg" width="96" alt="EzDesk icon">

# EzDesk

Move windows between virtual desktops with the mouse alone, on Windows 11, with a tray icon that shows which desktop you're on. No keyboard shortcuts to learn. Formerly called Desktop Switcher. It also runs on Windows 10. Written in Rust, on top of [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor): compiled in on Windows 11 24H2 and later, its DLL on older Windows.

[Install](#install) · [How it works](#how-it-works) · [Build](#build-it-yourself) · [Architecture](architecture.md) · [Contributing](.github/CONTRIBUTING.md) · [Security](.github/SECURITY.md) · [Privacy](PRIVACY.md)

![Tray icons](docs/icons.png)

## Install

### From the Microsoft Store (recommended)

**[Get EzDesk from the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C)**, click **Get**, then **Open**. It's signed by Microsoft, so there's no warning, and it updates itself.

It starts with Windows. To stop this, go to **Settings › Apps › Startup**. If the numbered icon is not near the clock, click the **^** arrow next to the clock. Drag the icon to the taskbar.

### From the zip (no Store, no admin, no console)

1. **[Download EzDesk.zip](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.zip)**
2. Right-click the zip → **Properties** → tick **Unblock** → **OK**
3. Right-click the zip → **Extract All…** → pick your **Documents** folder → **Extract**
4. Open the `EzDesk` folder and double-click **`EzDesk.exe`**
5. No numbered icon near the clock? Click the **^** arrow next to it and drag the icon onto the taskbar
6. Right-click the icon → **Start with Windows**, so it starts by itself next time

> **"Windows protected your PC"?** Click **More info** → **Run anyway**. The exe has no code signature, so Windows does not recognize it. [GitHub Actions](.github/workflows/release.yml) builds the zip from the code in this repository. Step 2 usually prevents the warning.

Keep the folder where you extracted it: "Start with Windows" points to it. If you move the folder, start `EzDesk.exe` once from the new place and it follows.

## How it works

You use EzDesk with the mouse only.

| Action | Effect |
|---|---|
| Hold a window by its title bar for a moment (moving it or not) | A red drop shows on the left and right edges of the screen, half-way down. Each drop touches the edge and ends in long thin points |
| Bring the window to an edge | That drop grows longer and thicker, and a tile next to it shows the number of the desktop you'd land on |
| Hold it against the edge | The drop fills with white from its middle. Then you go to the previous or next desktop with the window, one desktop every 0.75 s. After the last desktop, the tile shows a **+** and EzDesk makes one new desktop. One hold makes one new desktop at most |
| Let go | The window stays on the current desktop. The drops disappear |
| Scroll on the taskbar | Previous / next desktop |
| Scroll on the tray (volume, clock…) | Normal Windows behavior, volume still works |
| Click the tray icon (the desktop number) | Task View |
| Right-click the tray icon | The tray menu opens with **Task View** and **Hold a window to move it between desktops**. Next come **Show this icon on the taskbar** and **Taskbar: show apps from all desktops**. The last options are **Start with Windows**, **Help**, **Restart**, and **Exit** |

Windows' Snap keeps working: let go against the edge before the drop fills (0.75 s) and the window snaps to half the screen as usual.

Sometimes the taskbar shows only the apps of the current desktop. The first time you change desktops in this case, a notification offers to show all apps. Click the notification to change the setting. The Store version opens the Settings page with this switch.

**Taskbar: show apps from all desktops** (tray menu) activates a Windows setting. Then the taskbar shows the open apps of all desktops, not only of the current desktop. Click an app on another desktop to go to that desktop. In the Store version, this option opens the Settings page (Multitasking › Desktops) with the setting.

EzDesk 1.3 dropped the keyboard shortcuts of earlier versions (`Alt + 1…9`, `Alt + Shift + 1…9`), and 1.4 its dock of desktops: it's the bumps and the taskbar now.

## Uninstall

- **Store version:** Settings › Apps › Installed apps → EzDesk (Desktop Switcher in older versions) → **Uninstall**.
- **Zip version:** right-click the tray icon → untick **Start with Windows** → **Exit**, then delete the folder.

Don't keep both installed: they'd both react to the same mouse moves.

## Power users: admin mode

Windows won't let a normal program act on admin windows. In the simple install, holding Task Manager, an installer or an admin terminal therefore doesn't bring up the drops of light. Scrolling on the taskbar still works.

Admin mode fixes that. It does these steps:

- It copies the app to `C:\Program Files\EzDesk\`.
- It lets only administrators write to that folder.
- It adds an **EzDesk** scheduled task. The task starts EzDesk at sign-in with admin rights, and shows no UAC prompt.

- **From the zip:** double-click `admin\Install admin mode.cmd` (one UAC prompt). To delete it, double-click `admin\Uninstall admin mode.cmd`.
- **From a clone of this repo:** `cargo build --release`, then `powershell -ExecutionPolicy Bypass -File .\admin\install.ps1`. It downloads the DLLs (SHA256-checked).

It also turns off the simple install's "Start with Windows", so only one copy runs. Installing over an admin mode from before the rename (`C:\Program Files\DesktopSwitcher\` and its "Desktop Switcher" task), or from the AutoHotkey versions (1.3 and earlier), replaces it.

Only administrators can write to the folder, because the app and all the files it loads run as admin. Otherwise any program running as you could replace one of those files and gain admin rights at your next login.

## Build it yourself

You need [Rust](https://rustup.rs). With the MSVC toolchain and the Windows SDK, the exe also gets its own icon and version information.

```powershell
cargo test
powershell -ExecutionPolicy Bypass -File .\.github\scripts\build-release.ps1 -Version 1.4.0
```

The script builds `EzDesk.exe`, downloads pinned versions of VirtualDesktopAccessor, checks their SHA256, and writes `dist\EzDesk.zip`. Pushing a `v*` tag runs the same build on GitHub Actions and publishes the release.

The code is in `src\`:

- `controller.rs`: the lifecycle policy and the menu commands.
- `hold.rs`: the session that holds and carries a window.
- `desktops.rs`: the Windows virtual desktops behind one seam, with two adapters. The exe includes `native.rs`, for Windows 11 24H2 and later. `vda.rs` uses the DLL, for older Windows versions.
- `ui.rs`, `layered.rs`, and `bumps.rs`: the EzDesign theme and the side drops.
- `tray.rs`, `badge.rs`, and `menu.rs`: the desktop number and its menu.
- `coach.rs`: the Settings guides.
- `hooks.rs`: the mouse.
- `system.rs`: the settings, the startup, and the taskbar.
- `main.rs`: connects all the parts.

The tests (`cargo test`) never touch your desktops or your screen.

Bug reports and ideas are welcome in the [issues](https://github.com/alxbdn/ezdesk/issues). Read these files for more information:

- [CONTRIBUTING.md](.github/CONTRIBUTING.md): how to send a change.
- [architecture.md](architecture.md): how the code works.
- [ROADMAP.md](.github/ROADMAP.md): the next steps.
- [GOVERNANCE.md](.github/GOVERNANCE.md): who makes the decisions.
- [SECURITY.md](.github/SECURITY.md): how to report a vulnerability privately.
- The [code of conduct](.github/CODE_OF_CONDUCT.md).

## Troubleshooting

- **"Not compatible with this Windows" after a Windows update:** VirtualDesktopAccessor uses undocumented Windows internals, and these sometimes change between builds. EzDesk tests each adapter in a separate process first: the compiled-in one, then the DLL. Thus a mismatch does not stop EzDesk. The icon stays, but EzDesk cannot move windows between desktops. Check its [releases](https://github.com/Ciantic/VirtualDesktopAccessor/releases) for a newer `winvd` (`Cargo.toml`) or DLL (URL and SHA256 in `.github/scripts/build-release.ps1` and `admin\install.ps1`).
- **Tooltip says "waiting for Windows virtual desktops":** Windows isn't answering yet, which is normal for a few seconds after login. If it stays that way, use **Restart** from the icon's menu.
- **You cannot find it after you double-click it:** EzDesk runs, but Windows put the icon under the `^` arrow next to the clock. Windows does not let apps show their own icon. So, each time EzDesk starts with a hidden icon, it shows a notification. Click the notification to open the Settings page where you show the icon (Windows 11: Taskbar › Other system tray icons). After three reminders that you close without a click, EzDesk stops the reminders. You can also drag the icon from `^` to the taskbar. If you double-click the exe again, EzDesk restarts.
- **Something else:** `%TEMP%\EzDesk-debug.log` says what went wrong at start-up.

Tested on Windows 11 26H2 (build 26300).

## License

[MIT](LICENSE). The exe includes VirtualDesktopAccessor's `winvd` (MIT) and Microsoft's windows-rs (MIT), and the release zip bundles VirtualDesktopAccessor's DLLs (MIT), unmodified, for older Windows: see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
