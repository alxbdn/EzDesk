# Security policy

## Supported versions

Security fixes go into the latest release. Please update to it before reporting a problem.

| Version | Supported |
|---------|-----------|
| Latest release (1.x) | Yes |
| Older releases | No |

**How updates reach you.** The Microsoft Store updates EzDesk automatically. For the zip or admin-mode installation, download the latest release from the [releases page](https://github.com/alxbdn/ezdesk/releases) and verify its SHA-256 digest against `EzDesk.zip.sha256`.

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub instead: **[Report a vulnerability](https://github.com/alxbdn/ezdesk/security/advisories/new)** (Security tab, then *Report a vulnerability*). Only the maintainer sees it.

Include what you can:

- the EzDesk version and your Windows version/build;
- the install mode (Microsoft Store, zip, or admin mode);
- the steps to reproduce the problem and what an attacker could do with it.

## What happens next

- You get an answer within **7 days**, usually much sooner.
- Once confirmed, a fix is released within **60 days**, and as soon as possible for a serious issue.
- A GitHub security advisory is published with the fixed release, crediting you unless you prefer otherwise.
- Details stay private until the fix is out, or until 90 days have passed, whichever comes first. If a problem lies in an upstream dependency (`winvd` / VirtualDesktopAccessor or `windows-rs`), it is also reported upstream.

## Design

- **Offline and private**: EzDesk has no server, no account, and no telemetry. It makes no network requests on its own (only clicking **Help** in the tray menu opens the project's GitHub page in your browser). See [PRIVACY.md](../PRIVACY.md).
- **No keyboard hooks**: EzDesk is mouse-only and never installs a global keyboard hook (`WH_KEYBOARD_LL`). It watches window drags with `SetWinEventHook` and handles mouse input with a dedicated `WH_MOUSE_LL` thread.
- **Child-process adapter probing**: Before touching undocumented Windows virtual-desktop COM interfaces in-process, EzDesk probes the adapter in a child process (`--probe`) so incompatible Windows builds degrade cleanly instead of crashing.
- **Verified third-party binaries**: `.github/scripts/build-release.ps1` and `admin/install.ps1` verify the SHA-256 hashes of the pinned VirtualDesktopAccessor fallback DLLs before bundling or installing them.
- **Locked admin-mode folder**: When installed in admin mode (`admin/install.ps1`), EzDesk runs elevated at logon to support elevated windows. The installer locks `C:\Program Files\EzDesk\` with `icacls` so only Administrators can modify files in that directory, preventing unprivileged local privilege escalation.
