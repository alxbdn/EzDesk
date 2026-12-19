# Architecture

EzDesk is a native Win32 desktop utility written in Rust on top of `windows-rs` and [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor) (`vendor/winvd` compiled in for Windows 11 24H2+, and the prebuilt DLLs as a fallback for older Windows 10/11 builds). Everything runs locally with a thin Win32 message-loop adapter plus a dedicated mouse-hook thread.

```mermaid
flowchart LR
  user([User mouse]) --> hooks["hooks.rs<br/>WH_MOUSE_LL thread +<br/>SetWinEventHook"]
  hooks -- "WM_PRESS / WM_WHEEL /<br/>WM_MOVESIZE" --> main["main.rs<br/>WinHost &amp; message loop"]
  main --> ctrl["controller.rs<br/>AppController&lt;Adapter&gt;"]
  ctrl -. "Host seam" .-> main
  main --> session["hold.rs<br/>HoldSession (HeldWindow +<br/>EdgeState + qualification)"]
  session -. "WinOps / BumpSurface" .-> bumps["bumps.rs · held.rs<br/>D2D edge drops &amp; DWM border"]
  main --> menu["menu.rs<br/>self-contained D2D popup"]
  main --> coach["coach.rs<br/>CoachCore + SettingsUi seam"]
  main --> tray["tray.rs · badge.rs<br/>Shell_NotifyIconW + D2D badge"]
  ctrl --> desk["desktops.rs<br/>bootstrap · --probe · slides"]
  desk -. "Adapter seam" .-> native["native.rs<br/>vendor/winvd (Win11 24H2+)"]
  desk -. "Adapter seam" .-> vda["vda.rs<br/>VirtualDesktopAccessor*.dll"]
```

## Entry point (`src/main.rs`)

`src/main.rs` is a thin Win32 startup and message-loop adapter implementing `controller::Host` (`WinHost`). Startup order is deliberate: the hidden main window (`EzDeskMain`), message filters (so non-elevated Explorer can reach EzDesk in admin mode), and the tray icon are created first, before `desktops::bootstrap` probes virtual-desktop adapters or `hooks::start` installs the mouse hooks. If Windows virtual desktops are unavailable at login or after an Explorer restart, the tray icon and menu remain usable while `AppController` retries with exponential backoff.

## Modules (`src/`)

Core logic sits in deep modules behind narrow seams so `cargo test` exercises policies, gestures, menus, bootstrap fallback, and Settings coaching headlessly without touching real desktops or windows:

- `controller.rs`: `AppController<A: Adapter>` owns startup scheduling/migration (`start`), desktop-connection backoff, Explorer restart recovery, taskbar scroll debouncing (including keeping Task View open), welcome/anti-nag notifications, and tray commands behind the `Host` seam.
- `hold.rs`: `HoldSession<O: WinOps, B: BumpSurface>` owns the full hold-and-carry lifecycle — window qualification, gesture timing, `HeldWindow` border lighting, `EdgeState` proximity/drops, desktop switches, and drop-focus restoration — behind `WinOps` and `BumpSurface`.
- `held.rs`: `HeldWindow<O: WinOps>` pulses the held window's Windows 11 DWM border (`DWMWA_BORDER_COLOR`) via the `Dwm` adapter (which also implements title-bar/drag qualification, work-area lookup, and focus) and restores it automatically on `release()` and `Drop`.
- `bumps.rs`: separates pure edge proximity, availability, bounce, hit-test, and destination-tile logic (`EdgeState` / `EdgeDraw`) from the Direct2D layered renderer (`Bumps`, implementing `BumpSurface`).
- `desktops.rs`: `Desktops<A: Adapter>` owns adapter selection (`bootstrap`), child-process `--probe` dispatch, shared `Ctrl+Win` animated slides, and desktop/window operations over `NativeAdapter` (`native.rs`, `vendor/winvd` on Windows 11 24H2+) and `VdaAdapter` (`vda.rs`, DLLs on older Windows).
- `menu.rs`: self-contained dark zinc Direct2D popup menu (`Menu`) owning its Win32 window class, `menu_proc`, in-process keyboard/mouse `Interaction` state machine, and `WM_MENU_SELECT` notification to the owner window.
- `coach.rs`: `CoachCore<U: SettingsUi>` drives Windows 11 Settings discovery, expander walking, focus-loss hiding, and completion fade behind the `SettingsUi` seam (`WinSettingsUi` uses COM UI Automation, Registry, and `Layered`).
- `tray.rs`, `badge.rs`: notification-area icon (`Shell_NotifyIconW`, version 4, standard `NIF_SHOWTIP` tooltip) and Direct2D rolling numeric badge (`Badge` over pure `BadgeState` + `layered::Surface`).
- `hooks.rs`: dedicated `WH_MOUSE_LL` thread (taskbar wheel outside `TrayNotifyWnd` + non-blocking primary button press) plus `SetWinEventHook` for `EVENT_SYSTEM_MOVESIZESTART`/`END`. Never installs a keyboard hook.
- `layered.rs`, `glow.rs`, `ui.rs`, `system.rs`, `win.rs`: offscreen Direct2D premultiplied `Surface` and encapsulated `Layered` window (`draw`, `resize`, `present`, `hide`, `Drop`), `glow` palette, dark zinc theme + shared stroke helpers, INI settings, single-pass `tray_icon_status`, startup/MSIX/admin helpers, and Win32 utilities.
- `build.rs`: embeds `brand/ezdesk.ico` and version metadata into `EzDesk.exe` via `rc.exe` and `Cargo.toml`'s version.

## Data flow

1. **Title-bar press or drag**: `hooks.rs` posts `WM_PRESS` / `WM_MOVESIZE` to `main.rs` → `HoldSession`. At `300 ms`, `HoldSession` opens the edge drops and lights the window border; on drag start it pins the window across desktop switches.
2. **While held (`T_HOLD`, 15 ms)**: `HoldSession::tick` steps `EdgeState`, renders drops before switching, pins the drop windows once, updates `HeldWindow`, and steps desktops every `750 ms` while held in an edge.
3. **Drop**: `EVENT_SYSTEM_MOVESIZEEND` hides bumps, restores the window border, posts `WM_DROP`, and calls `Desktops::drop_here` to move and unpin the window on the active desktop.
4. **Taskbar scroll**: `WM_WHEEL` → `AppController::step` (250 ms debounce) calls `Desktops::go_to` when Task View is open or `Desktops::slide` otherwise.

## Packaging and run modes

| Mode | Builder | Startup mechanism | Notes |
|------|---------|-------------------|-------|
| **Zip (simple mode)** | `build-release.ps1` → `dist/EzDesk.zip` | `HKCU\...\Run` registry value | Builds release `EzDesk.exe` (with embedded icon/version info), bundles SHA-256-verified VDA DLLs for older Windows, icons (`make-icons.ps1`), and `admin/` |
| **Microsoft Store (MSIX)** | `store/build-msix.ps1` → `dist/EzDesk.msix` | Declared MSIX startup task | Unsigned package signed on Partner Center submission; excludes `admin/` |
| **Admin mode** | `admin/install.ps1` → `C:\Program Files\EzDesk\` | Elevated logon scheduled task (`EzDesk`) | Supports elevated windows; locks install folder to Administrators write-only via `icacls` |

## Tests

| Layer | Where | Run with |
|-------|-------|----------|
| Rust unit tests (`controller`, `hold`, `desktops`, `held`, `glow`, `bumps`, `badge`, `menu`, `coach`, `tray`, `ui`, `system`, `hooks`) | `#[cfg(test)]` modules next to the code | `cargo test` |
| Static checks | Workspace + `vendor/winvd` | `cargo clippy --all-targets -- -D warnings` |
| Packaging verification | `.github/workflows/release.yml` (release build, zip contents, `/` separators, EXE version info, MSIX manifest) | Run in GitHub Actions |
