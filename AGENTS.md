# EzDesk

## Code

- Keep EzDesk local and offline: no telemetry, no analytics, no account, and no runtime network calls (only **Help** opens the GitHub README in the user's browser; `.github/scripts/build-release.ps1` and `admin/install.ps1` download pinned SHA-256-verified DLLs only at build/install time).
- Keep EzDesk mouse-only: avoid keyboard shortcuts and never install a global keyboard hook (`WH_KEYBOARD_LL`), which antivirus tools flag as a keylogger. Use `WH_MOUSE_LL` on its own thread, `SetWinEventHook`, and `vendor/winvd` / `VirtualDesktopAccessor` instead.
- Preserve `src/main.rs` startup order: create the main window, message filters, and tray icon before probing virtual-desktop adapters or installing hooks, so the app stays responsive and exitable even when Windows virtual desktops are unavailable.
- Probe virtual-desktop adapters (`--probe native` / `--probe dll`) in a child process before using them in-process so incompatible Windows builds degrade cleanly instead of crashing.
- Keep domain logic (`controller.rs`, `hold.rs`, `desktops.rs`, `bumps.rs`, `badge.rs`, `menu.rs`, `coach.rs`, `tray.rs`, `ui.rs`, `system.rs`, `hooks.rs`) pure or behind trait seams (`Host`, `Adapter`, `WinOps`, `BumpSurface`, `SettingsUi`) so `cargo test` runs headless without touching real desktops or windows.
- Restore every temporary modification to another app's window (pin state) on drop and in `App::shut_down`.
- Embed icon and version metadata into every shipped `EzDesk.exe` (`.github/scripts/build.rs`, enforced with `EZDESK_REQUIRE_RESOURCES=1`), and SHA-256-verify downloaded DLLs in `.github/scripts/build-release.ps1` and `admin/install.ps1`.
- Write clear names; keep comments concise and focused on Win32 invariants or non-obvious behavior.

## UI

- Follow the `ez-design` skill for icons, branding, and visual assets where applicable.
- Before you code a UI change, show Alex mockups of it in light and dark, every time.
- For a new interaction (drag, edge drop, tray behavior), agree on a mockup or a two-line spec before coding it.

## Workflow

- Write commits, PR titles, PR descriptions, branch names, and docs in English.
- Never commit or push credentials (tokens, passwords, private keys, `.env` files) or personal data (a private email address, a phone number, a postal address). This repository is public. The rule covers files, commit and squash messages, tags, PRs, issues, comments, logs and screenshots.
- Before each commit, push and merge, read the diff and the message for them. Take the `Signed-off-by` address from `git config user.email`, never from your context, and make sure that it is a GitHub noreply address.
- If a secret or a personal address gets out, tell Alex at once. A new commit does not remove it from the history, and an exposed credential must be revoked.
- Branch from `origin/main`, include an automated regression test (`cargo test`), and open one focused PR per change.
- Keep session links (`claude.ai/code/session_...`) and `Claude-Session:` lines out of commits, PRs, issues, and comments.
- Merge your own PR once every check is green, it has no conflicts, and no reviewer requested changes. Wait for all running checks to finish before merging.
- State in the PR body whether the change was tested on Windows. Never skip or disable a test to get green.
- Delete a branch (local and remote) once its PR merges so only `main` and the active work branch exist.
- Sign commits with `git commit -s` and end each commit message with the trailer of the agent that wrote it, so GitHub shows its avatar next to the author. The email picks the avatar; the name can be your short model name:
  - Claude: `Co-Authored-By: Claude <noreply@anthropic.com>` (GitHub account `claude`).
  - Codex or GPT: `Co-Authored-By: Codex <noreply@openai.com>` (GitHub account `codex`).
  - Antigravity or Gemini: Google has no GitHub account for it, so add no trailer. `noreply@google.com` and `antigravity@google.com` belong to unrelated GitHub users. Name the agent in the PR body instead.
- Keep these trailers in the squash commit message when you merge, and sign the PR body with your short model name alongside the human author.
- Do not run builds, tests, or release dry runs on Alex's computer: GitHub Actions runs them. Push the branch, open the PR, and read the checks there.
- When you change packaging, icons, or bundled files, run the **Release** workflow on the branch (`gh workflow run release.yml --ref <branch>`). On a branch, it builds everything and publishes nothing.

## Releases

- Never start a release (**Bump & Release**, a tag push, or the **Release** workflow on a tag) without Alex's go-ahead.
- Before the release, merge one PR that sets the version in `Cargo.toml` and `Cargo.lock` and adds `docs/release-notes/vX.Y.Z.md`. Then run **Bump & Release** (`gh workflow run bump.yml -f bump=patch|minor|major`). The workflow refuses a release without the notes or with a different version, and adds the install text from `.github/release-notes.md` under it.
- Write user-facing English notes from the PRs merged since the last tag. Describe only what changed for the user, and check each fact against the PRs.
- Layout: `## What's new in X.Y.Z`, then `### New`, `### Improvements`, `### Fixes`, `### Under the hood` as needed.
- GitHub releases are immutable after publication: get the notes right before you push the tag.

## Docs

- Write every doc and release note with the `asd-ste100` skill: `README.md`, `architecture.md`, `GLOSSARY.md`, `.github/*.md`, `store/LISTING.md`, and everything in `docs/` (user guides and release notes).
- Use its STE-flavored mode for docs and release notes: active voice, simple tenses, no semicolons, no phrasal verbs, 25 words at most per sentence, and lists for 3 or more items.
- Run the skill's `ste-lint.py` on each doc you change, and fix every violation before you commit.

## References

- **Architecture, modules, adapters, packaging, and tests**: read `architecture.md`.
- **Contribution workflow, test policy, and DCO**: read `.github/CONTRIBUTING.md`.
- **Vulnerability reporting and security design**: read `.github/SECURITY.md`.
- **Maintainers, decisions, and continuity**: read `.github/GOVERNANCE.md`.
