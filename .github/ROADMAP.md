# Roadmap

What EzDesk plans next, in rough order. Plans change; the [issues](https://github.com/alxbdn/ezdesk/issues) and [pull requests](https://github.com/alxbdn/ezdesk/pulls) show what is in progress. What EzDesk will not do is just as stable: no account, no telemetry, no keyboard shortcuts to learn, nothing sent off the computer.

## Reliability and compatibility

- Keep `vendor/winvd` and the fallback `VirtualDesktopAccessor` DLLs up to date with new Windows 11 builds, with clean degradation when Windows internals change.
- Expand automated CI pipelines (`cargo fmt`, `cargo clippy`, release workflows) and regression tests for window-handling edge cases (multi-monitor, mixed DPI, elevated windows, Store apps).

## Mouse-first UX

- Polish edge-drop visuals, animations, and multi-monitor behavior.
- Smooth tray-badge transitions and onboarding when Windows hides the numbered tray icon.

## Distribution

- Keep the Microsoft Store package, portable zip, and admin-mode installer in sync from one automated release pipeline.
