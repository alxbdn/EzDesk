# How it works

You use EzDesk with the mouse only.

Windows has virtual desktops, but to move a window to another desktop, you must open Task View. Also, nothing shows which desktop is the current one. EzDesk puts both under the mouse.

EzDesk does one task, and it stays small and fast. It uses Rust.

## Gestures

| Action | Effect |
|---|---|
| Hold a window by its title bar for a moment (moving it or not) | A red drop shows on the left and right edges of the screen, half-way down. Each drop touches the edge and ends in long thin points |
| Bring the window to an edge | That drop grows longer and thicker. A red tile next to it shows the number of the desktop on that side |
| Hold it against the edge | The drop fills with white from its middle. Then you go to the previous or next desktop with the window, one desktop every 0.75 s. After the last desktop, the tile shows a **+** and EzDesk makes one new desktop. One hold makes one new desktop at most |
| Let go | The window stays on the current desktop. The drops disappear |
| Scroll on the taskbar | Previous or next desktop |
| Scroll on the tray (volume, clock…) | Normal Windows behavior. The volume still works |
| Click the tray icon (the desktop number) | Task View |
| Right-click the tray icon | The tray menu opens |

Windows Snap keeps working. Let go against the edge before the drop fills (0.75 s), and Windows snaps the window to half the screen as usual.

## Desktop number

The tray icon is a red tile with the number of the current desktop in white. It is the same on a dark and a light taskbar. After desktop 99, it shows a **+**.

![The desktop number on a dark and a light taskbar](icons.png)

## Tray menu

The tray menu has these options:

- **Task View**
- **Hold a window to move it between desktops**
- **Show this icon on the taskbar**
- **Taskbar: show apps from all desktops**
- **Start with Windows**
- **Help**
- **Restart**
- **Exit**

## Apps from all desktops

Sometimes the taskbar shows only the apps of the current desktop. The first time you change desktops in this case, a notification offers to show all apps. Click the notification to change the setting. The Store version opens the Settings page with this switch.

**Taskbar: show apps from all desktops** (tray menu) activates a Windows setting. Then the taskbar shows the open apps of all desktops, not only of the current desktop. Click an app on another desktop to go to that desktop. In the Store version, this option opens the Settings page (Multitasking › Desktops) with the setting.

## Earlier versions

- Version 1.3 removed the keyboard shortcuts (`Alt + 1…9` and `Alt + Shift + 1…9`).
- Version 1.4 removed the desktop dock.
- Version 1.5 removed the mini-dock on the tray number.

The [release notes](release-notes/) give all the changes.
