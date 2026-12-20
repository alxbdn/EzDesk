# Troubleshooting

## "Not compatible with this Windows" after a Windows update

VirtualDesktopAccessor uses undocumented Windows internals, and these sometimes change between builds. EzDesk tests each adapter in a separate process first: the compiled-in one, then the DLL. Thus a mismatch does not stop EzDesk. The icon stays, but EzDesk cannot move windows between desktops.

Look in the [VirtualDesktopAccessor releases](https://github.com/Ciantic/VirtualDesktopAccessor/releases) for a newer version:

- `winvd`: the version is in `Cargo.toml`.
- The DLLs: the URL and SHA256 are in `.github/scripts/build-release.ps1` and `admin\install.ps1`.

## The tooltip says "waiting for Windows virtual desktops"

Windows does not answer yet. This is normal for a few seconds after sign-in. If the message stays, select **Restart** in the tray menu.

## You cannot find EzDesk after you double-click it

EzDesk runs, but Windows put the icon under the **^** arrow next to the clock. Windows does not let apps show their own icon.

- Each time EzDesk starts with a hidden icon, it shows a notification. Click the notification to open the Settings page where you show the icon (Windows 11: Taskbar › Other system tray icons).
- After three reminders that you close without a click, EzDesk stops the reminders.
- You can also drag the icon from **^** to the taskbar.

If you double-click the exe again, EzDesk restarts.

## Something else

`%TEMP%\EzDesk-debug.log` records the start-up problems.
