# Build from source

You need [Rust](https://rustup.rs). With the MSVC toolchain and the Windows SDK, the exe also gets its own icon and version information.

```powershell
cargo test
powershell -ExecutionPolicy Bypass -File .\.github\scripts\build-release.ps1 -Version 0.0.1
```

The script does these steps:

1. It builds `EzDesk.exe`.
2. It downloads pinned versions of VirtualDesktopAccessor and checks their SHA256.
3. It downloads a pinned version of Inno Setup and checks its SHA256.
4. It writes `dist\EzDesk-setup.exe`.

The **Bump & Release** workflow makes a `v*` tag. GitHub Actions then runs the same build and publishes the release. To test the build without a release, run the **Release** workflow on a branch.

## Code

The code is in `src\`:

- `controller.rs`: the lifecycle policy and the menu commands.
- `hold.rs`: the session that holds and carries a window.
- `desktops.rs`: the Windows virtual desktops behind one seam, with two adapters. The exe includes `native.rs`, for Windows 11 24H2 and later. `vda.rs` uses the DLL, for older Windows versions.
- `ui.rs`, `layered.rs`, and `bumps.rs`: the EzDesign theme and the side drops.
- `tray.rs`, `badge.rs`, `tile.rs`, and `menu.rs`: the desktop number and its menu.
- `coach.rs`: the Settings guides.
- `hooks.rs`: the mouse.
- `system.rs`: the settings, the startup, and the taskbar.
- `main.rs`: connects all the parts.

The tests (`cargo test`) never touch your desktops or your screen. [architecture.md](../architecture.md) explains the design.
