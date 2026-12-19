# Architecture

EzDesk is a native Win32 desktop utility written in Rust on top of `windows-rs` and [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor) (`vendor/winvd` compiled in for Windows 11 24H2+, and the prebuilt DLLs as a fallback for older Windows 10/11 builds). Everything runs locally with a single-threaded Win32 message loop plus a dedicated mouse-hook thread.

```mermaid
flowchart LR
  user([User mouse]) --> hooks["hooks.rs<br/>WH_MOUSE_LL thread +<br/>SetWinEventHook"]
  hooks -- "WM_PRESS / WM_WHEEL /<br/>WM_MOVESIZE" --> main["main.rs<br/>App & message loop"]
  main --> hold["hold.rs<br/>HoldGesture state machine"]
  hold -- "Intents" --> main
  main --> held["held.rs<br/>DWMWA_BORDER_COLOR"]
  main --> visuals["bumps.rs · badge.rs · menu.rs · coach.rs<br/>ui.rs · glow.rs · layered.rs (Direct2D)"]
  main --> tray["tray.rs<br/>Shell_NotifyIconW"]
  main --> desk["desktops.rs<br/>Desktops&lt;Adapter&gt;"]
  desk --> native["native.rs<br/>vendor/winvd (Win11 24H2+)"]
  desk --> vda["vda.rs<br/>VirtualDesktopAccessor*.dll"]
  native --> win[(Windows Virtual Desktops)]
  vda --> win
```

## Entry point (`src/main.rs`)

Startup order is deliberate: the hidden main window (`EzDeskMain`), message filters (so non-elevated Explorer can reach EzDesk in admin mode), and the tray icon are created first, before probing virtual-desktop adapters or starting the mouse hooks. If Windows virtual desktops are not reachable yet (at login or after an Explorer restart), the tray icon and menu remain usable and `update_tray` retries with exponential backoff.

To avoid crashing on incompatible Windows builds, `main` probes each virtual-desktop adapter in a short-lived child process (`EzDesk.exe --probe native` / `--probe dll`) before loading it in the main process.

## Modules (`src/`)

Pure state and geometry modules sit behind traits/adapters so `cargo test` runs headless without touching real desktops, windows, or Direct2D:

- `hold.rs`: `HoldGesture` state machine (`Idle` → `Pressed` → `Dragging` → `Idle`). Takes mouse/edge frames and returns declarative `Intent` values (`Open`, `Carry`, `Close`, `Step`, `Drop`).
- `desktops.rs`: `Desktops<A: Adapter>` provides all virtual-desktop operations (`count`, `current`, `name`, `pin`, `drop_here`, `go_to`, `slide`, `listen`). Includes `FakeDesktops` for unit tests.
- `native.rs`: `NativeAdapter` backed by the vendored `winvd` crate (`vendor/winvd`) for Windows 11 24H2+ (build >= 26100), using `Ctrl+Win` shortcuts where animated slides are wanted.
- `vda.rs`: `VdaAdapter` dynamically loads `VirtualDesktopAccessor.dll` (Windows 11) or `VirtualDesktopAccessor-win10.dll` (Windows 10) and implements the `--probe` child-process safety check.
- `held.rs`: `HeldWindow<O: WinOps>` pulses the held window's Windows 11 DWM border (`DWMWA_BORDER_COLOR`) while still and guarantees `release()` restores the default border on drop or shutdown.
- `hooks.rs`: runs a low-level mouse hook (`WH_MOUSE_LL`) on its own thread (intercepting taskbar wheel events outside `TrayNotifyWnd` and reporting primary button presses without blocking them) alongside `SetWinEventHook` for `EVENT_SYSTEM_MOVESIZESTART`/`END`. Never installs a keyboard hook.
- `bumps.rs`, `glow.rs`, `layered.rs`, `ui.rs`: Direct2D layered click-through edge drops (`Bumps`) that grow as a held window approaches a screen edge, show the destination desktop tile (`+` past the last desktop), and fill with white over `750 ms` before sliding.
- `tray.rs`, `badge.rs`, `menu.rs`: notification-area icon (`Shell_NotifyIconW`, version 4) with a Direct2D rolling numeric badge (`Badge`), standard hover tooltip, single-click Task View (`Win+Tab`), and a dark zinc Direct2D right-click menu (`Menu`).
- `coach.rs`: uses Windows UI Automation (`IUIAutomation`) on Windows 11 to locate and highlight the matching toggle in Windows Settings when the user opens taskbar or tray-icon settings from EzDesk.
- `system.rs`, `win.rs`: INI settings (`%APPDATA%\EzDesk\settings.ini`), `HKCU\...\Run` startup management, MSIX package detection, admin checks, taskbar/tray-icon state detection, and Win32 helpers.
- `build.rs`: embeds `brand/ezdesk.ico` and version metadata into `EzDesk.exe` via `rc.exe` and `Cargo.toml`'s version.

## Data flow

1. **Title-bar press or drag**: `hooks.rs` posts `WM_PRESS` / `WM_MOVESIZE` to `main.rs`, which feeds `HoldGesture`. At `300 ms`, `Intent::Open` shows `Bumps` and lights the window border; on drag start, `Intent::Carry` pins the window across desktop switches.
2. **While held (`T_HOLD`, 15 ms)**: `Bumps::frame` draws the edge drops and reports edge contact; `HoldGesture::tick` emits `Intent::Step` every `750 ms` while held in an edge.
3. **Drop**: `EVENT_SYSTEM_MOVESIZEEND` emits `Intent::Drop`; `main.rs` hides the bumps, restores the window border, posts `WM_DROP`, and calls `Desktops::drop_here` to move and unpin the window on the active desktop.
4. **Taskbar scroll**: `WM_WHEEL` debounces (`250 ms`) and calls `Desktops::go_to` when Task View is open (so Task View stays open) or `Desktops::slide` otherwise.

## Packaging and run modes

| Mode | Builder | Startup mechanism | Notes |
|------|---------|-------------------|-------|
| **Zip (simple mode)** | `build-release.ps1` → `dist/EzDesk.zip` | `HKCU\...\Run` registry value | Builds release `EzDesk.exe` (with embedded icon/version info), bundles SHA-256-verified VDA DLLs for older Windows, icons (`make-icons.ps1`), and `admin/` |
| **Microsoft Store (MSIX)** | `store/build-msix.ps1` → `dist/EzDesk.msix` | Declared MSIX startup task | Unsigned package signed on Partner Center submission; excludes `admin/` |
| **Admin mode** | `admin/install.ps1` → `C:\Program Files\EzDesk\` | Elevated logon scheduled task (`EzDesk`) | Supports elevated windows; locks install folder to Administrators write-only via `icacls` |

## Tests

| Layer | Where | Run with |
|-------|-------|----------|
| Rust unit tests (`hold`, `desktops`, `held`, `glow`, `bumps`, `badge`, `menu`, `coach`, `tray`, `ui`, `system`) | `#[cfg(test)]` modules next to the code | `cargo test` |
| Static checks | Workspace + `vendor/winvd` | `cargo clippy --all-targets -- -D warnings` |
| Packaging verification | `.github/workflows/release.yml` (release build, zip contents, `/` separators, EXE version info, MSIX manifest) | Run in GitHub Actions |
