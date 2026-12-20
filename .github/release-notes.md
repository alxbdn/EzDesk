**Easiest: [get it from the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C)**: no warning, automatic updates.

**Or download `EzDesk.zip` below**, then:

1. Right-click the zip → **Properties** → tick **Unblock** → **OK**
2. Right-click the zip → **Extract All…** → pick your **Documents** folder
3. Open the folder and double-click **EzDesk.exe**
4. No numbered icon near the clock? Click **^** and drag it onto the taskbar
5. Right-click the icon → **Start with Windows**

**New in 1.5.0**

- **A new look.** EzDesk uses the EzDesign colors and a new logo. The tray menu and the tray number follow the Windows light or dark theme.
- **Red edge drops.** Hold a window by its title bar: a red drop shows on each side of the screen. Hold the window at an edge, and the drop fills with white until you slide to the next desktop.
- **The tray number slides sideways**, like the Windows desktop switch. It is larger, centered, and sharper.
- **One new desktop for each hold.** At the right edge of the last desktop, EzDesk makes one new desktop only, however long you hold.
- **Starts on any Windows.** EzDesk no longer needs the Visual C++ runtime ("VCRUNTIME140.dll was not found").
- **Mini-dock removed.** Click the tray number to open Task View.
- **Smaller download:** 0.4 MB.

Updating from the zip: "Start with Windows" carries over by itself.

If Windows says *"Windows protected your PC"*: **More info** → **Run anyway**. The exe isn't code-signed. This zip was built by GitHub Actions from this repository's code; its SHA256 is in `EzDesk.zip.sha256`.

`EzDesk.msix` is the package for the Microsoft Store submission. It is unsigned, so do not install it directly.

Power users: admin mode (also works with admin windows) is in the zip's `admin\` folder. See the [README](https://github.com/alxbdn/ezdesk#power-users-admin-mode).
