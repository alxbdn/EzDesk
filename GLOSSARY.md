# Glossary

Domain terms used across EzDesk's codebase, architecture, and pull requests.

- **AppController** (`src/controller.rs`): The policy module owning virtual-desktop connection backoff, Explorer restart recovery, taskbar scroll debouncing, onboarding/anti-nag notifications, and tray menu commands behind the `Host` seam.
- **Badge / BadgeState** (`src/badge.rs`): The live Direct2D-rendered desktop number icon shown in the Windows notification area (`Badge`), backed by pure roll/flash state (`BadgeState`) and a shared `Surface`.
- **BumpSurface / EdgeState** (`src/bumps.rs`): The screen-edge drop visuals and their pure proximity, availability, bounce, hit-test, and destination-tile state.
- **Coach** (`src/coach.rs`): The Windows 11 Settings guide that locates a Windows setting via UI Automation (expanding folded sections as needed), highlights its row, and fades once the user enables it.
- **Desktops** (`src/desktops.rs`): The virtual-desktop module owning adapter selection (`bootstrap`), child-process probing (`--probe`), animated slide shortcuts, and desktop/window operations behind the `Adapter` seam (`NativeAdapter`, `VdaAdapter`, `FakeDesktops`).
- **HeldWindow** (`src/held.rs`): Tracks the window currently held by the user, pulsing its Windows 11 DWM border while still and guaranteeing default border restoration on release and `Drop`.
- **HoldSession** (`src/hold.rs`): Owns the end-to-end window-carry gesture — title-bar/drag qualification, gesture timing, `HeldWindow` border lighting, `EdgeState` / `BumpSurface` drops, desktop switches, and drop-focus restoration — behind `WinOps` and `BumpSurface`.
- **Host** (`src/controller.rs`): The OS seam separating `AppController` from Win32 timers, settings, tray UI, Settings guides, and shell actions (`WinHost` in production, `FakeHost` in tests).
- **Layered / Surface** (`src/layered.rs`): Offscreen premultiplied Direct2D `Surface` (reused by `Badge` and `Layered`) and encapsulated click-through `Layered` popup window with `draw`, `resize`, `present`, `hide`, and RAII `Drop`.
- **Menu** (`src/menu.rs`): The self-contained dark zinc Direct2D popup menu for the tray icon, owning its Win32 window, input state machine, and `WM_MENU_SELECT` dispatch.
