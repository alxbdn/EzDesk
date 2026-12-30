# Contributing to EzDesk

Thanks for your interest! Bug reports, ideas, and pull requests are all welcome.

## Report a bug or suggest an idea

Open an [issue](https://github.com/alxbdn/ezdesk/issues). For a bug, include this information:

- your EzDesk version
- your Windows version and build number (`winver`)
- how you installed EzDesk: Microsoft Store, installer (normal), or installer (admin mode)
- what you did, what you expected, and what happened

For a **security problem**, do not open an issue: follow [SECURITY.md](SECURITY.md).

## Set up

You need Windows 10 or Windows 11, [Rust](https://rustup.rs) (stable), and the MSVC toolchain with the Windows SDK (for embedding the app icon and version info):

```powershell
cargo test
cargo build --release
```

The source lives in `src/`, with a vendored copy of `winvd` in `vendor/winvd/` for Windows 11 24H2+. See [architecture.md](../architecture.md) for how the modules fit together.

## Send a pull request

1. Fork the repository and create a branch from `main`.
2. Keep the change focused: one fix or one feature per pull request.
3. **Add tests for new behavior and for every bug fix** (see [Test policy](#test-policy)). Unit tests sit in `#[cfg(test)]` modules next to the code.
4. Run the local checks before opening or updating a pull request:

   ```powershell
   cargo test
   cargo clippy --all-targets -- -D warnings
   ```

5. Sign off every commit (`git commit -s`), see [Developer Certificate of Origin](#developer-certificate-of-origin).
6. Open the pull request. Describe what changes for the user, and say if you tested it on Windows. Add screenshots or a clip for visible changes.

## Test policy

- **New functionality must come with tests** in `cargo test`. Keep Windows APIs behind traits (`Adapter`, `WinOps`) and pure helpers so tests run headless without touching real desktops or windows.
- **Every bug fix must come with a regression test.** The test fails before the fix and passes after it. The only exception is a bug that occurs only with live Windows internals. In that case, say why in the pull request.

## Style

- Keep functions small and named after what they do for the user.
- EzDesk is mouse-only, local, and offline: no keyboard shortcuts, no keyboard hooks (`WH_KEYBOARD_LL`), no telemetry, no accounts, and no network calls.
- Undo any temporary change made to another app's window (pin state, `DWMWA_BORDER_COLOR`) on drop and on shutdown.
- Keep `src/main.rs` startup order intact: main window and tray icon initialize before probing virtual-desktop adapters or starting mouse hooks.

## Developer Certificate of Origin

`git commit -s` adds a sign-off line (`Signed-off-by: Your Name <email>`) to the commit. With this line, you certify the [Developer Certificate of Origin 1.1](https://developercertificate.org/). It says that you wrote the change, or that you have the right to submit it under the project's license.

## License

When you contribute, you agree to license your contribution under the [MIT License](../LICENSE).
