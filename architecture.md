# Architecture

EzDesk is a native Win32 desktop utility written in Rust. It uses `windows-rs` and [VirtualDesktopAccessor](https://github.com/Ciantic/VirtualDesktopAccessor). The exe includes `vendor/winvd` for Windows 11 24H2 and later. The prebuilt DLLs are the fallback for older Windows 10 and 11 builds. Everything runs locally with a thin Win32 message-loop adapter plus a dedicated mouse-hook thread.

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
  main --> tray["tray.rs · badge.rs · tile.rs<br/>Shell_NotifyIconW + D2D badge"]
  ctrl --> desk["desktops.rs<br/>bootstrap · --probe · slides"]
  desk -. "Adapter seam" .-> native["native.rs<br/>vendor/winvd (Win11 24H2+)"]
  desk -. "Adapter seam" .-> vda["vda.rs<br/>VirtualDesktopAccessor*.dll"]
```

## Entry point (`src/main.rs`)

`src/main.rs` is a thin Win32 startup and message-loop adapter implementing `controller::Host` (`WinHost`). The startup order is deliberate. `main.rs` first makes these items:

1. The hidden main window (`EzDeskMain`).
2. The message filters, so that a non-elevated Explorer can reach EzDesk in admin mode.
3. The tray icon.

Only then does `desktops::bootstrap` probe the virtual-desktop adapters, and `hooks::start` install the mouse hooks. If Windows virtual desktops are unavailable at login or after an Explorer restart, the tray icon and menu remain usable while `AppController` retries with exponential backoff.

## Modules (`src/`)

The core logic sits in deep modules behind narrow seams. Thus `cargo test` runs headless and never touches real desktops or windows. It tests these parts:

- the policies, gestures, and menus
- the bootstrap fallback
- the Settings coaching

The modules:

- `controller.rs`: `AppController<A: Adapter>` owns startup scheduling/migration (`start`), desktop-connection backoff, Explorer restart recovery, taskbar scroll debouncing (including keeping Task View open), welcome/anti-nag notifications, and tray commands behind the `Host` seam.
- `hold.rs`: `HoldSession<O: WinOps, B: BumpSurface>` owns the full hold-and-carry lifecycle — title-bar/drag qualification (`Win32Ops`), gesture timing, `EdgeState` proximity/drops, desktop switches, and drop-focus restoration — behind `WinOps` and `BumpSurface`. Never mutates other apps' window borders.
- `bumps.rs`: separates pure edge proximity, availability, bounce, hit-test, and destination-tile logic (`EdgeState` / `EdgeDraw`) from the Direct2D layered renderer (`Bumps`, implementing `BumpSurface`).
- `desktops.rs`: `Desktops<A: Adapter>` owns adapter selection (`bootstrap`), child-process `--probe` dispatch, shared `Ctrl+Win` animated slides, and desktop/window operations over `NativeAdapter` (`native.rs`, `vendor/winvd` on Windows 11 24H2+) and `VdaAdapter` (`vda.rs`, DLLs on older Windows).
- `menu.rs`: the self-contained EzDesign Light/Dark Direct2D popup menu (`Menu`). It owns these parts:
  - its Win32 window class and `menu_proc`
  - the in-process keyboard and mouse `Interaction` state machine
  - the green `--success-text` status checks and the `--destructive` Exit item
  - the `WM_MENU_SELECT` notification to the owner window
- `coach.rs`: `CoachCore<U: SettingsUi>` drives Windows 11 Settings discovery, expander walking, focus-loss hiding, and completion fade behind the `SettingsUi` seam (`WinSettingsUi` draws a crisp 2 px `#E53935` frame and `#16A34A` confirmation badge on `Layered`).
- `tray.rs`, `badge.rs`: notification-area icon (`Shell_NotifyIconW`, version 4, standard `NIF_SHOWTIP` tooltip) and Direct2D numeric badge (`Badge` over pure `BadgeState` + `layered::Surface`).
- `tile.rs`: `NumberTile` draws the desktop number as a bold white glyph outline on a solid `#E53935` squircle, on whole pixels. `badge.rs` and `bumps.rs` both use it, so the number has the same shape and proportions in the tray and beside the edge drops. It does not follow the Light/Dark theme.
- `hooks.rs`: dedicated `WH_MOUSE_LL` thread (taskbar wheel outside `TrayNotifyWnd` + non-blocking primary button press) plus `SetWinEventHook` for `EVENT_SYSTEM_MOVESIZESTART`/`END`. Never installs a keyboard hook.
- `layered.rs`, `ui.rs`, `system.rs`, `win.rs`: offscreen Direct2D premultiplied `Surface` and encapsulated `Layered` window (`draw`, `resize`, `present`, `hide`, `Drop`), EzDesign Light/Dark `Theme` tokens + shared Direct2D helpers, INI settings, Windows theme queries, single-pass `tray_icon_status`, startup/MSIX/admin helpers, and Win32 utilities.
- `.cargo/config.toml`: links the C runtime statically (`+crt-static`), so `EzDesk.exe` starts on a fresh Windows without `VCRUNTIME140.dll`. A compile-time assertion in `src/win.rs` refuses any build without it.
- `.github/scripts/build.rs`: embeds `brand/ezdesk.ico` and version metadata into `EzDesk.exe` via `rc.exe` and `Cargo.toml`'s version.

## Data flow

1. **Title-bar press or drag**: `hooks.rs` posts `WM_PRESS` / `WM_MOVESIZE` to `main.rs` → `HoldSession`. At `300 ms`, `HoldSession` opens the edge drops. When the drag starts, it pins the window across desktop switches.
2. **While held (`T_HOLD`, 15 ms)**: `HoldSession::tick` steps `EdgeState`, renders drops before switching, pins the drop windows once, and steps desktops every `750 ms` while held in an edge.
3. **Drop**: `EVENT_SYSTEM_MOVESIZEEND` hides bumps, posts `WM_DROP`, and calls `HoldSession::finish_drop` (`Desktops::drop_here` + `WinOps::focus`) to move, unpin, and refocus the window on the active desktop.
4. **Taskbar scroll**: `WM_WHEEL` → `AppController::step` (250 ms debounce) calls `Desktops::go_to` when Task View is open or `Desktops::slide` otherwise.

## Packaging and run modes

| Mode | Builder | Startup mechanism | Notes |
|------|---------|-------------------|-------|
| **Installer, normal mode** | `.github/scripts/build-release.ps1` + `installer/EzDesk.iss` (Inno Setup, pinned and SHA-256-verified) → `dist/EzDesk-setup.exe` | `HKCU\...\Run` registry value | Installs in `%LOCALAPPDATA%\Programs\EzDesk` with no admin rights. The user must select the three recommended settings. The installer writes `ShowTrayIcon=1` in `settings.ini`. At its next start, EzDesk shows its icon near the clock |
| **Microsoft Store (MSIX)** | `store/build-msix.ps1` → `dist/EzDesk.msix` | Declared MSIX startup task | `release.yml` builds it only on `v*` tags and attaches it to the GitHub Release. A manual dry run checks the layout with `-LayoutOnly`. The package has no signature: Partner Center signs it. It has no `admin/` folder |
| **Installer, admin mode** | The same `EzDesk-setup.exe`, which runs `admin/install.ps1` → `C:\Program Files\EzDesk\` | Elevated logon scheduled task (`EzDesk`) | Works with elevated windows. The installer starts a second, silent copy of itself with admin rights. The first copy keeps its window open, writes the user settings and removes normal mode. `icacls` lets only Administrators write to the install folder |

## Tests & pipelines

| Layer | Where | Run with |
|-------|-------|----------|
| Rust unit tests (`controller`, `hold`, `desktops`, `bumps`, `badge`, `tile`, `menu`, `coach`, `tray`, `ui`, `system`, `hooks`, `fuzz_stress`) | `#[cfg(test)]` modules next to the code | `cargo test` |
| Real-render & resource tests | `badge`: at 16–32 px, the rendered number is white, centred, and ≥ 50 % tall on a red squircle. 100 desktop switches leak no GDI or USER objects. `bumps`: the tile beside the drop shows the same number as the tray. `hooks`: the wheel check stays under 1 ms at p99, so Windows keeps the low-level hook. `tray`: `brand/ezdesk.ico` has 16–256 px | `cargo test` |
| Idle smoke | `.github/scripts/smoke.ps1`, CI job `smoke` | Runs `EzDesk.exe` 45 s untouched: < 1 % CPU, < 60 MB, no handle/GDI/USER growth. Refuses to run next to a running EzDesk |
| Admin mode | CI job `admin-mode` | Runs `admin/install.ps1` on a clean runner, again over that install, then `admin/uninstall.ps1`. It checks the files, the `EzDesk` task with admin rights, and the cleanup |
| Installer | `.github/scripts/test-installer.ps1`, CI job `installer` | Clicks through `EzDesk-setup.exe` on a runner: normal mode, an update, admin mode over it, then uninstall. It saves pictures of each page in light and dark (artifact `installer-shots`) |
| End-to-end | `.github/e2e/scenario.ps1`: CI job `e2e` on the runner, or `start.ps1` in Windows Sandbox (no network) | Mouse only. Hold a window 2.6 s at the right edge: EzDesk makes exactly one new desktop. Turn the wheel on the taskbar: EzDesk goes back and forth. The public `IVirtualDesktopManager` API checks each step. It runs on every PR (CI job `e2e`) and locally in Sandbox |
| App icon | `.github/scripts/make-app-icon.ps1` → `brand/ezdesk.ico`, `brand/ezdesk-128.png`, `brand/ezdesk-1080.png` | Drawn from vectors at 16–256 px. Sizes 16–32 px align to the pixel grid |
| Static checks | Workspace + `vendor/winvd` | `cargo clippy --all-targets -- -D warnings` |
| Dynamic stress & fuzz | `src/fuzz_stress.rs` (state machines, UTF-8 parser, exhaustive `i16` wheel, pin-leak invariant, p95 tick latency) | `cargo test --release --locked -- --ignored stress_fuzz --nocapture` |
| SCA, SAST & Dependabot | `.github/workflows/security.yml`, `.github/deny.toml`, `.github/dependabot.yml` | `cargo deny`, CodeQL (`rust`, `actions`), weekly Dependabot |
| Release packaging & reports | `.github/workflows/bump.yml`, `.github/workflows/release.yml`, `.github/workflows/release-reports.yml`, `.github/scripts/release-report.mjs` | Installer + MSIX + build provenance + CycloneDX 1.5 SBOM + EzDesign Security & Stress PDF reports (`ezdesk-reports.zip`). The files go in a draft release. The last job publishes it when all files are there |
