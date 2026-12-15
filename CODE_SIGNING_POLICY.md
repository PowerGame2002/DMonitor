# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

The Windows program of DMonitor (`DMonitor.exe`) is signed with this certificate. Windows shows **SignPath Foundation** as its publisher.

## What gets signed

- Only the `DMonitor.exe` attached to a [GitHub release](https://github.com/tothdavid201/DMonitor/releases) of this repository.
- It is built by GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)) on a GitHub-hosted runner, from the source of the release tag in this repository. Nothing built on a personal computer is signed.
- Builds of branches, pull requests and manual test runs are not signed.
- The Linux and macOS packages are not signed by SignPath (the macOS app is ad-hoc signed).
- The executable contains one third-party binary: the unmodified `IntelMSR` module of [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) (open source, LGPL-2.1, see [`assets/pawnio/COPYING`](assets/pawnio/COPYING)). Everything else is built from this repository and open-source Rust crates.

## Team roles and their members

DMonitor has one maintainer, who holds every role:

- Committers and reviewers: [tothdavid201](https://github.com/tothdavid201)
- Approvers: [tothdavid201](https://github.com/tothdavid201)

Every signing request is approved by hand in SignPath before the file is signed. Multi-factor authentication is required for the GitHub and SignPath accounts.

## Privacy policy

DMonitor does not collect, store elsewhere or send any personal data, sensor readings, crash data or telemetry. Crash Watch records, snapshots and settings stay on your computer.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it, with one exception that you can turn off:

- **Update check.** On by default; turn it off in Settings → Updates → "Check for updates automatically". DMonitor sends one HTTPS request to `api.github.com` at start and once a day, asking for the latest release of this repository. The only thing it identifies itself with is the header `User-Agent: DMonitor/<version>`. No account, ID or information about your PC is sent. GitHub receives the request like any web visit (including your IP address), under the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).

Network access that happens only when you ask for it:

- **Installing an update** (the Install button, or `--install-update`): downloads the new version from `github.com`.
- **Installing the PawnIO driver** (Windows, the button in Settings → Hardware access): runs `winget install namazso.PawnIO`, which downloads from the winget sources.
- **Release page** and other links open in your web browser.
