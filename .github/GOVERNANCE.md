# Governance

EzDesk is a small open-source project maintained by its author. This file explains who decides what, how changes get in, and how releases are managed.

## Roles

| Role | Who | Responsibilities |
|------|-----|------------------|
| **Maintainer** | Alexandre Boudon ([@alxbdn](https://github.com/alxbdn)) | Sets the direction and the [roadmap](ROADMAP.md). Reviews and merges pull requests. Triages issues. Publishes releases and Microsoft Store updates. Handles vulnerability reports as described in [SECURITY.md](SECURITY.md). Enforces the [code of conduct](CODE_OF_CONDUCT.md). Keeps the documentation current. |
| **Contributor** | Anyone | Reports bugs, suggests ideas, and sends pull requests following [CONTRIBUTING.md](CONTRIBUTING.md). |
| **Security reporter** | Anyone | Reports vulnerabilities privately, as described in [SECURITY.md](SECURITY.md), and is credited in the advisory unless they prefer otherwise. |

## How decisions are made

- **Day-to-day changes** (bug fixes, small improvements, compatibility updates for new Windows builds) are decided by the maintainer through pull request review once checks pass.
- **Larger changes** (new gestures, changes to packaging or admin-mode privileges, new dependencies or bundled binaries) start as an issue so anyone can comment before work begins. The maintainer decides and records the reason in the issue.
- **Principles that guide every decision**: EzDesk is mouse-only, works entirely offline, collects no data, has no account and no AI features, and stays small, fast, and unobtrusive. A proposal that breaks one of these is declined.
- **Disagreements** are discussed in the issue or pull request. The maintainer has the final say and explains it.

## Releases

The maintainer publishes releases through GitHub Actions. Release zips and Microsoft Store packages are built from the repository in CI with SHA-256-verified fallback DLLs, and published only after unit tests and packaging checks pass.

## Changing this document

Changes to this file go through a pull request like any other change.
