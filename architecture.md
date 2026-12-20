# Architecture

EzDesk is a native Win32 desktop utility written in Rust on top of `windows-rs` and [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor) (`vendor/winvd` compiled in for Windows 11 24H2+, and the prebuilt DLLs as a fallback for older Windows 10/11 builds). Everything runs locally with a thin Win32 message-loop adapter plus a dedicated mouse-hook thread.

```mermaid
flowchart LR
  user([User mouse]) --> hooks["hooks.rs<br/>WH_MOUSE_LL thread +<br/>SetWinEventHook"]
  hooks -- "WM_PRESS / WM_WHEEL /<br/>WM_MOVESIZE" --> main["main.rs<br/>WinHost &amp; message loop"]
  main --> ctrl["controller.rs<br/>AppController&lt;Adapter&gt;"]
  ctrl -. "Host seam" .-> main
  main --> session["hold.rs<br/>HoldSession (EdgeState +<br/>qualification + focus)"]
  session -. "WinOps / BumpSurface" .-> bumps["bumps.rs<br/>D2D edge drops"]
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
- `hold.rs`: `HoldSession<O: WinOps, B: BumpSurface>` owns the full hold-and-carry lifecycle — title-bar/drag qualification (`Win32Ops`), gesture timing, `EdgeState` proximity/drops, desktop switches, and drop-focus restoration — behind `WinOps` and `BumpSurface`. Never mutates other apps' window borders.
- `bumps.rs`: separates pure edge proximity, availability, bounce, hit-test, and destination-tile logic (`EdgeState` / `EdgeDraw`) from the Direct2D layered renderer (`Bumps`, implementing `BumpSurface`).
- `desktops.rs`: `Desktops<A: Adapter>` owns adapter selection (`bootstrap`), child-process `--probe` dispatch, shared `Ctrl+Win` animated slides, and desktop/window operations over `NativeAdapter` (`native.rs`, `vendor/winvd` on Windows 11 24H2+) and `VdaAdapter` (`vda.rs`, DLLs on older Windows).
- `menu.rs`: self-contained EzDesign Light/Dark Direct2D popup menu (`Menu`) owning its Win32 window class, `menu_proc`, in-process keyboard/mouse `Interaction` state machine, green `--success-text` status checks, `--destructive` Exit item, and `WM_MENU_SELECT` notification to the owner window.
- `coach.rs`: `CoachCore<U: SettingsUi>` drives Windows 11 Settings discovery, expander walking, focus-loss hiding, and completion fade behind the `SettingsUi` seam (`WinSettingsUi` draws a crisp 2 px `#E53935` frame and `#16A34A` confirmation badge on `Layered`).
- `tray.rs`, `badge.rs`: notification-area icon (`Shell_NotifyIconW`, version 4, standard `NIF_SHOWTIP` tooltip) and Direct2D numeric badge (`Badge` over pure `BadgeState` + `layered::Surface`, following the Windows taskbar Light/Dark theme with an `#E53935` brand underline).
- `hooks.rs`: dedicated `WH_MOUSE_LL` thread (taskbar wheel outside `TrayNotifyWnd` + non-blocking primary button press) plus `SetWinEventHook` for `EVENT_SYSTEM_MOVESIZESTART`/`END`. Never installs a keyboard hook.
- `layered.rs`, `ui.rs`, `system.rs`, `win.rs`: offscreen Direct2D premultiplied `Surface` and encapsulated `Layered` window (`draw`, `resize`, `present`, `hide`, `Drop`), EzDesign Light/Dark `Theme` tokens + shared Direct2D helpers, INI settings, Windows theme queries, single-pass `tray_icon_status`, startup/MSIX/admin helpers, and Win32 utilities.
- `.cargo/config.toml`: links the C runtime statically (`+crt-static`), so `EzDesk.exe` starts on a fresh Windows without `VCRUNTIME140.dll`; a compile-time assertion in `src/win.rs` refuses any build without it.
- `.github/scripts/build.rs`: embeds `brand/ezdesk.ico` and version metadata into `EzDesk.exe` via `rc.exe` and `Cargo.toml`'s version.

## Data flow

1. **Title-bar press or drag**: `hooks.rs` posts `WM_PRESS` / `WM_MOVESIZE` to `main.rs` → `HoldSession`. At `300 ms`, `HoldSession` opens the edge drops; on drag start it pins the window across desktop switches.
2. **While held (`T_HOLD`, 15 ms)**: `HoldSession::tick` steps `EdgeState`, renders drops before switching, pins the drop windows once, and steps desktops every `750 ms` while held in an edge.
3. **Drop**: `EVENT_SYSTEM_MOVESIZEEND` hides bumps, posts `WM_DROP`, and calls `HoldSession::finish_drop` (`Desktops::drop_here` + `WinOps::focus`) to move, unpin, and refocus the window on the active desktop.
4. **Taskbar scroll**: `WM_WHEEL` → `AppController::step` (250 ms debounce) calls `Desktops::go_to` when Task View is open or `Desktops::slide` otherwise.

## Packaging and run modes

| Mode | Builder | Startup mechanism | Notes |
|------|---------|-------------------|-------|
| **Zip (simple mode)** | `.github/scripts/build-release.ps1` → `dist/EzDesk.zip` (built on `v*` tags by `release.yml`) | `HKCU\...\Run` registry value | Builds release `EzDesk.exe` (with embedded icon/version info), bundles SHA-256-verified VDA DLLs for older Windows and `admin/`; the tray number is drawn at runtime, so no `.ico` files ship |
| **Microsoft Store (MSIX)** | `store/build-msix.ps1` → `dist/EzDesk.msix` | Declared MSIX startup task | Built only on `v*` tags and attached to the GitHub Release (a manual dry run checks the layout with `-LayoutOnly`); unsigned, signed on Partner Center submission; excludes `admin/` |
| **Admin mode** | `admin/install.ps1` → `C:\Program Files\EzDesk\` | Elevated logon scheduled task (`EzDesk`) | Supports elevated windows; locks install folder to Administrators write-only via `icacls` |

## Tests & pipelines

| Layer | Where | Run with |
|-------|-------|----------|
| Rust unit tests (`controller`, `hold`, `desktops`, `bumps`, `badge`, `menu`, `coach`, `tray`, `ui`, `system`, `hooks`, `fuzz_stress`) | `#[cfg(test)]` modules next to the code | `cargo test` |
| Real-render & resource tests | `badge` (rendered number centred, ≥ 50 % tall, close to the bar at 16–32 px; 100 desktop switches leak no GDI/USER objects), `hooks` (wheel check p99 < 1 ms, so Windows never drops the low-level hook), `tray` (`brand/ezdesk.ico` has 16–256 px) | `cargo test` |
| Idle smoke | `.github/scripts/smoke.ps1`, CI job `smoke` | Runs `EzDesk.exe` 45 s untouched: < 1 % CPU, < 60 MB, no handle/GDI/USER growth. Refuses to run next to a running EzDesk |
| End-to-end | `.github/e2e/scenario.ps1`: CI job `e2e` on the runner, or `start.ps1` in Windows Sandbox (no network) | Mouse-only: hold a window 2.6 s at the right edge → exactly one new desktop; wheel on the taskbar → back and forth. Checked with the public `IVirtualDesktopManager` API. Runs on every PR (CI job `e2e`) and locally in Sandbox |
| App icon | `.github/scripts/make-app-icon.ps1` → `brand/ezdesk.ico` | Vector-drawn 16–256 px; 16–32 px snapped to the pixel grid |
| Static checks | Workspace + `vendor/winvd` | `cargo clippy --all-targets -- -D warnings` |
| Dynamic stress & fuzz | `src/fuzz_stress.rs` (state machines, UTF-8 parser, exhaustive `i16` wheel, pin-leak invariant, p95 tick latency) | `cargo test --release --locked -- --ignored stress_fuzz --nocapture` |
| SCA, SAST & Dependabot | `.github/workflows/security.yml`, `.github/deny.toml`, `.github/dependabot.yml` | `cargo deny`, CodeQL (`rust`, `actions`), weekly Dependabot |
| Release packaging & reports | `.github/workflows/release.yml`, `.github/workflows/release-reports.yml`, `.github/scripts/release-report.mjs` | Zip + MSIX + CycloneDX 1.5 SBOM + EzDesign Security & Stress PDF reports (`ezdesk-reports.zip`) |
