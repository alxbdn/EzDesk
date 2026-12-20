# Roadmap

These are the next plans for EzDesk, in approximate order. Plans change. The [issues](https://github.com/alxbdn/ezdesk/issues) and [pull requests](https://github.com/alxbdn/ezdesk/pulls) show the work in progress. The limits of EzDesk do not change: no account, no telemetry, no keyboard shortcuts to learn, and no data that leaves the computer.

## Reliability and compatibility

- Keep `vendor/winvd` and the fallback `VirtualDesktopAccessor` DLLs up to date with new Windows 11 builds, with clean degradation when Windows internals change.
- Expand automated CI pipelines (`cargo fmt`, `cargo clippy`, release workflows) and regression tests for window-handling edge cases (multi-monitor, mixed DPI, elevated windows, Store apps).

## Mouse-first UX

- Polish edge-drop visuals, animations, and multi-monitor behavior.
- Smooth tray-badge transitions and onboarding when Windows hides the numbered tray icon.

## Distribution

- Keep the Microsoft Store package, portable zip, and admin-mode installer in sync from one automated release pipeline.
