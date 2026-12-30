# Governance

EzDesk is a small open-source project. Its author maintains it. This file explains who makes the decisions, how changes enter the project, and how releases work.

## Roles

| Role | Who | Responsibilities |
|------|-----|------------------|
| **Maintainer** | Alexandre Boudon ([@alxbdn](https://github.com/alxbdn)) | Sets the direction and the [roadmap](ROADMAP.md). Reviews and merges pull requests. Triages issues. Publishes releases and Microsoft Store updates. Handles vulnerability reports as described in [SECURITY.md](SECURITY.md). Enforces the [code of conduct](CODE_OF_CONDUCT.md). Keeps the documentation current. |
| **Contributor** | Anyone | Reports bugs, suggests ideas, and sends pull requests following [CONTRIBUTING.md](CONTRIBUTING.md). |
| **Security reporter** | Anyone | Reports vulnerabilities privately, as [SECURITY.md](SECURITY.md) describes. The advisory names the reporter, unless the reporter does not want this. |

## How the maintainer makes decisions

- **Day-to-day changes** (bug fixes, small improvements, and updates for new Windows builds): the maintainer decides in the pull request review, after the checks pass.
- **Larger changes** (new gestures, packaging, admin-mode privileges, new dependencies, or bundled binaries): these start as an issue. Thus anyone can comment before the work starts. The maintainer decides and writes the reason in the issue.
- **Principles for every decision**: EzDesk is mouse-only and works fully offline. It collects no data, and has no account and no AI features. It stays small, fast, and discreet. The maintainer declines a proposal that breaks one of these principles.
- **Disagreements**: the discussion happens in the issue or pull request. The maintainer makes the final decision and explains it.

## Releases

The maintainer publishes releases through GitHub Actions. CI builds the release zips and Microsoft Store packages from the repository, with SHA-256-verified fallback DLLs. The **Bump & Release** workflow makes the version tag and starts the build. CI puts the files and the reports in a draft release. CI publishes the draft only after the security checks, the unit tests, and the packaging checks pass.

## Changing this document

Changes to this file go through a pull request like any other change.
