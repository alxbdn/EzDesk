# Microsoft Store submission: ready-to-paste answers

## Product identity → `store/identity.json`

After reserving the name, copy these 3 values from **Partner Center → your app → Product management → Product identity** into `store/identity.json`:

| Partner Center | identity.json |
|---|---|
| Package/Identity/Name | `IdentityName` |
| Package/Identity/Publisher | `Publisher` (starts with `CN=`) |
| Package/Properties/PublisherDisplayName | `PublisherDisplayName` |

## Pricing and availability

- **Price:** Free
- **Markets:** all
- **Visibility:** Public

## Properties

- **Category:** Productivity (or Utilities & tools)
- **Privacy policy URL:** https://github.com/alxbdn/ezdesk/blob/main/PRIVACY.md
- **Website:** https://github.com/alxbdn/ezdesk
- **Support contact:** https://github.com/alxbdn/ezdesk/issues

## Age ratings

Answer "No" to every content question (no violence, chat, user-generated content, purchases, location…). The result is 3+ / Everyone.

## Packages

Upload `EzDesk.msix` from the GitHub Release of that version. The release workflow builds it with your real identity when you push the `vX.Y.Z` tag.

### Restricted capability: `runFullTrust`

Partner Center asks you to justify it. Paste:

> EzDesk is a classic Win32 desktop app, written in Rust and open source. It needs full trust for these tasks:
>
> • Watch window drags and mouse presses in all apps. When you hold a window, EzDesk shows drops on the screen edges to move the window to another desktop.
> • Show those drops above other windows.
> • React to the mouse wheel on the taskbar.
> • Show its notification-area icon with the current desktop number.
> • Call the Windows virtual desktop APIs through the open-source VirtualDesktopAccessor library.
>
> EzDesk does not access the network, user files, or personal data. Source: https://github.com/alxbdn/ezdesk

## Store listing (English)

**Product name:** EzDesk (reserved, Store ID `9MV9P36W441C`). It must match `DisplayName` in `store/identity.json`. Earlier name: Desktop Switcher - Virtual Desktop Shortcuts.

**Short description**

> Move windows between virtual desktops with the mouse alone, and always see which desktop you're on.

**Description**

> Windows has virtual desktops. But to move a window to another desktop, you must go through Task View, and nothing shows the current desktop. EzDesk makes it a mouse gesture.
>
> • Hold a window by its title bar for a moment. A red drop shows on each edge of the screen. Move the window to an edge, and the drop grows and shows the number of that desktop. Hold the window there. The drop fills with white, and you go to that desktop with the window. After the last desktop, EzDesk makes one new desktop.
> • Scroll on the taskbar to go to the previous or next desktop. On the volume icon, the mouse wheel still changes the volume.
> • The tray icon shows the number of the current desktop. The number slides left or right when you change desktops. Click it to open Task View.
>
> Organize your work the way you think: one desktop for meetings, one for email and the web, and one for code. There are no shortcuts to learn.
>
> Works on Windows 11 and Windows 10. Free and open source (MIT). No account, no tracking, no internet connection.
>
> Tip: if the numbered icon is not near the clock, click the ^ arrow next to the clock. Drag the icon to the taskbar.

**Features** (one per line in Partner Center)

> Hold a window at a side of the screen to move it to the next or previous desktop.
> Red drops on the screen edges that grow when the window comes near.
> Scroll on the taskbar to go through your desktops.
> Tray icon with the current desktop number, large and easy to read.
> Starts with Windows (you can change this in Settings › Apps › Startup).
> Free, open source, and no tracking.

**Keywords** (up to 7): virtual desktop, desktop switcher, workspaces, productivity, drag and drop, multitasking, window manager

**Screenshots:** at least 1, 1366 × 768 or larger (PNG). Real screenshots of your taskbar with the numbered icon work best, or frames from the promo video.

**What's new in this version**

> • A new look with the EzDesign colors and a new logo. EzDesk follows the Windows light or dark theme.
> • Red drops on the screen edges. They fill with white before you go to the next desktop.
> • The tray number is larger and centered. It slides left or right when you change desktops.
> • One hold at the screen edge makes one new desktop at most.
> • EzDesk no longer shows desktop previews on the tray number. Click the number to open Task View.

**Logo for the listing:** `brand/ezdesk-1080.png` (1:1 box art). Larger sizes come from `brand/ezdesk.svg`.
