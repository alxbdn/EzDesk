# Glossary

Domain terms used across EzDesk's codebase, architecture, and pull requests.

- **AppController** (`src/controller.rs`): The policy module owning virtual-desktop connection backoff, Explorer restart recovery, taskbar scroll debouncing, onboarding/anti-nag notifications, and tray menu commands behind the `Host` seam.
- **Badge** (`src/badge.rs`): The live Direct2D-rendered desktop number icon shown in the Windows notification area, rolling up or down on desktop switches.
- **BumpSurface / EdgeState** (`src/bumps.rs`): The screen-edge drop visuals and their pure proximity, availability, bounce, hit-test, and destination-tile state.
- **Coach** (`src/coach.rs`): The Windows 11 Settings guide that locates a Windows setting via UI Automation (expanding folded sections as needed), highlights its row, and fades once the user enables it.
- **Desktops** (`src/desktops.rs`): The virtual-desktop module owning adapter selection (`bootstrap`), child-process probing (`--probe`), animated slide shortcuts, and desktop/window operations behind the `Adapter` seam (`NativeAdapter`, `VdaAdapter`, `FakeDesktops`).
- **HeldWindow** (`src/held.rs`): Tracks the window currently held by the user, pulsing its Windows 11 DWM border while still and guaranteeing default border restoration on release and `Drop`.
- **HoldSession** (`src/hold.rs`): Coordinates `HoldGesture`, `HeldWindow`, `EdgeState`, and `BumpSurface` into one end-to-end window-carry gesture behind narrow `WinOps` and `BumpSurface` seams.
- **Host** (`src/controller.rs`): The OS seam separating `AppController` from Win32 timers, settings, tray UI, Settings guides, and shell actions (`WinHost` in production, `FakeHost` in tests).
- **Menu** (`src/menu.rs`): The self-contained dark zinc Direct2D popup menu for the tray icon, owning its Win32 window, input state machine, and `WM_MENU_SELECT` dispatch.
