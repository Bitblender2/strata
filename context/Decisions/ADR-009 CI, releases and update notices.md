---
type: adr
status: accepted
tags: [adr, distribution]
---
# ADR-009: CI, releases and update notices

**Context:** Strata needs builds for macOS, Linux and Windows, a way to tell users about new versions, and crash information, without a server of its own and without sending user data anywhere.

**Decision:**
- GitHub Actions. `ci.yml` runs the comment check and tests on macOS, and builds on Linux and Windows. `release.yml` runs on `v*` tags and publishes a universal macOS DMG, a Linux tarball and a Windows zip to GitHub Releases.
- macOS signing and notarization run only when the Apple secrets exist; otherwise the app is ad-hoc signed. Work lands on `dev`, and `main` gets merges after CI passes.
- Updates are a notice, not auto-install: one unauthenticated request to the GitHub Releases API at launch, which can be turned off with `check_for_updates = false`. The notice links to the release page.
- Crash reports stay on the user's machine (`crashes/` in the settings folder). The next launch offers to show the report; users attach it to an issue if they choose.

**Consequences:** No backend to run. Updating is manual until signing exists on every platform; a self-updater (for example Sparkle on macOS) can come later. Unsigned macOS builds need right-click → Open the first time.

Back to [[Decision Log]]
